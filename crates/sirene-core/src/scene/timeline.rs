//! Timeline to scene (TIMELI-3).

use super::git::{ink, scale_color};
use super::mathtext::{
    Formulas, block_size, draw_lines, span_width, tag_runs, title_elements, title_extent,
};
use super::shapes::{self, BoxF};
use super::{
    Color, Element, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics, TextStyle, Theme,
};
use crate::flowchart::Span;
use crate::timeline::{Direction, Text, Timeline};

const MARGIN: f32 = 16.0;
/// Padding inside a box.
const PAD: f32 = 10.0;
/// Widest a box gets before its text wraps.
const MAX_W: f32 = 200.0;
/// Narrowest box.
const MIN_W: f32 = 80.0;
/// Space between boxes.
const GAP: f32 = 12.0;
/// Space between the periods and the arrow, and the arrow and the events.
const AXIS_GAP: f32 = 20.0;
/// Length of the arrowhead.
const HEAD: f32 = 10.0;

/// Wrapped text and the size of the box around it.
struct Block {
    lines: Vec<String>,
    /// The wrapped lines as runs of text and formulas, when the text holds a formula (PlantUML
    /// `<latex>` and `<math>` tags); `lines` is then empty.
    runs: Option<Vec<Vec<Span>>>,
    w: f32,
    h: f32,
}

struct Painter<'a, M> {
    metrics: &'a M,
    theme: &'a Theme,
    elements: Vec<Element>,
    /// The owner of what is drawn next: period `i` is `Owner::Node(i)`, the `n`th event in
    /// order `Owner::Edge(n)`, and the rest the diagram (WYSIWY-27).
    owner: Owner,
    /// Whether `<latex>` and `<math>` tags in text are formulas (PlantUML).
    tags: bool,
    /// The formulas of this render, typeset once each.
    formulas: Formulas,
}

/// `line` as words, each a run of spans: a formula is part of the word it touches and never
/// breaks.
fn words(line: &[Span]) -> Vec<Vec<Span>> {
    let mut out: Vec<Vec<Span>> = Vec::new();
    let mut cur: Vec<Span> = Vec::new();
    for s in line {
        if s.math {
            cur.push(s.clone());
            continue;
        }
        let mut buf = String::new();
        for ch in s.text.chars() {
            if ch.is_whitespace() {
                if !buf.is_empty() {
                    cur.push(Span::plain(std::mem::take(&mut buf)));
                }
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            } else {
                buf.push(ch);
            }
        }
        if !buf.is_empty() {
            cur.push(Span::plain(buf));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl<M: TextMetrics> Painter<'_, M> {
    fn width(&self, text: &str) -> f32 {
        self.metrics
            .styled_width(text, self.theme.font_size, TextStyle::default())
    }

    /// `text` broken at spaces to fit `max`; a longer word keeps a line of its own.
    fn wrap(&self, text: &Text, max: f32) -> Vec<String> {
        let mut out = Vec::new();
        for line in text {
            let mut cur = String::new();
            for word in line.split_whitespace() {
                let next = if cur.is_empty() {
                    word.to_owned()
                } else {
                    format!("{cur} {word}")
                };
                if !cur.is_empty() && self.width(&next) > max {
                    out.push(std::mem::replace(&mut cur, word.to_owned()));
                } else {
                    cur = next;
                }
            }
            out.push(cur);
        }
        out
    }

    /// The runs of `text`, one list per line, when some line holds a formula.
    fn runs(&self, text: &Text) -> Option<Vec<Vec<Span>>> {
        let joined = text.join("\n");
        tag_runs(&joined, self.tags)
    }

    /// `runs` broken at spaces to fit `max`, as `wrap` does text; a formula is one piece.
    fn wrap_runs(&self, runs: &[Vec<Span>], max: f32) -> Vec<Vec<Span>> {
        let size = self.theme.font_size;
        let width = |ws: &[Span]| -> f32 {
            ws.iter()
                .map(|s| span_width(self.metrics, &self.formulas, size, s))
                .sum()
        };
        let space = self.metrics.styled_width(" ", size, TextStyle::default());
        let mut out = Vec::new();
        for line in runs {
            let mut cur: Vec<Span> = Vec::new();
            let mut cur_w = 0.0;
            for word in words(line) {
                let w = width(&word);
                if !cur.is_empty() && cur_w + space + w > max {
                    out.push(std::mem::take(&mut cur));
                    cur_w = 0.0;
                }
                if !cur.is_empty() {
                    cur.push(Span::plain(" "));
                    cur_w += space;
                }
                cur.extend(word);
                cur_w += w;
            }
            out.push(cur);
        }
        out
    }

    /// `text` wrapped into a box at least `min` wide.
    fn block(&self, text: &Text, min: f32) -> Block {
        if let Some(runs) = self.runs(text) {
            let lines = self.wrap_runs(&runs, MAX_W - 2.0 * PAD);
            let (w, h) = block_size(self.metrics, &self.formulas, self.theme, &lines);
            return Block {
                lines: Vec::new(),
                runs: Some(lines),
                w: (w + 2.0 * PAD).max(min),
                h: h + 2.0 * PAD,
            };
        }
        let lines = self.wrap(text, MAX_W - 2.0 * PAD);
        let w = lines.iter().map(|l| self.width(l)).fold(0.0, f32::max) + 2.0 * PAD;
        Block {
            h: lines.len() as f32 * self.theme.line_height + 2.0 * PAD,
            w: w.max(min),
            lines,
            runs: None,
        }
    }

    fn path(&mut self, segments: Vec<Segment>, fill: Option<Color>, stroke: Option<Stroke>) {
        self.elements.push(Element {
            owner: self.owner,
            primitive: Primitive::Path {
                clip: None,
                segments,
                fill,
                stroke,
            },
        });
    }

    fn text(&mut self, text: &str, center: Pt, size: f32, color: Color) {
        self.elements.push(Element {
            owner: self.owner,
            primitive: Primitive::Text {
                text: text.to_owned(),
                center,
                size,
                color,
                style: TextStyle::default(),
            },
        });
    }

    /// A filled box with the text of `block` centered in it.
    fn boxed(&mut self, b: BoxF, block: &Block, fill: Color, stroke: Option<Color>) {
        let stroke = stroke.map(|color| Stroke {
            width: 1.0,
            color,
            dash: None,
        });
        self.path(shapes::rounded(b, 4.0), Some(fill), stroke);
        if let Some(runs) = &block.runs {
            let center = Pt::new(b.x + b.w / 2.0, b.y + b.h / 2.0);
            let primitives = draw_lines(
                self.metrics,
                &self.formulas,
                self.theme,
                runs,
                center,
                ink(fill),
            );
            let owner = self.owner;
            self.elements.extend(
                primitives
                    .into_iter()
                    .map(|primitive| Element { owner, primitive }),
            );
            return;
        }
        let lines = &block.lines;
        let lh = self.theme.line_height;
        let top = b.y + (b.h - lines.len() as f32 * lh) / 2.0;
        for (i, l) in lines.iter().enumerate() {
            let center = Pt::new(b.x + b.w / 2.0, top + (i as f32 + 0.5) * lh);
            self.text(l, center, self.theme.font_size, ink(fill));
        }
    }

    fn dashed(&mut self, from: Pt, to: Pt, color: Color) {
        let stroke = Stroke {
            width: 1.5,
            color,
            dash: Some((4.0, 4.0)),
        };
        self.path(
            vec![Segment::Move(from), Segment::Line(to)],
            None,
            Some(stroke),
        );
    }

    /// A line from `from` to `to` ending in an arrowhead.
    fn arrow(&mut self, from: Pt, to: Pt) {
        let color = self.theme.edge;
        let stroke = Stroke {
            width: 2.0,
            color,
            dash: None,
        };
        let horizontal = from.y == to.y;
        let base = if horizontal {
            Pt::new(to.x - HEAD, to.y)
        } else {
            Pt::new(to.x, to.y - HEAD)
        };
        self.path(
            vec![Segment::Move(from), Segment::Line(base)],
            None,
            Some(stroke),
        );
        let half = HEAD * 0.6;
        let (a, b) = if horizontal {
            ((base.x, base.y - half), (base.x, base.y + half))
        } else {
            ((base.x - half, base.y), (base.x + half, base.y))
        };
        self.path(shapes::polygon(&[a, (to.x, to.y), b]), Some(color), None);
    }
}

/// The fills of section or period `k`: its box, and its events'.
fn fills(theme: &Theme, k: usize) -> (Color, Color) {
    let c = scale_color(theme, k);
    (
        c.with_alpha(0xd0).over(theme.background),
        c.with_alpha(0x40).over(theme.background),
    )
}

/// Draws `timeline` (TIMELI-3).
pub fn timeline(timeline: &Timeline, metrics: &impl TextMetrics, theme: &Theme) -> Scene {
    let mut p = Painter {
        metrics,
        theme,
        elements: Vec::new(),
        owner: Owner::Diagram,
        tags: timeline.tags,
        formulas: Formulas::default(),
    };
    let lh = theme.line_height;
    // The index of each period's first event, in event order.
    let first_event: Vec<usize> = timeline
        .periods()
        .scan(0, |n, (_, period)| {
            let first = *n;
            *n += period.events.len();
            Some(first)
        })
        .collect();
    let title = timeline
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let title_h = title.map_or(0.0, |t| {
        let h = title_extent(metrics, &p.formulas, theme, t, timeline.tags).map_or(lh, |e| e.1);
        h + 16.0
    });
    let top = MARGIN + title_h;
    let named = timeline.has_named_sections();
    // Each period: its section, color, label block, and event blocks.
    let periods: Vec<(usize, usize, Block, Vec<Block>)> = timeline
        .periods()
        .enumerate()
        .map(|(i, (s, period))| {
            let color = if named { s } else { i };
            let events = period.events.iter().map(|e| p.block(e, MIN_W)).collect();
            (s, color, p.block(&period.label, MIN_W), events)
        })
        .collect();
    let sections: Vec<Option<Block>> = timeline
        .sections
        .iter()
        .map(|s| {
            // Only a section with periods has a box.
            s.name
                .as_ref()
                .filter(|_| !s.periods.is_empty())
                .map(|n| p.block(n, MIN_W))
        })
        .collect();
    // `periods()` groups periods by section. Record their ranges once instead of scanning
    // every period for every section.
    let mut next = 0;
    let ranges: Vec<_> = timeline
        .sections
        .iter()
        .map(|section| {
            let start = next;
            next += section.periods.len();
            start..next
        })
        .collect();
    let section_color = |s: usize| if named { s } else { 0 };
    let event_stroke = |k: usize| Some(scale_color(theme, k));

    let (width, height);
    if timeline.direction == Direction::LeftRight {
        // Columns as wide as the widest of their period and events, and their section's name
        // spread over them.
        let mut col_w: Vec<f32> = periods
            .iter()
            .map(|(_, _, b, ev)| ev.iter().map(|e| e.w).fold(b.w, f32::max))
            .collect();
        for (s, block) in sections.iter().enumerate() {
            let Some(block) = block else { continue };
            let cols = ranges[s].clone();
            if cols.is_empty() {
                continue;
            }
            let span: f32 = col_w[cols.clone()].iter().sum::<f32>() + GAP * (cols.len() - 1) as f32;
            if block.w > span {
                let extra = (block.w - span) / cols.len() as f32;
                for i in cols {
                    col_w[i] += extra;
                }
            }
        }
        let section_h = sections.iter().flatten().map(|b| b.h).fold(0.0, f32::max);
        let period_h = periods.iter().map(|(_, _, b, _)| b.h).fold(0.0, f32::max);
        let period_y = if section_h > 0.0 {
            top + section_h + GAP
        } else {
            top
        };
        let axis_y = period_y + period_h + AXIS_GAP;
        let events_y = axis_y + AXIS_GAP;
        let mut x = MARGIN;
        let mut col_x = Vec::with_capacity(periods.len());
        for w in &col_w {
            col_x.push(x);
            x += w + GAP;
        }
        let right = (x - GAP).max(MARGIN);
        // Sections.
        for (s, block) in sections.iter().enumerate() {
            let Some(block) = block else { continue };
            let cols = ranges[s].clone();
            if cols.is_empty() {
                continue;
            }
            let (a, b) = (cols.start, cols.end - 1);
            let (x0, x1) = (col_x[a], col_x[b] + col_w[b]);
            let b = BoxF {
                x: x0,
                y: top,
                w: x1 - x0,
                h: section_h,
            };
            let fill = scale_color(theme, section_color(s));
            p.boxed(b, block, fill, None);
        }
        let mut bottom = events_y;
        // Connectors behind everything else, then the arrow.
        for (i, (_, _, _, events)) in periods.iter().enumerate() {
            let cx = col_x[i] + col_w[i] / 2.0;
            let last = events_y + events.iter().map(|e| e.h + GAP).sum::<f32>()
                - events.last().map_or(0.0, |e| e.h + GAP);
            if !events.is_empty() {
                let k = periods[i].1;
                p.dashed(
                    Pt::new(cx, period_y + period_h),
                    Pt::new(cx, last),
                    scale_color(theme, k),
                );
            }
        }
        p.arrow(Pt::new(MARGIN, axis_y), Pt::new(right + 2.0 * HEAD, axis_y));
        for (i, (_, k, label, events)) in periods.iter().enumerate() {
            let (fill, event_fill) = fills(theme, *k);
            let b = BoxF {
                x: col_x[i],
                y: period_y,
                w: col_w[i],
                h: period_h,
            };
            p.owner = Owner::Node(i);
            p.boxed(b, label, fill, None);
            let mut y = events_y;
            for (j, e) in events.iter().enumerate() {
                let b = BoxF {
                    x: col_x[i],
                    y,
                    w: col_w[i],
                    h: e.h,
                };
                p.owner = Owner::Edge(first_event[i] + j);
                p.boxed(b, e, event_fill, event_stroke(*k));
                y += e.h + GAP;
            }
            p.owner = Owner::Diagram;
            bottom = bottom.max(y - GAP);
        }
        width = right + 2.0 * HEAD + MARGIN;
        height = bottom + MARGIN;
    } else {
        // Rows: a section column, the periods, the arrow, and each period's events in a row.
        let section_w = sections.iter().flatten().map(|b| b.w).fold(0.0, f32::max);
        let period_w = periods.iter().map(|(_, _, b, _)| b.w).fold(0.0, f32::max);
        let period_x = if section_w > 0.0 {
            MARGIN + section_w + GAP
        } else {
            MARGIN
        };
        let axis_x = period_x + period_w + AXIS_GAP;
        let events_x = axis_x + AXIS_GAP;
        let mut row_h: Vec<f32> = periods
            .iter()
            .map(|(_, _, b, events)| events.iter().map(|e| e.h).fold(b.h, f32::max))
            .collect();
        // A section's label must fit in the span of its rows before later rows are placed.
        for (s, block) in sections.iter().enumerate() {
            let Some(block) = block else { continue };
            let rows = ranges[s].clone();
            if rows.is_empty() {
                continue;
            }
            let span = row_h[rows.clone()].iter().sum::<f32>() + GAP * (rows.len() - 1) as f32;
            row_h[rows.end - 1] += (block.h - span).max(0.0);
        }
        let mut y = top;
        let mut row_y = Vec::with_capacity(periods.len());
        for &h in &row_h {
            row_y.push(y);
            y += h + GAP;
        }
        let bottom = (y - GAP).max(top);
        for (s, block) in sections.iter().enumerate() {
            let Some(block) = block else { continue };
            let rows = ranges[s].clone();
            if rows.is_empty() {
                continue;
            }
            let (a, b) = (rows.start, rows.end - 1);
            let (y0, y1) = (row_y[a], row_y[b] + row_h[b]);
            let b = BoxF {
                x: MARGIN,
                y: y0,
                w: section_w,
                h: y1 - y0,
            };
            p.boxed(b, block, scale_color(theme, section_color(s)), None);
        }
        let mut right = events_x;
        for (i, (_, k, _, events)) in periods.iter().enumerate() {
            if let Some(last) = events.last() {
                let cy = row_y[i] + row_h[i] / 2.0;
                let end = events_x + events.iter().map(|e| e.w + GAP).sum::<f32>() - last.w - GAP;
                p.dashed(
                    Pt::new(period_x + period_w, cy),
                    Pt::new(end, cy),
                    scale_color(theme, *k),
                );
            }
        }
        p.arrow(Pt::new(axis_x, top), Pt::new(axis_x, bottom + 2.0 * HEAD));
        for (i, (_, k, label, events)) in periods.iter().enumerate() {
            let (fill, event_fill) = fills(theme, *k);
            let b = BoxF {
                x: period_x,
                y: row_y[i],
                w: period_w,
                h: row_h[i],
            };
            p.owner = Owner::Node(i);
            p.boxed(b, label, fill, None);
            let mut x = events_x;
            for (j, e) in events.iter().enumerate() {
                let b = BoxF {
                    x,
                    y: row_y[i] + (row_h[i] - e.h) / 2.0,
                    w: e.w,
                    h: e.h,
                };
                p.owner = Owner::Edge(first_event[i] + j);
                p.boxed(b, e, event_fill, event_stroke(*k));
                x += e.w + GAP;
            }
            p.owner = Owner::Diagram;
            right = right.max(x - GAP);
        }
        width = right + MARGIN;
        height = bottom + 2.0 * HEAD + MARGIN;
    }
    let width = width.max(
        title.map_or(0.0, |t| {
            title_extent(metrics, &p.formulas, theme, t, timeline.tags).map_or_else(
                || metrics.styled_width(t, theme.font_size * 1.2, TextStyle::default()),
                |e| e.0,
            )
        }) + 2.0 * MARGIN,
    );
    let formula_title = title.and_then(|t| {
        title_elements(
            metrics,
            &p.formulas,
            theme,
            t,
            timeline.tags,
            (width / 2.0, MARGIN),
        )
    });
    let mut elements = p.elements;
    if let Some(drawn) = formula_title {
        elements.splice(0..0, drawn);
    } else if let Some(t) = title {
        elements.insert(
            0,
            Element {
                owner: Owner::Diagram,
                primitive: Primitive::Text {
                    text: t.to_owned(),
                    center: Pt::new(width / 2.0, MARGIN + lh / 2.0),
                    size: theme.font_size * 1.2,
                    color: theme.text,
                    style: TextStyle::default(),
                },
            },
        );
    }
    Scene {
        width,
        height,
        background: theme.background,
        elements,
        links: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Approx;

    #[test]
    fn tall_section_fits_before_next_section() {
        let source = "timeline TD\nsection one<br>two<br>three<br>four<br>five<br>six<br>seven<br>eight\nA : event\nsection next\nB : event\n";
        let (timeline, diagnostics) = crate::timeline::parse(source).lower();
        assert!(diagnostics.is_empty());
        let scene = super::timeline(&timeline, &Approx, &Theme::LIGHT);
        let position = |name: &str| {
            scene
                .elements
                .iter()
                .find_map(|e| match &e.primitive {
                    Primitive::Text { text, center, .. } if text == name => Some(*center),
                    _ => None,
                })
                .unwrap()
        };
        let last = position("eight");
        let next = position("next");
        assert!(next.y - last.y >= Theme::LIGHT.line_height + GAP);
        assert!(last.y >= MARGIN && next.y <= scene.height - MARGIN);
    }

    #[test]
    fn boxes_and_title_use_rendered_styled_width() {
        struct Wider;
        impl TextMetrics for Wider {
            fn width(&self, text: &str, _: f32) -> f32 {
                text.len() as f32
            }
            fn styled_width(&self, text: &str, _: f32, _: TextStyle) -> f32 {
                text.len() as f32 * 20.0
            }
        }
        let p = Painter {
            metrics: &Wider,
            theme: &Theme::LIGHT,
            elements: Vec::new(),
            owner: Owner::Diagram,
            tags: false,
            formulas: Formulas::default(),
        };
        let block = p.block(&vec!["abcdefghij".into()], MIN_W);
        assert!(block.w >= 200.0 + 2.0 * PAD);
        let (timeline, diagnostics) =
            crate::timeline::parse("timeline\ntitle abcdefghijklmnopqrst\nA\n").lower();
        assert!(diagnostics.is_empty());
        let scene = super::timeline(&timeline, &Wider, &Theme::LIGHT);
        assert!(scene.width >= 400.0 + 2.0 * MARGIN);
    }
}
