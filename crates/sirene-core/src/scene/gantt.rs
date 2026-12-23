//! Gantt chart to scene (MGANTT-5).

use super::git::{branch_color, ink, luminance};
use super::mathtext::{
    Formulas, block_size, draw_lines, sized, tag_runs, title_elements, title_extent,
};
use super::shapes::{self, BoxF};
use super::style::parse_color;
use super::{
    Color, Element, Link, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics, TextStyle,
    Theme,
};
use crate::flowchart::Span;
use crate::gantt::time::DAY;
use crate::gantt::{Gantt, Tags, Time, TodayMarker};

const MARGIN: f32 = 16.0;
/// Height of a row, and of a bar in it.
const ROW: f32 = 24.0;
const BAR: f32 = 20.0;
/// Width of the time axis.
const CHART_W: f32 = 720.0;
/// Padding around text.
const PAD: f32 = 8.0;
/// Narrowest the section-name column gets.
const MIN_LEFT: f32 = 75.0;
/// Height of an axis's labels, and of the `vert` labels.
const LABEL_H: f32 = 22.0;
/// The widest today marker a `stroke-width` style sets.
const MAX_STROKE: f32 = 100.0;

struct Painter<'a, M> {
    metrics: &'a M,
    theme: &'a Theme,
    elements: Vec<Element>,
    links: Vec<Link>,
    right: f32,
    /// The owner of what is drawn next.
    owner: Owner,
    /// Whether `<latex>` and `<math>` tags in text are formulas (PlantUML).
    tags: bool,
    /// The formulas of this render, typeset once each.
    formulas: Formulas,
}

impl<M: TextMetrics> Painter<'_, M> {
    /// The runs of `text` when it holds a formula.
    fn runs(&self, text: &str) -> Option<Vec<Vec<Span>>> {
        tag_runs(text, self.tags)
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        match self.runs(text) {
            Some(runs) => {
                let theme = sized(self.theme, size);
                block_size(self.metrics, &self.formulas, &theme, &runs).0
            }
            None => self.metrics.width(text, size),
        }
    }

    /// The height a row needs for `text` at `size` when it holds a formula (the text's lines
    /// and a pixel above and below), else 0: a plain name fits the row as it always has.
    fn height(&self, text: &str, size: f32) -> f32 {
        match self.runs(text) {
            Some(runs) => {
                let theme = sized(self.theme, size);
                block_size(self.metrics, &self.formulas, &theme, &runs).1 + 2.0
            }
            None => 0.0,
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

    fn rect(&mut self, b: BoxF, fill: Color) {
        self.path(shapes::polygon(&corners(b)), Some(fill), None);
    }

    fn line(&mut self, from: Pt, to: Pt, stroke: Stroke) {
        self.path(
            vec![Segment::Move(from), Segment::Line(to)],
            None,
            Some(stroke),
        );
    }

    /// Text starting at `x`, centered on `y`.
    fn text_at(&mut self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        let w = self.width(text, size);
        self.right = self.right.max(x + w);
        if let Some(runs) = self.runs(text) {
            let theme = sized(self.theme, size);
            let center = Pt::new(x + w / 2.0, y);
            let primitives = draw_lines(self.metrics, &self.formulas, &theme, &runs, center, color);
            let owner = self.owner;
            self.elements.extend(
                primitives
                    .into_iter()
                    .map(|primitive| Element { owner, primitive }),
            );
            return;
        }
        self.elements.push(Element {
            owner: self.owner,
            primitive: Primitive::Text {
                text: text.to_owned(),
                center: Pt::new(x + w / 2.0, y),
                size,
                color,
                style: TextStyle::default(),
            },
        });
    }
}

fn corners(b: BoxF) -> [(f32, f32); 4] {
    [
        (b.x, b.y),
        (b.x + b.w, b.y),
        (b.x + b.w, b.y + b.h),
        (b.x, b.y + b.h),
    ]
}

/// A task bar's fill and outline.
fn task_colors(theme: &Theme, tags: Tags) -> (Color, Color) {
    let dark = luminance(theme.background) < 0.5;
    let (plain, active, done, line, done_line) = if dark {
        (0x5a5fb0, 0x3a3f7a, 0x5a5a5a, 0x9fa4f0, 0x9a9a9a)
    } else {
        (0x8a90dd, 0xbfc7ff, 0xd3d3d3, 0x534fbc, 0x808080)
    };
    let crit = if dark { 0xd04848 } else { 0xff8888 };
    let fill = if tags.done {
        done
    } else if tags.active {
        active
    } else if tags.crit {
        crit
    } else {
        plain
    };
    let stroke = if tags.crit {
        crit
    } else if tags.done {
        done_line
    } else {
        line
    };
    (Color::rgb(fill), Color::rgb(stroke))
}

/// The today marker's stroke, or `None` when it is off.
fn today_stroke(marker: &TodayMarker) -> Option<Stroke> {
    let mut stroke = Stroke {
        width: 2.0,
        color: Color::rgb(0xff0000),
        dash: None,
    };
    match marker {
        TodayMarker::Off => return None,
        TodayMarker::Default => {}
        TodayMarker::Style(css) => {
            for decl in css.split([',', ';']) {
                let Some((k, v)) = decl.split_once(':') else {
                    continue;
                };
                let v = v.trim();
                match k.trim() {
                    "stroke" => {
                        if let Some(c) = parse_color(v) {
                            stroke.color = Color {
                                a: stroke.color.a,
                                ..c
                            };
                        }
                    }
                    "stroke-width" => {
                        // A width that is not finite or out of range keeps the default.
                        if let Ok(w) = v.trim_end_matches("px").parse::<f32>()
                            && (0.0..=MAX_STROKE).contains(&w)
                        {
                            stroke.width = w;
                        }
                    }
                    "opacity" => {
                        if let Ok(o) = v.parse::<f32>() {
                            stroke.color.a = (o.clamp(0.0, 1.0) * 255.0).round() as u8;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Some(stroke)
}

/// Draws `gantt` (MGANTT-5).
pub fn gantt(gantt: &Gantt, metrics: &impl TextMetrics, theme: &Theme) -> Scene {
    let mut p = Painter {
        metrics,
        theme,
        elements: Vec::new(),
        links: (gantt.tasks().enumerate())
            .filter_map(|(n, t)| Some(Link::new(Owner::Node(n), t.link.as_deref()?)))
            .collect(),
        right: 0.0,
        owner: Owner::Diagram,
        tags: gantt.tags,
        formulas: Formulas::default(),
    };
    let fs = theme.font_size;
    let small = fs * 0.85;
    let lh = theme.line_height;
    let title = gantt
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let title_h = title.map_or(0.0, |t| {
        let h = title_extent(metrics, &p.formulas, theme, t, gantt.tags).map_or(lh, |e| e.1);
        h + 16.0
    });
    let rows = gantt.rows();
    // A row is as tall as the tallest formula in a name, and never under `ROW`.
    let row = {
        let task_names = gantt
            .tasks()
            .filter(|t| !t.tags.vert)
            .map(|t| p.height(&t.name, small));
        let section_names = gantt
            .sections
            .iter()
            .filter_map(|s| s.name.as_deref())
            .map(|n| p.height(n, fs));
        task_names.chain(section_names).fold(ROW, f32::max)
    };
    let left_w = gantt
        .sections
        .iter()
        .filter_map(|s| s.name.as_deref())
        .map(|n| p.width(n, fs) + 2.0 * PAD)
        .fold(MIN_LEFT, f32::max);
    let x0 = MARGIN + left_w;
    let x1 = x0 + CHART_W;
    let verts: Vec<(usize, &str, Time)> = (gantt.tasks().enumerate())
        .filter(|(_, t)| t.tags.vert)
        .map(|(n, t)| (n, t.name.as_str(), t.start))
        .collect();
    let mut y = MARGIN + title_h;
    let top_axis_y = y;
    if gantt.top_axis {
        y += LABEL_H;
    }
    let vert_y = y;
    if !verts.is_empty() {
        y += LABEL_H;
    }
    let rows_top = y;
    let rows_bottom = rows_top + rows.len() as f32 * row;
    let bottom_axis_y = rows_bottom;
    let height = bottom_axis_y + LABEL_H + MARGIN;
    p.right = x1;
    let Some((t0, t1)) = gantt.range() else {
        return finish(p, title, height.max(MARGIN * 2.0 + title_h));
    };
    let span = (t1 - t0) as f64;
    let x = |t: Time| x0 + ((t - t0) as f64 / span * f64::from(CHART_W)) as f32;

    // Section bands, and their names.
    let mut r = 0;
    while r < rows.len() {
        let s = rows[r].section;
        let n = rows[r..].iter().take_while(|row| row.section == s).count();
        let band = BoxF {
            x: MARGIN,
            y: rows_top + r as f32 * row,
            w: x1 - MARGIN,
            h: n as f32 * row,
        };
        let fill = branch_color(theme, s % 4)
            .with_alpha(0x24)
            .over(theme.background);
        p.rect(band, fill);
        if let Some(name) = gantt.sections[s].name.as_deref() {
            p.text_at(name, MARGIN + PAD, band.y + band.h / 2.0, fs, theme.text);
        }
        r += n;
    }
    // Excluded days.
    let grey = if luminance(theme.background) < 0.5 {
        Color::rgb(0x333333)
    } else {
        Color::rgb(0xe6e6e6)
    };
    for d in gantt.excluded_days() {
        let (a, b) = (x(d).max(x0), x(d + DAY).min(x1));
        if b > a {
            let h = rows_bottom - rows_top;
            p.rect(
                BoxF {
                    x: a,
                    y: rows_top,
                    w: b - a,
                    h,
                },
                grey,
            );
        }
    }
    // Colored days, runs of one color as one rectangle. The color is half as strong as a
    // bar's, so the names drawn over it can be read on either theme.
    let (first, last) = (t0.div_euclid(DAY), (t1 - 1).max(t0).div_euclid(DAY));
    let mut colored = gantt.day_colors.range(first..=last).peekable();
    while let Some((&day, color)) = colored.next() {
        let mut end = day;
        while colored
            .next_if(|&(&n, c)| n == end + 1 && c == color)
            .is_some()
        {
            end += 1;
        }
        let (a, b) = (x(day * DAY).max(x0), x((end + 1) * DAY).min(x1));
        if let Some(c) = parse_color(color).filter(|_| b > a) {
            let b = BoxF {
                x: a,
                y: rows_top,
                w: b - a,
                h: rows_bottom - rows_top,
            };
            p.rect(b, c.with_alpha(0x80).over(theme.background));
        }
    }
    // Grid lines and tick labels.
    let grid = Stroke {
        width: 1.0,
        color: theme.edge.with_alpha(0x40).over(theme.background),
        dash: None,
    };
    let mut last_label = f32::NEG_INFINITY;
    for t in gantt.ticks() {
        let tx = x(t);
        p.line(Pt::new(tx, rows_top), Pt::new(tx, rows_bottom), grid);
        let label = gantt.label(t);
        let w = p.width(&label, small);
        let lx = tx - w / 2.0;
        if lx < last_label + 4.0 {
            continue;
        }
        last_label = lx + w;
        p.text_at(&label, lx, bottom_axis_y + LABEL_H / 2.0, small, theme.text);
        if gantt.top_axis {
            p.text_at(&label, lx, top_axis_y + LABEL_H / 2.0, small, theme.text);
        }
    }
    // Bars. Task `n`, by its place among every section's tasks, is owned by `Owner::Node(n)`
    // (WYSIWY-28).
    let firsts: Vec<usize> = (gantt.sections.iter())
        .scan(0, |n, s| {
            let first = *n;
            *n += s.tasks.len();
            Some(first)
        })
        .collect();
    for (r, grow) in rows.iter().enumerate() {
        let section = &gantt.sections[grow.section];
        let cy = rows_top + (r as f32 + 0.5) * row;
        for &i in &grow.tasks {
            let task = &section.tasks[i];
            p.owner = Owner::Node(firsts[grow.section] + i);
            let (mut fill, mut line) = task_colors(theme, task.tags);
            if let Some((f, l)) = &task.colors {
                fill = parse_color(f).unwrap_or(fill);
                line = l.as_deref().and_then(parse_color).unwrap_or(theme.edge);
            }
            let stroke = Stroke {
                width: 1.5,
                color: line,
                dash: None,
            };
            let tw = p.width(&task.name, small);
            if task.tags.milestone {
                let mx = x(task.start + (task.drawn_end - task.start) / 2);
                let h = BAR / 2.0;
                let diamond = [(mx, cy - h), (mx + h, cy), (mx, cy + h), (mx - h, cy)];
                p.path(shapes::polygon(&diamond), Some(fill), Some(stroke));
                p.text_at(&task.name, mx + h + PAD / 2.0, cy, small, theme.text);
                continue;
            }
            let (a, b) = (x(task.start), x(task.drawn_end).max(x(task.start) + 1.0));
            let bar = BoxF {
                x: a,
                y: cy - BAR / 2.0,
                w: b - a,
                h: BAR,
            };
            p.path(shapes::rounded(bar, 3.0), Some(fill), Some(stroke));
            if tw + PAD <= bar.w {
                p.text_at(&task.name, a + (bar.w - tw) / 2.0, cy, small, ink(fill));
            } else if b + PAD / 2.0 + tw <= x1 || a - PAD / 2.0 - tw < x0 {
                p.text_at(&task.name, b + PAD / 2.0, cy, small, theme.text);
            } else {
                p.text_at(&task.name, a - PAD / 2.0 - tw, cy, small, theme.text);
            }
        }
    }
    p.owner = Owner::Diagram;
    // `vert` tasks: a line across the rows with the name above.
    let vert_stroke = Stroke {
        width: 2.0,
        color: theme.edge,
        dash: Some((6.0, 3.0)),
    };
    for (n, name, t) in verts {
        p.owner = Owner::Node(n);
        let vx = x(t);
        p.line(
            Pt::new(vx, vert_y + LABEL_H),
            Pt::new(vx, rows_bottom),
            vert_stroke,
        );
        let w = p.width(name, small);
        p.text_at(
            name,
            vx - w / 2.0,
            vert_y + LABEL_H / 2.0,
            small,
            theme.text,
        );
    }
    p.owner = Owner::Diagram;
    // Today.
    if let Some(stroke) = today_stroke(&gantt.today_marker)
        && (t0..=t1).contains(&gantt.now)
    {
        let tx = x(gantt.now);
        p.line(Pt::new(tx, rows_top), Pt::new(tx, rows_bottom), stroke);
    }
    finish(p, title, height)
}

/// The scene, as wide as what was drawn, with the title centered above.
fn finish<M: TextMetrics>(p: Painter<'_, M>, title: Option<&str>, height: f32) -> Scene {
    let size = p.theme.font_size * 1.2;
    let formula_w = title
        .and_then(|t| title_extent(p.metrics, &p.formulas, p.theme, t, p.tags))
        .map(|e| e.0);
    let title_w = formula_w.or_else(|| title.map(|t| p.width(t, size)));
    let width = (p.right + MARGIN).max(title_w.unwrap_or(0.0) + 2.0 * MARGIN);
    let at = (width / 2.0, MARGIN);
    let formula_title =
        title.and_then(|t| title_elements(p.metrics, &p.formulas, p.theme, t, p.tags, at));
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
                    center: Pt::new(width / 2.0, MARGIN + p.theme.line_height / 2.0),
                    size,
                    color: p.theme.text,
                    style: TextStyle::default(),
                },
            },
        );
    }
    Scene {
        width,
        height,
        background: p.theme.background,
        elements,
        links: p.links,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_styles() {
        assert_eq!(today_stroke(&TodayMarker::Off), None);
        let s = today_stroke(&TodayMarker::Style(
            "stroke-width:5px,stroke:#00f,opacity:0.5".to_owned(),
        ))
        .unwrap();
        assert_eq!(s.width, 5.0);
        assert_eq!(s.color, Color::rgb(0x0000ff).with_alpha(128));
        let d = today_stroke(&TodayMarker::Default).unwrap();
        assert_eq!(d.color, Color::rgb(0xff0000));
    }

    #[test]
    fn out_of_range_today_widths_keep_the_default() {
        let default = today_stroke(&TodayMarker::Default).unwrap().width;
        for w in ["1e30", "-5px", "NaN", "inf"] {
            let s = today_stroke(&TodayMarker::Style(format!("stroke-width:{w},stroke:#00f")));
            assert_eq!(s.unwrap().width, default, "{w}");
        }
        let s = today_stroke(&TodayMarker::Style("stroke-width:0".to_owned()));
        assert_eq!(s.unwrap().width, 0.0);
    }

    #[test]
    fn colors() {
        let t = &Theme::LIGHT;
        let crit = Tags {
            crit: true,
            ..Tags::default()
        };
        assert_eq!(task_colors(t, crit).0, Color::rgb(0xff8888));
        let crit_done = Tags { done: true, ..crit };
        assert_eq!(
            task_colors(t, crit_done),
            (Color::rgb(0xd3d3d3), Color::rgb(0xff8888))
        );
        let active = Tags {
            active: true,
            ..Tags::default()
        };
        assert_eq!(task_colors(t, active).0, Color::rgb(0xbfc7ff));
        assert_ne!(
            task_colors(&Theme::DARK, Tags::default()),
            task_colors(t, Tags::default())
        );
    }
}
