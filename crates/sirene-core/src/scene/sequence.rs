//! Sequence diagram to scene (MSEQ-3, MSEQ-4).

use super::mathtext::{self, Formulas, Title};
use super::paint::text_on;
use super::shapes::{self, BoxF, PAD_X, PAD_Y};
use super::{
    Color, Element, Link, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics, TextStyle,
    Theme, parse_color,
};
use crate::flowchart::{Delim, Shape, Span};
use crate::plantuml::creole;
use crate::sequence::layout::{self, Placed, Sizes, Spacing};
use crate::sequence::{
    BlockKind, Event, Head, LineStyle, Number, Participant, ParticipantKind, Sequence,
};

const SPACING: Spacing = Spacing {
    margin: 16.0,
    col_gap: 40.0,
    label_pad: 12.0,
    label_gap: 4.0,
    arrow_h: 0.0,
    row_gap: 14.0,
    self_w: 36.0,
    self_h: 20.0,
    note_gap: 10.0,
    frame_pad: 12.0,
    frame_top: 10.0,
    divider_h: 10.0,
    frame_end: 12.0,
    bar_w: 10.0,
    group_pad: 10.0,
    group_title_h: 24.0,
};

/// Narrowest header.
const MIN_W: f32 = 90.0;
/// Height of an actor's stick figure.
const FIGURE: f32 = 44.0;
/// Height of a boundary, control, or entity symbol.
const ICON: f32 = 32.0;
/// Radius of a symbol's circle.
const ICON_R: f32 = 12.0;
/// Space between a figure or symbol and its label.
const BELOW: f32 = 4.0;
/// Offset of the back box of `collections`.
const STACK: f32 = 6.0;
/// Radius of a queue's end ellipses.
const QUEUE_RX: f32 = 8.0;
/// Padding inside a note.
const NOTE_PAD: f32 = 10.0;
/// Padding inside a frame's tab.
const TAB_PAD: f32 = 8.0;
/// Arrowhead length and half width.
const HEAD: f32 = 10.0;
const HEAD_HALF: f32 = 5.0;
/// Radius of the circle of a central connection (`()`).
const CIRCLE: f32 = 4.0;
/// Radius of an `autonumber` badge.
const BADGE: f32 = 9.0;

struct Painter<'a, M> {
    metrics: &'a M,
    theme: &'a Theme,
    elements: Vec<Element>,
    /// Who what is drawn next belongs to: participant `i`'s header and lifeline are
    /// `Owner::Node(i)`, the `n`th message `Owner::Edge(n)` (DISPLA-1).
    owner: Owner,
    /// The color of labels: the theme's, or one that reads on a fill of their own.
    ink: Color,
    /// The delimiters of a formula in labels, messages, and notes, if they are read.
    math: Option<crate::flowchart::Delim>,
    /// The formulas typeset so far in this render.
    formulas: Formulas,
}

fn solid(width: f32, color: Color) -> Stroke {
    Stroke {
        width,
        color,
        dash: None,
    }
}

fn dashed(width: f32, color: Color) -> Stroke {
    Stroke {
        width,
        color,
        dash: Some((5.0, 4.0)),
    }
}

fn rect(b: BoxF) -> Vec<Segment> {
    shapes::polygon(&[
        (b.x, b.y),
        (b.right(), b.y),
        (b.right(), b.bottom()),
        (b.x, b.bottom()),
    ])
}

fn line(a: Pt, b: Pt) -> Vec<Segment> {
    vec![Segment::Move(a), Segment::Line(b)]
}

impl<M: TextMetrics> Painter<'_, M> {
    fn width(&self, text: &str) -> f32 {
        self.metrics.width(text, self.theme.font_size)
    }

    /// The runs of `lines` when the diagram reads formulas or markup and some line has some.
    fn runs(&self, lines: &[String]) -> Option<Vec<Vec<Span>>> {
        mathtext::source_runs(lines, self.math?)
    }

    /// The runs of a PlantUML note's lines (PCREO-4); `None` in a Mermaid diagram.
    fn note_runs(&self, lines: &[String]) -> Option<Vec<Vec<Span>>> {
        (self.math == Some(Delim::Latex)).then(|| creole::block(lines.iter().cloned()))
    }

    /// The width and height of a note's lines.
    fn measure_note(&self, lines: &[String]) -> (f32, f32) {
        match self.note_runs(lines) {
            Some(runs) => mathtext::block_size(self.metrics, &self.formulas, self.theme, &runs),
            None => self.measure(lines),
        }
    }

    /// Draws a note's lines, centered on `cx` with the first one's top at `top`; PlantUML's are
    /// aligned at their left.
    fn note_lines(&mut self, lines: &[String], cx: f32, top: f32) {
        let Some(runs) = self.note_runs(lines) else {
            return self.lines(lines, cx, top);
        };
        let (m, f, t) = (self.metrics, &self.formulas, self.theme);
        let (_, h) = mathtext::block_size(m, f, t, &runs);
        let center = Pt::new(cx, top + h / 2.0);
        for primitive in mathtext::draw_lines_left(m, f, t, &runs, center, self.ink) {
            self.elements.push(Element {
                owner: self.owner,
                primitive,
            });
        }
    }

    /// The delimiters read in the positions that only PlantUML has a formula in: a frame's tab, a
    /// separator, a delay, a group's title, and the diagram's title. Mermaid typesets a block's
    /// label and its dividers, but not a group's title or the diagram's.
    fn tags(&self) -> Option<Delim> {
        self.math.filter(|d| *d == Delim::Latex)
    }

    /// The lines of `text` as runs, with the formulas and markup of `delim` read, and its text in
    /// bold when `bold`.
    fn runs_of(&self, text: &str, delim: Option<Delim>, bold: bool) -> Vec<Vec<Span>> {
        text.split('\n')
            .map(|line| {
                let mut runs = match delim.filter(|d| d.styled(line)) {
                    Some(d) => d.runs(line),
                    None => vec![Span::plain(line)],
                };
                for s in runs.iter_mut().filter(|s| !s.math) {
                    s.bold |= bold;
                }
                runs
            })
            .collect()
    }

    /// The width and height of `text`, in bold when `bold`: a line with a formula is as tall as
    /// the formula needs (LEMB-4).
    fn size1(&self, text: &str, bold: bool) -> (f32, f32) {
        self.size_of(&self.runs_of(text, self.tags(), bold))
    }

    /// [`Painter::size1`] for a block's label or divider.
    fn size_block(&self, text: &str) -> (f32, f32) {
        self.size_of(&self.runs_of(text, self.math, false))
    }

    fn size_of(&self, runs: &[Vec<Span>]) -> (f32, f32) {
        mathtext::block_size(self.metrics, &self.formulas, self.theme, runs)
    }

    /// Draws `text` centered on `center`: formulas as paths on a common baseline.
    fn draw1(&mut self, text: &str, center: Pt, bold: bool) {
        let runs = self.runs_of(text, self.tags(), bold);
        self.draw_runs(&runs, center);
    }

    /// [`Painter::draw1`] for a block's label or divider.
    fn draw_block(&mut self, text: &str, center: Pt) {
        let runs = self.runs_of(text, self.math, false);
        self.draw_runs(&runs, center);
    }

    fn draw_runs(&mut self, runs: &[Vec<Span>], center: Pt) {
        let (m, f, t) = (self.metrics, &self.formulas, self.theme);
        for primitive in mathtext::draw_lines(m, f, t, runs, center, self.ink) {
            self.elements.push(Element {
                owner: self.owner,
                primitive,
            });
        }
    }

    /// The width and height of `lines`: a line with a tall formula is taller (LEMB-4).
    fn measure(&self, lines: &[String]) -> (f32, f32) {
        if let Some(runs) = self.runs(lines) {
            return mathtext::block_size(self.metrics, &self.formulas, self.theme, &runs);
        }
        let w = lines.iter().map(|l| self.width(l)).fold(0.0, f32::max);
        (w, lines.len() as f32 * self.theme.line_height)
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

    fn text_at(&mut self, text: &str, center: Pt, size: f32, color: Color, style: TextStyle) {
        if text.is_empty() {
            return;
        }
        self.elements.push(Element {
            owner: self.owner,
            primitive: Primitive::Text {
                text: text.to_owned(),
                center,
                size,
                color,
                style,
            },
        });
    }

    /// `lines` centered on `cx`, the first line's top at `top`.
    fn lines(&mut self, lines: &[String], cx: f32, top: f32) {
        let lh = self.theme.line_height;
        let color = self.ink;
        if let Some(runs) = self.runs(lines) {
            let (_, h) = mathtext::block_size(self.metrics, &self.formulas, self.theme, &runs);
            let center = Pt::new(cx, top + h / 2.0);
            let (m, f, t) = (self.metrics, &self.formulas, self.theme);
            for primitive in mathtext::draw_lines(m, f, t, &runs, center, color) {
                self.elements.push(Element {
                    owner: self.owner,
                    primitive,
                });
            }
            return;
        }
        for (i, l) in lines.iter().enumerate() {
            let center = Pt::new(cx, top + (i as f32 + 0.5) * lh);
            self.text_at(l, center, self.theme.font_size, color, TextStyle::default());
        }
    }

    /// The size of a header for `kind` around `lines`.
    fn header_size(&self, kind: ParticipantKind, lines: &[String]) -> (f32, f32) {
        let (tw, th) = self.measure(lines);
        let w = (tw + 2.0 * PAD_X).max(MIN_W);
        match kind {
            ParticipantKind::Participant => (w, th + 2.0 * PAD_Y),
            ParticipantKind::Collections => (w + STACK, th + 2.0 * PAD_Y + STACK),
            ParticipantKind::Database => {
                let (_, h) = shapes::size(Shape::Cylinder, w - 2.0 * PAD_X, th);
                (w, h)
            }
            ParticipantKind::Queue => (w + 2.0 * QUEUE_RX, th + 2.0 * PAD_Y),
            ParticipantKind::Actor => (tw.max(40.0), FIGURE + BELOW + th),
            ParticipantKind::Boundary | ParticipantKind::Control | ParticipantKind::Entity => {
                (tw.max(2.0 * ICON_R + 24.0), ICON + BELOW + th)
            }
            ParticipantKind::Hidden => (0.0, 0.0),
        }
    }

    /// Runs `draw` with labels in `ink`, or else in a color that reads on `fill`, when there is
    /// one.
    fn on(&mut self, fill: Option<Color>, ink: Option<Color>, draw: impl FnOnce(&mut Self)) {
        let before = self.ink;
        if let Some(ink) = ink.or(fill.map(|f| text_on(f, self.theme))) {
            self.ink = ink;
        }
        draw(self);
        self.ink = before;
    }

    /// Draws the header of `part` filling `b`.
    fn header(&mut self, part: &Participant, b: BoxF) {
        let (kind, lines) = (part.kind, &part.label);
        let fill = Some(part.color.unwrap_or(self.theme.node_fill));
        let stroke = Some(solid(1.5, part.border.unwrap_or(self.theme.node_stroke)));
        let cx = b.x + b.w / 2.0;
        let (_, th) = self.measure(lines);
        let centered = |p: &mut Self, t: BoxF| {
            p.on(part.color, part.text_color, |p| {
                p.lines(lines, t.x + t.w / 2.0, t.y + (t.h - th) / 2.0)
            })
        };
        // The label of a figure is under it.
        let under = |p: &mut Self, y: f32| {
            p.on(None, part.text_color, |p| p.lines(lines, cx, y));
        };
        match kind {
            ParticipantKind::Participant => {
                self.path(shapes::rounded(b, 4.0), fill, stroke);
                centered(self, b);
            }
            ParticipantKind::Collections => {
                let back = BoxF {
                    x: b.x + STACK,
                    y: b.y,
                    w: b.w - STACK,
                    h: b.h - STACK,
                };
                let front = BoxF {
                    x: b.x,
                    y: b.y + STACK,
                    ..back
                };
                self.path(rect(back), fill, stroke);
                self.path(rect(front), fill, stroke);
                centered(self, front);
            }
            ParticipantKind::Database => {
                let o = shapes::outline(Shape::Cylinder, b);
                self.path(o.body, fill, stroke);
                for l in o.lines {
                    self.path(l, None, stroke);
                }
                centered(self, shapes::text_box(Shape::Cylinder, b));
            }
            ParticipantKind::Queue => {
                let (x, y, r, bottom) = (b.x, b.y, b.right(), b.bottom());
                let ry = b.h / 2.0;
                let arc = |sweep, to: Pt| Segment::Arc {
                    radii: Pt::new(QUEUE_RX, ry),
                    large: false,
                    sweep,
                    to,
                };
                let body = vec![
                    Segment::Move(Pt::new(x + QUEUE_RX, y)),
                    Segment::Line(Pt::new(r - QUEUE_RX, y)),
                    arc(true, Pt::new(r - QUEUE_RX, bottom)),
                    Segment::Line(Pt::new(x + QUEUE_RX, bottom)),
                    arc(true, Pt::new(x + QUEUE_RX, y)),
                    Segment::Close,
                ];
                self.path(body, fill, stroke);
                let inner = vec![
                    Segment::Move(Pt::new(r - QUEUE_RX, y)),
                    arc(false, Pt::new(r - QUEUE_RX, bottom)),
                ];
                self.path(inner, None, stroke);
                centered(
                    self,
                    BoxF {
                        w: b.w - 2.0 * QUEUE_RX,
                        ..b
                    },
                );
            }
            ParticipantKind::Actor => {
                let y = b.y;
                let s = stroke;
                self.path(shapes::ellipse(Pt::new(cx, y + 8.0), 7.0, 7.0), fill, s);
                self.path(line(Pt::new(cx, y + 15.0), Pt::new(cx, y + 30.0)), None, s);
                self.path(
                    line(Pt::new(cx - 12.0, y + 20.0), Pt::new(cx + 12.0, y + 20.0)),
                    None,
                    s,
                );
                self.path(
                    line(Pt::new(cx, y + 30.0), Pt::new(cx - 10.0, y + 42.0)),
                    None,
                    s,
                );
                self.path(
                    line(Pt::new(cx, y + 30.0), Pt::new(cx + 10.0, y + 42.0)),
                    None,
                    s,
                );
                under(self, y + FIGURE + BELOW);
            }
            ParticipantKind::Boundary | ParticipantKind::Control | ParticipantKind::Entity => {
                let cy = b.y + ICON / 2.0;
                let c = match kind {
                    ParticipantKind::Boundary => Pt::new(cx + 6.0, cy),
                    _ => Pt::new(cx, cy),
                };
                self.path(shapes::ellipse(c, ICON_R, ICON_R), fill, stroke);
                match kind {
                    ParticipantKind::Boundary => {
                        let bar = c.x - ICON_R - 8.0;
                        self.path(
                            line(Pt::new(bar, cy - ICON_R), Pt::new(bar, cy + ICON_R)),
                            None,
                            stroke,
                        );
                        self.path(
                            line(Pt::new(bar, cy), Pt::new(c.x - ICON_R, cy)),
                            None,
                            stroke,
                        );
                    }
                    ParticipantKind::Control => {
                        let top = cy - ICON_R;
                        let chevron = vec![
                            Segment::Move(Pt::new(cx + 5.0, top - 4.0)),
                            Segment::Line(Pt::new(cx - 1.0, top)),
                            Segment::Line(Pt::new(cx + 5.0, top + 4.0)),
                        ];
                        self.path(chevron, None, stroke);
                    }
                    _ => {
                        let under = cy + ICON_R + 2.0;
                        self.path(
                            line(Pt::new(cx - ICON_R, under), Pt::new(cx + ICON_R, under)),
                            None,
                            stroke,
                        );
                    }
                }
                under(self, b.y + ICON + BELOW);
            }
            ParticipantKind::Hidden => {}
        }
    }

    /// An arrowhead of `head` with its tip at `tip`, pointing along `dir` (+1 right, -1 left).
    /// Returns where the line should stop.
    fn head(&mut self, head: Head, tip: Pt, dir: f32, color: Color) -> Pt {
        let base = Pt::new(tip.x - dir * HEAD, tip.y);
        match head {
            Head::None => tip,
            Head::Filled => {
                let tri = shapes::polygon(&[
                    (base.x, base.y - HEAD_HALF),
                    (tip.x, tip.y),
                    (base.x, base.y + HEAD_HALF),
                ]);
                self.path(tri, Some(color), None);
                base
            }
            Head::Open => {
                let chevron = vec![
                    Segment::Move(Pt::new(base.x, base.y - HEAD_HALF)),
                    Segment::Line(tip),
                    Segment::Line(Pt::new(base.x, base.y + HEAD_HALF)),
                ];
                self.path(chevron, None, Some(solid(1.5, color)));
                tip
            }
            Head::HalfTop | Head::HalfBottom => {
                let half = if head == Head::HalfTop {
                    -HEAD_HALF
                } else {
                    HEAD_HALF
                };
                let tri =
                    shapes::polygon(&[(base.x, base.y + half), (tip.x, tip.y), (base.x, base.y)]);
                self.path(tri, Some(color), None);
                base
            }
            Head::StickTop | Head::StickBottom => {
                let half = if head == Head::StickTop {
                    -HEAD_HALF
                } else {
                    HEAD_HALF
                };
                self.path(
                    line(Pt::new(base.x, base.y + half), tip),
                    None,
                    Some(solid(1.5, color)),
                );
                tip
            }
            Head::Cross => {
                let c = Pt::new(tip.x - dir * HEAD_HALF, tip.y);
                let d = HEAD_HALF;
                self.path(
                    line(Pt::new(c.x - d, c.y - d), Pt::new(c.x + d, c.y + d)),
                    None,
                    Some(solid(1.5, color)),
                );
                self.path(
                    line(Pt::new(c.x - d, c.y + d), Pt::new(c.x + d, c.y - d)),
                    None,
                    Some(solid(1.5, color)),
                );
                tip
            }
        }
    }

    /// A frame's tab, `w` by `h`, in the top-left corner of `b`, holding `name` in bold and
    /// filled with `color` when it has one.
    fn tab(&mut self, b: BoxF, name: &str, color: Option<Color>, w: f32, h: f32) {
        let tab = shapes::polygon(&[
            (b.x, b.y),
            (b.x + w, b.y),
            (b.x + w, b.y + h - 6.0),
            (b.x + w - 6.0, b.y + h),
            (b.x, b.y + h),
        ]);
        self.path(
            tab,
            Some(color.unwrap_or(self.theme.edge_label_fill)),
            Some(solid(1.0, self.theme.edge)),
        );
        let center = Pt::new(b.x + w / 2.0, b.y + h / 2.0);
        self.on(color, None, |p| p.draw1(name, center, true));
    }

    /// The circle of a central connection, centered on `at`.
    fn circle(&mut self, at: Pt, color: Color) {
        self.path(
            shapes::ellipse(at, CIRCLE, CIRCLE),
            Some(self.theme.background),
            Some(solid(1.5, color)),
        );
    }

    /// An `autonumber` badge at the start `at` of a message running along `dir`: centered on it,
    /// or on the lifeline's other side when a head or circle is there (`beside`). It is wider for
    /// a number that would not fit a circle.
    fn badge(&mut self, n: Number, at: Pt, dir: f32, beside: bool, color: Color) {
        let text = n.to_string();
        let size = self.theme.font_size * 0.75;
        let half = (self.metrics.width(&text, size) / 2.0 + 2.0).max(BADGE);
        let at = if beside {
            Pt::new(at.x - dir * (CIRCLE + 2.0 + half), at.y)
        } else {
            at
        };
        let shape = if half > BADGE {
            let b = BoxF {
                x: at.x - half,
                y: at.y - BADGE,
                w: 2.0 * half,
                h: 2.0 * BADGE,
            };
            shapes::rounded(b, BADGE)
        } else {
            shapes::ellipse(at, BADGE, BADGE)
        };
        self.path(shape, Some(color), None);
        let bg = self.theme.background;
        self.text_at(&text, at, size, bg, TextStyle::default());
    }
}

/// Height of a delay without text, and of a separator's rule.
const DELAY: f32 = 24.0;
const RULE: f32 = 3.0;

/// A frame's fill: `color` as given, or thinned until the theme's text reads on it.
fn tint(color: Color, theme: &Theme) -> Color {
    if text_on(color, theme) == theme.text {
        color
    } else {
        color.with_alpha(color.a / 4).over(theme.background)
    }
}

fn bracketed(label: &str) -> String {
    if label.is_empty() {
        String::new()
    } else {
        format!("[{label}]")
    }
}

/// Draws `seq` (MSEQ-3, MSEQ-4).
pub fn sequence(seq: &Sequence, metrics: &impl TextMetrics, theme: &Theme) -> Scene {
    let mut p = Painter {
        metrics,
        theme,
        elements: Vec::new(),
        owner: Owner::Diagram,
        ink: theme.text,
        math: seq.math,
        formulas: Formulas::default(),
    };
    let lh = theme.line_height;
    let title = Title::new(seq.title.as_deref(), p.tags(), metrics, &p.formulas, theme);
    let headers: Vec<(f32, f32)> = seq
        .participants
        .iter()
        .map(|part| p.header_size(part.kind, &part.label))
        .collect();
    let tab_w = |p: &Painter<_>, name: &str| p.size1(name, true).0 + 2.0 * TAB_PAD;
    let tab_h = lh + 4.0;
    // A frame's tab is as tall as its lines and its tallest formula need.
    let tab_height = |p: &Painter<_>, name: &str, after: &str| {
        tab_h.max(p.size1(name, true).1.max(p.size_block(after).1) + 4.0)
    };
    let sizes = Sizes {
        headers: headers.clone(),
        events: seq
            .events
            .iter()
            .map(|e| match e {
                Event::Message(m) => p.measure(&m.text),
                Event::Note(n) => {
                    let (w, h) = p.measure_note(&n.text);
                    ((w + 2.0 * NOTE_PAD).max(60.0), h + 2.0 * NOTE_PAD)
                }
                Event::Start(b) if b.kind == BlockKind::Rect => (0.0, 0.0),
                Event::Start(b) => {
                    let (name, after) = b.kind.tab(&b.label);
                    let w = tab_w(&p, &name) + 2.0 * TAB_PAD + p.size_block(&after).0;
                    (w, tab_height(&p, &name, &after))
                }
                Event::Divider(d) if d.label.is_empty() => (0.0, 0.0),
                Event::Divider(d) => {
                    let (w, h) = p.size_block(&bracketed(&d.label));
                    (w + 4.0 * TAB_PAD, h.max(lh))
                }
                Event::Ref { text, .. } => {
                    let (w, h) = p.measure(text);
                    let w = (w + 2.0 * NOTE_PAD).max(tab_w(&p, "ref") + 2.0 * TAB_PAD);
                    (w, tab_h + h + NOTE_PAD)
                }
                Event::Separator(t) if t.is_empty() => (0.0, RULE),
                Event::Separator(t) => {
                    let (w, h) = p.size1(t, false);
                    (w + 4.0 * TAB_PAD, h.max(lh) + PAD_Y)
                }
                Event::Delay(Some(t)) if !t.is_empty() => {
                    let (w, h) = p.size1(t, false);
                    (w, h.max(lh) + DELAY)
                }
                Event::Delay(_) => (0.0, DELAY),
                Event::Space(None) => (0.0, lh),
                Event::Space(Some(px)) => (0.0, *px as f32),
                _ => (0.0, 0.0),
            })
            .collect(),
        title_h: title.as_ref().map_or(0.0, |t| t.h + 12.0),
        group_title_h: seq
            .groups
            .iter()
            .filter_map(|g| g.title.as_deref())
            .map(|t| p.size1(t, true).1)
            .fold(0.0, f32::max),
        groups: seq
            .groups
            .iter()
            .map(|g| {
                g.title
                    .as_deref()
                    .map_or(0.0, |t| p.size1(t, true).0 + 2.0 * TAB_PAD)
            })
            .collect(),
    };
    let group_title_h = SPACING.group_title_h.max(sizes.group_title_h);
    let l = layout::layout(seq, &sizes, &SPACING);
    let header_h = l.header_h;
    let lifeline = theme.edge.with_alpha(0x60).over(theme.background);

    // Groups.
    for g in &l.groups {
        let group = &seq.groups[g.group];
        let fill = group
            .color
            .as_deref()
            .and_then(parse_color)
            .filter(|c| c.a > 0)
            .map(|c| c.with_alpha(0x50).over(theme.background));
        let b = BoxF {
            x: g.x0,
            y: g.y0,
            w: g.x1 - g.x0,
            h: g.y1 - g.y0,
        };
        p.path(rect(b), fill, Some(solid(1.0, theme.cluster_stroke)));
        if let Some(t) = &group.title {
            let center = Pt::new(
                b.x + b.w / 2.0,
                g.y0 + SPACING.group_pad / 2.0 + group_title_h / 2.0,
            );
            p.draw1(t, center, true);
        }
    }

    // `rect` backgrounds and the fills of frames behind the lifelines, inner ones on top.
    for f in l.frames.iter().rev() {
        let Event::Start(block) = &seq.events[f.event] else {
            continue;
        };
        let first = if block.kind == BlockKind::Rect {
            Some(parse_color(&block.label).unwrap_or(theme.cluster_fill))
        } else {
            block.fill.map(|c| tint(c, theme))
        };
        // Each part of the frame, from its top or divider down to the next one.
        let mut parts = vec![(f.y0, first)];
        for &(k, y) in &f.dividers {
            if let Event::Divider(d) = &seq.events[k] {
                parts.push((y, d.fill.map(|c| tint(c, theme))));
            }
        }
        let ends: Vec<f32> = parts.iter().skip(1).map(|&(y, _)| y).collect();
        for ((y, fill), end) in parts.into_iter().zip(ends.into_iter().chain([f.y1])) {
            let b = BoxF {
                x: f.x0,
                y,
                w: f.x1 - f.x0,
                h: end - y,
            };
            if fill.is_some() {
                p.path(rect(b), fill, None);
            }
        }
    }

    // Lifelines, dashed through delays, and activation bars.
    let delays: Vec<(f32, f32)> = l
        .events
        .iter()
        .zip(&seq.events)
        .filter_map(|(place, e)| match (place, e) {
            (Placed::Band { y, h }, Event::Delay(_)) => Some((*y, y + h)),
            _ => None,
        })
        .collect();
    for (i, &x) in l.x.iter().enumerate() {
        if seq.participants[i].kind == ParticipantKind::Hidden {
            continue;
        }
        p.owner = Owner::Node(i);
        let mut y0 = l.head_y[i] + header_h;
        let y1 = l.life_end[i];
        for &(d0, d1) in &delays {
            let (d0, d1) = (d0.max(y0), d1.min(y1));
            if d0 >= d1 {
                continue;
            }
            p.path(
                line(Pt::new(x, y0), Pt::new(x, d0)),
                None,
                Some(solid(1.0, lifeline)),
            );
            p.path(
                line(Pt::new(x, d0), Pt::new(x, d1)),
                None,
                Some(dashed(1.0, lifeline)),
            );
            y0 = d1;
        }
        p.path(
            line(Pt::new(x, y0), Pt::new(x, y1)),
            None,
            Some(solid(1.0, lifeline)),
        );
    }
    p.owner = Owner::Diagram;
    let mut bars = l.bars.clone();
    bars.sort_by(|a, b| a.x.total_cmp(&b.x));
    for bar in &bars {
        let b = BoxF {
            x: bar.x - SPACING.bar_w / 2.0,
            y: bar.y0,
            w: SPACING.bar_w,
            h: (bar.y1 - bar.y0).max(4.0),
        };
        p.path(
            rect(b),
            Some(bar.color.unwrap_or(theme.edge_label_fill)),
            Some(solid(1.0, theme.edge)),
        );
    }

    // Frames.
    for f in &l.frames {
        let Event::Start(block) = &seq.events[f.event] else {
            continue;
        };
        if block.kind == BlockKind::Rect {
            continue;
        }
        let b = BoxF {
            x: f.x0,
            y: f.y0,
            w: f.x1 - f.x0,
            h: f.y1 - f.y0,
        };
        p.path(rect(b), None, Some(solid(1.0, theme.edge)));
        let (name, text) = block.kind.tab(&block.label);
        let tw = tab_w(&p, &name);
        let th = tab_height(&p, &name, &text);
        p.tab(b, &name, block.tab, tw, th);
        // Mermaid centers a frame's labels, the first beside its tab; PlantUML and ZenUML start
        // them at the left.
        let label_x = |x: f32, w: f32| {
            if seq.math == Some(Delim::DollarRaw) {
                (x + b.right()) / 2.0
            } else {
                x + TAB_PAD + w / 2.0
            }
        };
        let lw = p.size_block(&text).0;
        p.draw_block(&text, Pt::new(label_x(b.x + tw, lw), b.y + th / 2.0));
        for &(k, y) in &f.dividers {
            p.path(
                line(Pt::new(b.x, y), Pt::new(b.right(), y)),
                None,
                Some(dashed(1.0, theme.edge)),
            );
            if let Event::Divider(d) = &seq.events[k] {
                let text = bracketed(&d.label);
                let (w, h) = p.size_block(&text);
                let y = y + h.max(lh) / 2.0 + 2.0;
                p.draw_block(&text, Pt::new(label_x(b.x, w), y));
            }
        }
    }

    // Messages and notes.
    let mut message = 0;
    for (k, place) in l.events.iter().enumerate() {
        p.owner = Owner::Diagram;
        if let Event::Message(_) = &seq.events[k] {
            p.owner = Owner::Edge(message);
            message += 1;
        }
        match (*place, &seq.events[k]) {
            (Placed::Message { x0, x1, y, label_y }, Event::Message(m)) => {
                let color = m.color.unwrap_or(theme.edge);
                let weight = if m.bold { 3.0 } else { 1.5 };
                let stroke = match m.arrow.line {
                    LineStyle::Solid => solid(weight, color),
                    LineStyle::Dotted => dashed(weight, color),
                };
                let [c0, c1] = m.circles.map(|c| if c { CIRCLE } else { 0.0 });
                let at_start = m.arrow.both || m.arrow.reversed;
                let to_self = m.from == m.to;
                let dir = if to_self || x1 > x0 { 1.0 } else { -1.0 };
                // The far end: the target's lifeline, or back at the sender's, lower down.
                let (far, far_dir) = if to_self {
                    (Pt::new(x0, y + SPACING.self_h), -1.0)
                } else {
                    (Pt::new(x1, y), dir)
                };
                let end = Pt::new(far.x - far_dir * c1, far.y);
                let end = if m.arrow.reversed {
                    end
                } else {
                    p.head(m.arrow.head, end, far_dir, color)
                };
                let start = Pt::new(x0 + dir * c0, y);
                let start = if at_start {
                    p.head(m.arrow.head, start, -dir, color)
                } else {
                    start
                };
                if to_self {
                    let right = x0 + SPACING.self_w;
                    let path = vec![
                        Segment::Move(start),
                        Segment::Line(Pt::new(right, y)),
                        Segment::Line(Pt::new(right, far.y)),
                        Segment::Line(end),
                    ];
                    p.path(path, None, Some(stroke));
                    let (tw, _) = p.measure(&m.text);
                    p.lines(&m.text, x0 + SPACING.label_pad + tw / 2.0, label_y);
                } else {
                    p.path(line(start, end), None, Some(stroke));
                    p.lines(&m.text, (x0 + x1) / 2.0, label_y);
                }
                if m.circles[0] {
                    p.circle(Pt::new(x0, y), color);
                }
                if m.circles[1] {
                    p.circle(far, color);
                }
                if let Some(n) = m.number {
                    // The cross of a sender destroyed here is where the badge would be.
                    let ends = l.destroyed[m.from] && l.life_end[m.from] == y;
                    let beside = at_start || m.circles[0] || ends;
                    p.badge(n, Pt::new(x0, y), dir, beside, color);
                }
            }
            (Placed::Note { x, y, w, h }, Event::Note(n)) => {
                let b = BoxF { x, y, w, h };
                p.path(
                    rect(b),
                    Some(n.color.unwrap_or(theme.cluster_fill)),
                    Some(solid(1.0, n.border.unwrap_or(theme.cluster_stroke))),
                );
                p.on(n.color, n.text_color, |p| {
                    p.note_lines(&n.text, x + w / 2.0, y + NOTE_PAD)
                });
            }
            (Placed::Note { x, y, w, h }, Event::Ref { text, .. }) => {
                let b = BoxF { x, y, w, h };
                p.path(
                    rect(b),
                    Some(theme.background),
                    Some(solid(1.5, theme.edge)),
                );
                p.tab(b, "ref", None, tab_w(&p, "ref"), tab_h);
                p.lines(text, x + w / 2.0, y + tab_h);
            }
            (Placed::Band { y, h }, Event::Separator(t)) => {
                let (x0, x1) = (SPACING.margin, l.width - SPACING.margin);
                let mid = y + h / 2.0;
                for dy in [-RULE / 2.0, RULE / 2.0] {
                    p.path(
                        line(Pt::new(x0, mid + dy), Pt::new(x1, mid + dy)),
                        None,
                        Some(solid(1.0, theme.edge)),
                    );
                }
                if !t.is_empty() {
                    let w = p.size1(t, false).0 + 2.0 * TAB_PAD;
                    let b = BoxF {
                        x: (x0 + x1 - w) / 2.0,
                        y,
                        w,
                        h,
                    };
                    p.path(
                        rect(b),
                        Some(theme.edge_label_fill),
                        Some(solid(1.0, theme.edge)),
                    );
                    p.draw1(t, Pt::new((x0 + x1) / 2.0, y + h / 2.0), false);
                }
            }
            (Placed::Band { y, h }, Event::Delay(Some(t))) => {
                p.draw1(t, Pt::new(l.width / 2.0, y + h / 2.0), false);
            }
            _ => {}
        }
    }

    // Headers, and crosses where lifelines end early.
    for (i, part) in seq.participants.iter().enumerate() {
        p.owner = Owner::Node(i);
        let (w, h) = headers[i];
        let x = l.x[i] - w / 2.0;
        let top = BoxF {
            x,
            y: l.head_y[i] + header_h - h,
            w,
            h,
        };
        p.header(part, top);
        if l.destroyed[i] {
            let c = Pt::new(l.x[i], l.life_end[i]);
            let d = 8.0;
            let s = Some(solid(2.0, theme.edge));
            p.path(
                line(Pt::new(c.x - d, c.y - d), Pt::new(c.x + d, c.y + d)),
                None,
                s,
            );
            p.path(
                line(Pt::new(c.x - d, c.y + d), Pt::new(c.x + d, c.y - d)),
                None,
                s,
            );
        } else if !seq.hide_footbox {
            let bottom = BoxF {
                y: l.footer_y,
                ..top
            };
            p.header(part, bottom);
        }
    }
    p.owner = Owner::Diagram;

    let title_w = title.as_ref().map_or(0.0, |t| t.w + 2.0 * SPACING.margin);
    let width = l.width.max(title_w);
    let mut elements = p.elements;
    // Under a title wider than the diagram, the diagram is centered.
    if width > l.width {
        for e in &mut elements {
            e.primitive.translate(Pt::new((width - l.width) / 2.0, 0.0));
        }
    }
    if let Some(t) = title {
        let at = (width / 2.0, SPACING.margin);
        elements.splice(0..0, t.draw(metrics, &p.formulas, at));
    }
    let mut scene = Scene::new(width, l.height, theme.page_color(), elements);
    scene.links = links(seq);
    scene
}

/// The links of `seq`'s participants and messages (DISPLA-14).
fn links(seq: &Sequence) -> Vec<Link> {
    let participants =
        (seq.participants.iter().enumerate()).map(|(i, p)| (Owner::Node(i), &p.click, &p.tooltip));
    let messages = (seq.events.iter())
        .filter_map(|e| match e {
            Event::Message(m) => Some(m),
            _ => None,
        })
        .enumerate()
        .map(|(n, m)| (Owner::Edge(n), &m.click, &m.tooltip));
    participants
        .chain(messages)
        .filter_map(|(owner, click, tooltip)| Link::of(owner, click.as_ref(), tooltip.as_deref()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Approx;

    /// Where a frame's label and its `else` label are, as shares of the frame's width.
    fn labels(src: &str) -> [f32; 2] {
        let scene = crate::diagram::lower(src)
            .scene(&Approx, &Theme::LIGHT)
            .unwrap();
        let text = |t: &str| {
            let at = scene.elements.iter().find_map(|e| match &e.primitive {
                Primitive::Text { text, center, .. } if text.contains(t) => Some(center.x),
                _ => None,
            });
            at.unwrap_or_else(|| panic!("no `{t}` in {src}"))
        };
        // The dashed line of the divider is as wide as the frame.
        let (lo, hi) = (scene.elements.iter())
            .find_map(|e| match &e.primitive {
                Primitive::Path {
                    segments,
                    stroke: Some(s),
                    ..
                } if s.dash.is_some() => match segments[..] {
                    [Segment::Move(a), Segment::Line(b)] if a.y == b.y => Some((a.x, b.x)),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        [text("yes"), text("no")].map(|x| (x - lo) / (hi - lo))
    }

    /// Mermaid centers both labels of a frame, the first beside the tab, and PlantUML and ZenUML
    /// have both at the left (MSEQ-3).
    #[test]
    fn frame_labels_are_where_the_language_has_them() {
        let body = "alt yes\nlonger ->> other: a message to make it wide\nelse no\n\
                    longer ->> other: x\nend\n";
        let [first, other] = labels(&format!("sequenceDiagram\n{body}"));
        assert!((other - 0.5).abs() < 0.01, "{other}");
        assert!(first > 0.5 && first < 0.65, "{first}");

        let body = body.replace("->>", "->");
        let [first, other] = labels(&format!("@startuml\n{body}@enduml\n"));
        assert!(other < 0.2 && first < 0.4, "{first} {other}");
    }
}
