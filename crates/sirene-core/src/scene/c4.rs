//! C4 diagram to scene (MC4-3): elements as filled boxes, cylinders, and pipes in Mermaid's C4
//! colors with their type, label, technology, and description; boundaries as dashed boxes
//! headed at the top left. The relations rank the elements as a flowchart's edges do, or the
//! elements fill rows, with straight relations, as in Mermaid.

use std::collections::HashMap;

use super::packet::break_text;
use super::paint::{self, Px, Titles};
use super::shapes::BoxF;
use super::style::parse_color;
use super::{
    Color, Element, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics, TextStyle, Theme,
    shapes,
};
use crate::c4::layout::{self, Sizes};
use crate::c4::{Base, Body, C4};
use crate::flowchart::{Edge, Flowchart, Label, Measure, Node, Shape, Style, Subgraph};
use crate::layout::{Config, Layout, Rect, Route, Size, Spacing};

/// An element's width, as in Mermaid.
const WIDTH: f32 = 216.0;
const PAD: f32 = 12.0;
/// The person icon's size.
const ICON: f32 = 40.0;
const SMALL: f32 = 12.0;
const LARGE: f32 = 16.0;
/// Boundary lines and relation lines.
const GREY: Color = Color::rgb(0x444444);

/// Mermaid's fill, border, and text colors for an element.
fn palette(base: Base, external: bool) -> (Color, Color, Color) {
    let white = Color::rgb(0xffffff);
    let black = Color::rgb(0x000000);
    match (base, external) {
        (Base::Person, false) => (Color::rgb(0x08427b), Color::rgb(0x073b6f), white),
        (Base::Person, true) => (Color::rgb(0x686868), Color::rgb(0x8a8a8a), white),
        (Base::System, false) => (Color::rgb(0x1168bd), Color::rgb(0x3c7fc0), white),
        (Base::System, true) => (Color::rgb(0x999999), Color::rgb(0x8a8a8a), white),
        (Base::Container, false) => (Color::rgb(0x438dd5), Color::rgb(0x3c7fc0), white),
        (Base::Container, true) => (Color::rgb(0xb3b3b3), Color::rgb(0xa6a6a6), white),
        (Base::Component, false) => (Color::rgb(0x85bbf0), Color::rgb(0x78a8d8), black),
        (Base::Component, true) => (Color::rgb(0xcccccc), Color::rgb(0xbfbfbf), black),
    }
}

/// One line of text in a box.
struct Line {
    text: String,
    size: f32,
    style: TextStyle,
}

struct Text<'a, M> {
    metrics: &'a M,
    theme: &'a Theme,
}

impl<M: TextMetrics> Text<'_, M> {
    fn width(&self, l: &Line) -> f32 {
        self.metrics.styled_width(&l.text, l.size, l.style)
    }

    fn height(&self, l: &Line) -> f32 {
        l.size * self.theme.line_height / self.theme.font_size
    }

    /// `text` broken at spaces to fit `max`, and a word wider than `max` broken between
    /// characters, each line in `size` and `style`.
    fn wrap(&self, text: &str, size: f32, style: TextStyle, max: f32) -> Vec<Line> {
        let mut out = Vec::new();
        let mut push = |line: String| {
            let parts = break_text(self.metrics, &line, size, style, max);
            out.extend(parts.into_iter().map(|text| Line { text, size, style }));
        };
        for para in text.lines() {
            let mut cur = String::new();
            for word in para.split_whitespace() {
                let next = if cur.is_empty() {
                    word.to_owned()
                } else {
                    format!("{cur} {word}")
                };
                if !cur.is_empty() && self.metrics.styled_width(&next, size, style) > max {
                    push(std::mem::replace(&mut cur, word.to_owned()));
                } else {
                    cur = next;
                }
            }
            push(cur);
        }
        out
    }
}

const PLAIN: TextStyle = TextStyle {
    bold: false,
    italic: false,
};
const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
};
const ITALIC: TextStyle = TextStyle {
    bold: false,
    italic: true,
};

/// The gaps between ranks and within them, wider than a flowchart's for the larger boxes.
const CONFIG: Config = Config {
    vertical: Spacing {
        node_gap: 50,
        rank_gap: 36,
        cluster_cross_pad: 20,
        cluster_main_pad: 20,
        ..paint::CONFIG.vertical
    },
    ..paint::CONFIG
};

/// The sizes the layered layout asks for: the elements' and boundary headings' own, by id.
struct Boxes<'a, M> {
    px: &'a Px<'a, M>,
    nodes: HashMap<&'a str, Size>,
    headings: HashMap<&'a str, Size>,
}

impl<M: TextMetrics> Measure for Boxes<'_, M> {
    fn node(&self, node: &Node) -> Size {
        self.nodes
            .get(node.id.as_str())
            .copied()
            .unwrap_or_default()
    }

    fn edge_label(&self, label: &Label) -> Option<Size> {
        self.px.edge_label(label)
    }

    fn leads(&self, edge: &Edge) -> [i32; 2] {
        self.px.leads(edge)
    }

    fn subgraph_title(&self, subgraph: &Subgraph) -> Size {
        self.headings
            .get(subgraph.id.as_str())
            .copied()
            .unwrap_or_default()
    }

    fn note(&self, label: &Label) -> Size {
        self.px.note(label)
    }
}

pub fn c4(c: &C4, metrics: &impl TextMetrics, theme: &Theme) -> crate::Result<Scene> {
    let px = Px::new(metrics, theme);
    let t = Text { metrics, theme };
    let inner = WIDTH - 2.0 * PAD;
    // Each element's lines, above and below the person icon.
    let content: Vec<(Vec<Line>, Vec<Line>)> = c
        .elements
        .iter()
        .zip(&c.chart.nodes)
        .map(|(e, n)| {
            let top = vec![Line {
                text: format!("<<{}>>", e.type_name()),
                size: SMALL,
                style: PLAIN,
            }];
            let mut below = t.wrap(&n.label.text, LARGE, BOLD, inner);
            if let Some(techn) = &e.techn {
                below.extend(t.wrap(&format!("[{techn}]"), SMALL, ITALIC, inner));
            }
            if let Some(d) = &e.descr {
                below.extend(t.wrap(d, theme.font_size, PLAIN, inner));
            }
            (top, below)
        })
        .collect();
    let lines_h = |ls: &[Line]| ls.iter().map(|l| t.height(l)).sum::<f32>();
    let top_room = |i: usize| match c.elements[i].body {
        Body::Db => 10.0,
        _ => 0.0,
    };
    let node_size = |i: usize| -> (f64, f64) {
        let (top, below) = &content[i];
        let icon = if c.elements[i].base == Base::Person {
            ICON + 4.0
        } else {
            0.0
        };
        let h = 2.0 * PAD + top_room(i) + lines_h(top) + 4.0 + icon + lines_h(below);
        (f64::from(WIDTH), f64::from(h))
    };
    // Each boundary's heading: label, `[type]`, and description.
    let headings: Vec<Vec<Line>> = c
        .chart
        .subgraphs
        .iter()
        .zip(&c.boundaries)
        .map(|(s, b)| {
            let mut ls = t.wrap(&s.title.text, theme.font_size, BOLD, f32::INFINITY);
            if let Some(k) = &b.kind {
                ls.push(Line {
                    text: format!("[{k}]"),
                    size: SMALL,
                    style: PLAIN,
                });
            }
            if let Some(d) = &b.descr {
                ls.extend(t.wrap(d, SMALL, ITALIC, 2.0 * WIDTH));
            }
            ls
        })
        .collect();
    let title = |g: usize| -> (f64, f64) {
        let ls = &headings[g];
        let w = ls.iter().map(|l| t.width(l)).fold(0.0, f32::max);
        (f64::from(w), f64::from(lines_h(ls) + 8.0))
    };
    // A relation's label holds its technology too.
    let mut chart = c.chart.clone();
    for (e, r) in chart.edges.iter_mut().zip(&c.rels) {
        if let Some(techn) = &r.techn {
            let text = match &e.label {
                Some(l) => format!("{}\n[{techn}]", l.text),
                None => format!("[{techn}]"),
            };
            e.label = Some(Label::plain(text));
        }
        if let Some(v) = &r.colors.line {
            e.styles.push(style("stroke", v));
        }
        if let Some(v) = &r.colors.font {
            e.styles.push(style("color", v));
        }
    }
    let size = |(w, h): (f64, f64)| Size::new(paint::cells(w as f32), paint::cells(h as f32));
    let mut layout = if c.rows || c.chart.edges.is_empty() {
        rows(c, &chart, &px, &node_size, &title)
    } else {
        let boxes = Boxes {
            px: &px,
            nodes: (c.chart.nodes.iter().enumerate())
                .map(|(i, n)| (n.id.as_str(), size(node_size(i))))
                .collect(),
            headings: (c.chart.subgraphs.iter().enumerate())
                .map(|(g, b)| (b.id.as_str(), size(title(g))))
                .collect(),
        };
        crate::layout::layout(&chart.layout_graph(&boxes)?, &CONFIG)?
    };
    // The headings are drawn below, at the left of the room the layout keeps for them.
    let titles = std::mem::replace(&mut layout.titles, vec![None; c.chart.subgraphs.len()]);
    // Elements and boundaries are filled and outlined by the painter; their text is added below.
    for (n, e) in chart.nodes.iter_mut().zip(&c.elements) {
        let (fill, border, _) = palette(e.base, e.external);
        n.label = Label::default();
        n.styles = vec![
            style("fill", e.colors.background.as_deref().unwrap_or(&hex(fill))),
            style("stroke", e.colors.line.as_deref().unwrap_or(&hex(border))),
        ];
        // A queue's pipe is drawn below; the painter keeps its box for clipping.
        if e.body == Body::Queue {
            n.shape = Shape::Rect;
            n.styles = vec![style("fill", "none"), style("stroke", "none")];
        }
    }
    for (s, b) in chart.subgraphs.iter_mut().zip(&c.boundaries) {
        s.title = Label::default();
        s.styles = vec![style("fill", "none"), style("stroke", &hex(GREY))];
        if !b.deployment {
            s.styles.push(style("stroke-dasharray", "7 7"));
        }
    }
    let (mut scene, off) = paint::draw(&chart, &layout, metrics, theme, Titles::Under)?;

    let mut push = |owner: Owner, primitive: Primitive| {
        scene.elements.push(Element { owner, primitive });
    };
    for (i, e) in c.elements.iter().enumerate() {
        let r = layout.nodes[i];
        let b = BoxF {
            x: r.x as f32 + off.x,
            y: r.y as f32 + off.y,
            w: (r.w - 1) as f32,
            h: (r.h - 1) as f32,
        };
        let (_, _, text) = palette(e.base, e.external);
        let color = e
            .colors
            .font
            .as_deref()
            .and_then(parse_color)
            .unwrap_or(text);
        let owner = Owner::Node(i);
        if e.body == Body::Queue {
            let (fill, border, _) = palette(e.base, e.external);
            let color = |set: &Option<String>, default| {
                set.as_deref().and_then(parse_color).unwrap_or(default)
            };
            let (fill, border) = (
                color(&e.colors.background, fill),
                color(&e.colors.line, border),
            );
            let stroke = Some(Stroke {
                width: 1.0,
                color: border,
                dash: None,
            });
            let (body, end) = pipe(b);
            push(
                owner,
                Primitive::Path {
                    clip: None,
                    segments: body,
                    fill: Some(fill),
                    stroke,
                },
            );
            push(
                owner,
                Primitive::Path {
                    clip: None,
                    segments: end,
                    fill: None,
                    stroke,
                },
            );
        }
        let cx = b.x + b.w / 2.0;
        let mut y = b.y + PAD + top_room(i);
        let (top, below) = &content[i];
        let lines = |ls: &[Line], y: &mut f32, push: &mut dyn FnMut(Owner, Primitive)| {
            for l in ls {
                let h = t.height(l);
                push(
                    owner,
                    Primitive::Text {
                        text: l.text.clone(),
                        center: Pt::new(cx, *y + h / 2.0),
                        size: l.size,
                        color,
                        style: l.style,
                    },
                );
                *y += h;
            }
        };
        lines(top, &mut y, &mut push);
        y += 4.0;
        if e.base == Base::Person {
            for p in person(Pt::new(cx, y), color) {
                push(owner, p);
            }
            y += ICON + 4.0;
        }
        lines(below, &mut y, &mut push);
    }
    for (g, ls) in headings.iter().enumerate() {
        let Some(r) = titles[g] else { continue };
        let x = r.x as f32 + off.x;
        let mut y = r.y as f32 + off.y;
        for l in ls {
            let h = t.height(l);
            push(
                Owner::Cluster(g),
                Primitive::Text {
                    text: l.text.clone(),
                    center: Pt::new(x + t.width(l) / 2.0, y + h / 2.0),
                    size: l.size,
                    color: theme.text,
                    style: l.style,
                },
            );
            y += h;
        }
    }
    // Relations and their labels go over the elements' text.
    scene
        .elements
        .sort_by_key(|e| matches!(e.owner, Owner::Edge(_)));
    Ok(scene)
}

/// Space inside a boundary's border when the elements fill rows.
const PAD_IN: f64 = 20.0;

/// Mermaid's layout: the elements in rows, and the relations of `chart` straight between them.
fn rows<M: TextMetrics>(
    c: &C4,
    chart: &Flowchart,
    px: &Px<'_, M>,
    node_size: &dyn Fn(usize) -> (f64, f64),
    title: &dyn Fn(usize) -> (f64, f64),
) -> Layout {
    // Elements side by side in a row are spread apart to fit the label of a relation between them.
    let mut seen = HashMap::new();
    let rows: Vec<_> = c
        .node_parent
        .iter()
        .map(|&parent| {
            let k = seen.entry(parent).or_insert(0usize);
            *k += 1;
            (parent, (*k - 1) / c.shapes_in_row.max(1))
        })
        .collect();
    let row = |i: usize| rows[i];
    let mut first = HashMap::new();
    for (i, n) in c.chart.nodes.iter().enumerate() {
        first.entry(n.id.as_str()).or_insert(i);
    }
    let index = |id: &str| first.get(id).copied();
    let gap_x = chart
        .edges
        .iter()
        .filter(|e| match (index(&e.from), index(&e.to)) {
            (Some(a), Some(b)) => a != b && row(a) == row(b),
            _ => false,
        })
        .filter_map(|e| px.edge_label(e.label.as_ref()?))
        .map(|s| f64::from(s.w) + 20.0)
        .fold(50.0, f64::max);
    let placed = layout::layout(
        c,
        &Sizes {
            node: node_size,
            title,
            gap_x,
            gap_y: 50.0,
            pad: PAD_IN,
        },
    );

    let cells = |r: layout::Rect| super::block::rect(r.x, r.y, r.w, r.h);
    let nodes: Vec<Rect> = placed.nodes.iter().map(|&r| cells(r)).collect();
    let clusters: Vec<Rect> = placed.boundaries.iter().map(|&r| cells(r)).collect();
    let rects = super::block::ids(&c.chart, &nodes, &clusters);
    let center = |id: &str| rects.get(id).map(|&r| super::block::center(r));
    let edges = chart
        .edges
        .iter()
        .map(|e| {
            let (a, z) = (center(&e.from)?, center(&e.to)?);
            if a == z {
                return None;
            }
            let label = e
                .label
                .as_ref()
                .and_then(|l| px.edge_label(l))
                .map(|s| super::block::label_at(a, z, s));
            Some(Route {
                points: vec![a, z],
                label,
            })
        })
        .collect();
    let size = super::block::rect(0.0, 0.0, placed.width, placed.height);
    // A heading is inside the boundary's padding.
    let titles = (clusters.iter().enumerate())
        .map(|(g, r)| {
            let (w, h) = title(g);
            Some(super::block::rect(
                f64::from(r.x) + PAD_IN,
                f64::from(r.y) + PAD_IN,
                w,
                h,
            ))
        })
        .collect();
    Layout {
        size: Size::new(size.w, size.h),
        nodes,
        clusters,
        titles,
        edges,
        notes: Vec::new(),
    }
}

fn style(property: &str, value: &str) -> Style {
    Style {
        property: property.to_owned(),
        value: value.to_owned(),
    }
}

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// How far a queue's rounded ends reach in.
const CAP: f32 = 10.0;

/// A queue: a cylinder on its side filling `b`, and the rim of its right end.
fn pipe(b: BoxF) -> (Vec<Segment>, Vec<Segment>) {
    let ry = b.h / 2.0;
    let (l, r) = (b.x + CAP, b.right() - CAP);
    let arc = |sweep: bool, to: Pt| Segment::Arc {
        radii: Pt::new(CAP, ry),
        large: false,
        sweep,
        to,
    };
    let body = vec![
        Segment::Move(Pt::new(l, b.y)),
        Segment::Line(Pt::new(r, b.y)),
        arc(true, Pt::new(r, b.bottom())),
        Segment::Line(Pt::new(l, b.bottom())),
        arc(true, Pt::new(l, b.y)),
        Segment::Close,
    ];
    let end = vec![
        Segment::Move(Pt::new(r, b.y)),
        arc(false, Pt::new(r, b.bottom())),
    ];
    (body, end)
}

/// A person's head and shoulders, `ICON` tall, hanging from `top`.
fn person(top: Pt, color: Color) -> Vec<Primitive> {
    let r = ICON * 0.22;
    let head = Pt::new(top.x, top.y + r);
    let (w, y0) = (ICON * 0.45, top.y + 2.0 * r + 2.0);
    let shoulders = vec![
        Segment::Move(Pt::new(top.x - w, top.y + ICON)),
        Segment::Line(Pt::new(top.x - w, y0 + w * 0.5)),
        Segment::Arc {
            radii: Pt::new(w, w * 0.5),
            large: false,
            sweep: true,
            to: Pt::new(top.x + w, y0 + w * 0.5),
        },
        Segment::Line(Pt::new(top.x + w, top.y + ICON)),
        Segment::Close,
    ];
    vec![
        Primitive::Path {
            clip: None,
            segments: shapes::ellipse(head, r, r),
            fill: Some(color),
            stroke: None,
        },
        Primitive::Path {
            clip: None,
            segments: shoulders,
            fill: Some(color),
            stroke: None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Approx;

    #[test]
    fn long_words_stay_inside_the_element() {
        let word = "Supercalifragilisticexpialidocious_service_with_a_very_long_identifier";
        let src = format!(
            "C4Context\n  System(a, \"A\", \"Short\")\n  System(b, \"{word}\", \"https://example.com/a/really/long/path/without/any/spaces\")\n"
        );
        let (c, _) = crate::c4::parse(&src).lower();
        let scene = c4(&c, &Approx, &Theme::LIGHT).unwrap();
        let mut pieces = 0;
        for e in &scene.elements {
            if let (
                Owner::Node(1),
                Primitive::Text {
                    text,
                    center,
                    size,
                    style,
                    ..
                },
            ) = (e.owner, &e.primitive)
            {
                pieces += usize::from(word.contains(text.as_str()));
                let w = Approx.styled_width(text, *size, *style);
                assert!(w <= WIDTH - 2.0 * PAD + 0.01, "{text}");
                assert!(center.x - w / 2.0 >= 0.0 && center.x + w / 2.0 <= scene.width);
            }
        }
        assert!(pieces > 1);
    }

    /// The boxes of the elements, by owner.
    fn boxes(scene: &Scene, n: usize) -> Vec<BoxF> {
        (0..n)
            .map(|i| {
                let (a, z) = scene.bounds(Owner::Node(i)).unwrap();
                BoxF {
                    x: a.x,
                    y: a.y,
                    w: z.x - a.x,
                    h: z.y - a.y,
                }
            })
            .collect()
    }

    /// Relations rank the elements and go around the others, unless `UpdateLayoutConfig` asks
    /// for rows.
    #[test]
    fn relations_place_the_elements() {
        let src = "C4Context\nPerson(a, A)\nSystem(b, B)\nSystem(d, D)\nSystem_Boundary(g, G) {\n  System(e, E)\n}\n\
                   Rel(a, b, Uses)\nRel(b, d, Reads)\nRel(a, d, Asks)\nRel(d, e, Calls)\n";
        let (c, _) = crate::c4::parse(src).lower();
        let scene = c4(&c, &Approx, &Theme::LIGHT).unwrap();
        let b = boxes(&scene, 4);
        assert!(b.windows(2).all(|w| w[0].bottom() < w[1].y), "{b:?}");
        // The relation past B does not cross it.
        for e in &scene.elements {
            if let (Owner::Edge(2), Primitive::Path { segments, .. }) = (e.owner, &e.primitive) {
                for p in shapes::flatten(segments) {
                    let inside =
                        p.x > b[1].x && p.x < b[1].right() && p.y > b[1].y && p.y < b[1].bottom();
                    assert!(!inside, "{p:?} is in {:?}", b[1]);
                }
            }
        }
        // The heading is inside its boundary, above the element.
        let (top, _) = scene.bounds(Owner::Cluster(0)).unwrap();
        let heading = (scene.elements.iter())
            .find_map(|e| match (&e.owner, &e.primitive) {
                (Owner::Cluster(0), Primitive::Text { center, .. }) => Some(*center),
                _ => None,
            })
            .unwrap();
        assert!(top.y < heading.y && heading.y < b[3].y);

        let (c, _) = crate::c4::parse(&format!("{src}UpdateLayoutConfig()\n")).lower();
        let b = boxes(&c4(&c, &Approx, &Theme::LIGHT).unwrap(), 3);
        assert!(b.iter().all(|x| x.y == b[0].y), "{b:?}");
    }

    #[test]
    fn zero_shapes_in_row_does_not_divide_by_zero() {
        let (mut c, _) = crate::c4::parse("C4Context\n  System(a, \"A\")\n").lower();
        c.shapes_in_row = 0;
        assert!(c4(&c, &Approx, &Theme::LIGHT).is_ok());
    }
}
