//! Block diagram to scene (MBLOCK-3): the grid places the blocks and groups, and they draw as a
//! flowchart's nodes, subgraphs, and edges do; a block arrow is drawn here.

use std::collections::HashMap;

use super::paint::{self, Px, Titles};
use super::shapes::{self, BoxF};
use super::style;
use super::{Element, Owner, Primitive, Scene, Stroke, TextMetrics, Theme};
use crate::block::layout::{self, Sizes};
use crate::block::{Block, Heading};
use crate::flowchart::Measure;
use crate::layout::{Layout, Point, Rect, Route, Size};

/// How far an arrow's head reaches past its shaft, as a share of the shaft's thickness.
const HEAD: f32 = 0.6;

pub fn block(b: &Block, metrics: &impl TextMetrics, theme: &Theme) -> crate::Result<Scene> {
    let px = Px::new(metrics, theme);
    let fonts = style::fonts(&b.chart);
    let chart = fonts.as_ref().unwrap_or(&b.chart);
    let node = |i: usize| -> (f64, f64) {
        let s = px.node(&chart.nodes[i]);
        let (w, h) = ((s.w - 1) as f32, (s.h - 1) as f32);
        match &b.arrows[i] {
            Some(dirs) => {
                let (tw, th) = (w - 4.0, h - 4.0);
                let (bw, bh) = (tw + 2.0 * shapes::PAD_X, th + 2.0 * shapes::PAD_Y);
                let (hz, vt) = heads(dirs);
                let (w, h) = if vt > 0 && hz == 0 {
                    (bw + bh * HEAD, bh * (1.0 + HEAD * vt as f32))
                } else {
                    (bw + bh * HEAD * hz.max(1) as f32, bh * (1.0 + HEAD))
                };
                (f64::from(w), f64::from(h))
            }
            None => (f64::from(w), f64::from(h)),
        }
    };
    let title = |g: usize| -> (f64, f64) {
        b.groups[g]
            .subgraph
            .map(|s| px.subgraph_title(&chart.subgraphs[s]))
            .filter(|s| s.h > 0)
            .map_or((0.0, 0.0), |s| (f64::from(s.w - 1), f64::from(s.h - 1)))
    };
    let padding = b.drawn_padding();
    let pad = f64::from(padding);
    let placed = layout::layout(
        b,
        &Sizes {
            node: &node,
            title: &title,
            pad_x: pad,
            pad_y: pad,
        },
    );
    if placed.too_large() {
        return Err(crate::Error::new(format!(
            "a block diagram {:.0}x{:.0} px is too large to draw (at most {} px a side)",
            placed.width,
            placed.height,
            layout::MAX_SIZE
        )));
    }

    let cells = |r: layout::Rect| rect(r.x, r.y, r.w, r.h);
    let nodes: Vec<Rect> = placed
        .nodes
        .iter()
        .map(|r| r.map(cells).unwrap_or_default())
        .collect();
    let clusters: Vec<Rect> = (0..chart.subgraphs.len())
        .map(|s| {
            b.group_of(s)
                .map_or_else(Rect::default, |g| cells(placed.groups[g]))
        })
        .collect();
    let titles = (0..chart.subgraphs.len())
        .map(|s| {
            let g = b.group_of(s)?;
            let (_, h) = title(g);
            (h > 0.0).then(|| {
                let r = clusters[s];
                Rect {
                    x: r.x,
                    y: r.y.saturating_add((padding / 2.0).round() as i32),
                    w: r.w,
                    h: (h.round() as i32).saturating_add(1),
                }
            })
        })
        .collect();
    let rects = ids(chart, &nodes, &clusters);
    let middle = |id: &str| rects.get(id).map(|&r| center(r));
    let edges = chart
        .edges
        .iter()
        .map(|e| {
            let (a, z) = (middle(&e.from)?, middle(&e.to)?);
            if a == z {
                return None;
            }
            let label = e
                .label
                .as_ref()
                .and_then(|l| px.edge_label(l))
                .map(|s| label_at(a, z, s));
            Some(Route {
                points: vec![a, z],
                label,
            })
        })
        .collect();
    let size = rect(0.0, 0.0, placed.width, placed.height);
    let layout = Layout {
        size: Size::new(size.w, size.h),
        nodes,
        clusters,
        titles,
        edges,
        notes: Vec::new(),
    };
    // The formulas typeset to size the grid are the ones drawn.
    let formulas = px.formulas.clone();
    let (mut scene, off) =
        paint::draw_with(chart, &layout, metrics, theme, formulas, Titles::Over)?;

    // Block arrows go under their labels: before their node's first element, or last.
    let mut arrows: Vec<Option<Vec<Element>>> = vec![None; b.arrows.len()];
    let defs = style::Defs::new(&chart.classes);
    for (i, dirs) in b.arrows.iter().enumerate() {
        let Some(dirs) = dirs else { continue };
        let r = layout.nodes[i];
        let bx = BoxF {
            x: r.x as f32 + off.x,
            y: r.y as f32 + off.y,
            w: (r.w - 1) as f32,
            h: (r.h - 1) as f32,
        };
        let n = &chart.nodes[i];
        let mut classes = vec!["default"];
        classes.extend(n.classes.iter().map(String::as_str));
        let s = style::resolve(&[], &classes, &n.styles, &defs);
        let stroke = Stroke {
            width: s.stroke_width.unwrap_or(1.0),
            color: s.stroke.unwrap_or(theme.node_stroke),
            dash: s.dash.flatten(),
        };
        let fill = s.fill.unwrap_or(theme.node_fill);
        let shapes: Vec<Element> = arrow(bx, dirs)
            .into_iter()
            .map(|points| Element {
                owner: Owner::Node(i),
                primitive: Primitive::Path {
                    clip: None,
                    segments: shapes::polygon(&points),
                    fill: Some(fill),
                    stroke: Some(stroke),
                },
            })
            .collect();
        arrows[i] = Some(shapes);
    }
    if arrows.iter().any(Option::is_some) {
        let elements = std::mem::take(&mut scene.elements);
        let mut out = Vec::with_capacity(elements.len());
        for e in elements {
            if let Owner::Node(i) = e.owner
                && let Some(shapes) = arrows.get_mut(i).and_then(Option::take)
            {
                out.extend(shapes);
            }
            out.push(e);
        }
        out.extend(arrows.into_iter().flatten().flatten());
        scene.elements = out;
    }
    Ok(scene)
}

/// The cells of a box laid out in f64 pixels, one more each way to take in the far edge. Sizes
/// past `i32` saturate rather than wrap.
pub(super) fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    // `as` saturates and maps NaN to 0.
    Rect {
        x: x.round() as i32,
        y: y.round() as i32,
        w: (w.round() as i32).saturating_add(1),
        h: (h.round() as i32).saturating_add(1),
    }
}

/// The middle cell of `r`.
pub(super) fn center(r: Rect) -> Point {
    let half = |a: i32, n: i32| {
        // In i64, so a saturated box cannot overflow.
        let c = (i64::from(a) + (i64::from(n) - 1) / 2).clamp(i32::MIN.into(), i32::MAX.into());
        c as i32
    };
    Point::new(half(r.x, r.w), half(r.y, r.h))
}

/// A label `s` centered between `a` and `z`.
pub(super) fn label_at(a: Point, z: Point, s: Size) -> Rect {
    let mid = |a: i32, z: i32, n: i32| {
        let c = (i64::from(a) + i64::from(z)) / 2 - i64::from(n) / 2;
        c.clamp(i32::MIN.into(), i32::MAX.into()) as i32
    };
    Rect {
        x: mid(a.x, z.x, s.w),
        y: mid(a.y, z.y, s.h),
        w: s.w,
        h: s.h,
    }
}

/// Each node's rectangle by id, then each subgraph's under an id no node has.
pub(super) fn ids<'a>(
    chart: &'a crate::flowchart::Flowchart,
    nodes: &[Rect],
    clusters: &[Rect],
) -> HashMap<&'a str, Rect> {
    let mut rects = HashMap::new();
    for (s, r) in chart.subgraphs.iter().zip(clusters).rev() {
        rects.insert(s.id.as_str(), *r);
    }
    for (n, r) in chart.nodes.iter().zip(nodes).rev() {
        rects.insert(n.id.as_str(), *r);
    }
    rects
}

/// How many heads point across and how many up or down.
fn heads(dirs: &[Heading]) -> (usize, usize) {
    let has = |h: Heading| dirs.contains(&h);
    let x = has(Heading::X);
    let y = has(Heading::Y);
    let across = usize::from(x || has(Heading::Left)) + usize::from(x || has(Heading::Right));
    let down = usize::from(y || has(Heading::Up)) + usize::from(y || has(Heading::Down));
    (across, down)
}

/// The outlines of a block arrow filling `b`: one across, one up or down, or both.
fn arrow(b: BoxF, dirs: &[Heading]) -> Vec<Vec<(f32, f32)>> {
    let has = |h: Heading| dirs.contains(&h);
    let (left, right) = (
        has(Heading::X) || has(Heading::Left),
        has(Heading::X) || has(Heading::Right),
    );
    let (up, down) = (
        has(Heading::Y) || has(Heading::Up),
        has(Heading::Y) || has(Heading::Down),
    );
    let mut out = Vec::new();
    if left || right || !(up || down) {
        out.push(horizontal(b, left, right || !left));
    }
    if up || down {
        // Turn the box, draw it across, and turn the points back.
        let t = BoxF {
            x: b.y,
            y: b.x,
            w: b.h,
            h: b.w,
        };
        out.push(
            horizontal(t, up, down)
                .into_iter()
                .map(|(x, y)| (y, x))
                .collect(),
        );
    }
    out
}

/// An arrow across `b` with a head at the left, the right, or both.
fn horizontal(b: BoxF, left: bool, right: bool) -> Vec<(f32, f32)> {
    let (x, y, r, bottom) = (b.x, b.y, b.right(), b.bottom());
    let cy = y + b.h / 2.0;
    // The shaft is the middle of the box; the heads reach its edges.
    let inset = b.h * HEAD / (2.0 * (1.0 + HEAD));
    let head = (b.h * 0.5).min(b.w / 3.0);
    let (s0, s1) = (y + inset, bottom - inset);
    let mut pts = Vec::new();
    if left {
        pts.extend([
            (x + head, s1),
            (x + head, bottom),
            (x, cy),
            (x + head, y),
            (x + head, s0),
        ]);
    } else {
        pts.extend([(x, s1), (x, s0)]);
    }
    if right {
        pts.extend([
            (r - head, s0),
            (r - head, y),
            (r, cy),
            (r - head, bottom),
            (r - head, s1),
        ]);
    } else {
        pts.extend([(r, s0), (r, s1)]);
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{self, Diagram};
    use crate::scene::{Approx, Segment};

    fn model(src: &str) -> Block {
        let Diagram::Block(b) = diagram::lower(src).diagram else {
            panic!("not a block diagram")
        };
        b
    }

    /// A model built with a huge padding draws with it clamped, and a padding of 1e30 in the
    /// source is warned about and not used.
    #[test]
    fn huge_padding_does_not_overflow() {
        let mut b = model("block-beta\nblock:g[\"G\"]\na b\nend\na --> b\n");
        for p in [1e30, f32::MAX, f32::INFINITY, f32::NAN, -1e30] {
            b.padding = p;
            let scene = block(&b, &Approx, &Theme::LIGHT).unwrap();
            assert!(
                scene.width.is_finite() && scene.width < 1e6,
                "{p}: {}",
                scene.width
            );
        }
        let src = "---\nconfig:\n  block:\n    padding: 1e30\n---\nblock-beta\na b\na --> b\n";
        assert!(block(&model(src), &Approx, &Theme::LIGHT).is_ok());
    }

    /// An edge into a group from above does not strike through the group's title, in block and
    /// architecture diagrams: the title is over it, on the group's fill.
    #[test]
    fn titles_are_over_the_edges() {
        for (src, fill) in [
            (
                "block-beta\ncolumns 1\na\nblock:g[\"Group title\"]\nb\nend\na --> b\n",
                Theme::LIGHT.cluster_fill,
            ),
            (
                "architecture-beta\ngroup g[Group title]\nservice a\nservice b in g\na:B --> T:b\n",
                Theme::LIGHT.background,
            ),
        ] {
            let scene = diagram::lower(src).scene(&Approx, &Theme::LIGHT).unwrap();
            let find = |f: &dyn Fn(&Element) -> bool| scene.elements.iter().rposition(f).unwrap();
            let edge = find(&|e| matches!(e.owner, Owner::Edge(_)));
            let title = find(
                &|e| matches!(&e.primitive, Primitive::Text { text, .. } if text == "Group title"),
            );
            assert!(edge < title, "{src}");
            let below = &scene.elements[title - 1];
            assert_eq!(below.owner, Owner::Cluster(0), "{src}");
            assert!(
                matches!(&below.primitive, Primitive::Path { fill: Some(f), .. } if *f == fill),
                "{src}: {below:?}"
            );
            // The background is clear of the arrowhead at the block just below.
            let filled = |e: &Element| matches!(e.primitive, Primitive::Path { fill: Some(_), .. });
            let head = find(&|e| matches!(e.owner, Owner::Edge(_)) && filled(e));
            let ys = |i: usize| -> Vec<f32> {
                let Primitive::Path { segments, .. } = &scene.elements[i].primitive else {
                    panic!("{src}: not a path")
                };
                (segments.iter())
                    .filter_map(|s| match s {
                        Segment::Move(p) | Segment::Line(p) => Some(p.y),
                        _ => None,
                    })
                    .collect()
            };
            let bottom = ys(title - 1).into_iter().fold(f32::MIN, f32::max);
            let top = ys(head).into_iter().fold(f32::MAX, f32::min);
            assert!(bottom <= top, "{src}: {bottom} {top}");
        }
    }

    /// Nested groups with 40 blocks beside each are wider than `i32`: an error, not a panic.
    #[test]
    fn too_wide_a_nesting_is_an_error() {
        let mut src = String::from("block-beta\n");
        for g in 0..6 {
            src.push_str(&format!("block:g{g}\n"));
            for k in 0..40 {
                src.push_str(&format!("c{g}_{k} "));
            }
            src.push('\n');
        }
        src.push_str(&"end\n".repeat(6));
        let e = block(&model(&src), &Approx, &Theme::LIGHT).unwrap_err();
        assert!(e.to_string().contains("too large"), "{e}");
    }

    #[test]
    fn rects_saturate() {
        let r = rect(1e20, -1e20, 1e20, f64::NAN);
        assert_eq!((r.x, r.y, r.w, r.h), (i32::MAX, i32::MIN, i32::MAX, 1));
        assert_eq!(center(r), Point::new(i32::MAX, i32::MIN));
        let l = label_at(Point::new(i32::MAX, i32::MIN), center(r), Size::new(10, 4));
        assert_eq!((l.x, l.y), (i32::MAX - 5, i32::MIN));
    }

    #[test]
    fn arrows_point_where_asked() {
        let b = BoxF {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 40.0,
        };
        let right = arrow(b, &[Heading::Right]);
        assert_eq!(right.len(), 1);
        assert!(right[0].contains(&(100.0, 20.0)));
        assert!(
            !right[0]
                .iter()
                .any(|&(x, _)| x == 0.0 && right[0].contains(&(0.0, 20.0)))
        );
        let both = arrow(b, &[Heading::X]);
        assert!(both[0].contains(&(0.0, 20.0)) && both[0].contains(&(100.0, 20.0)));
        let down = arrow(b, &[Heading::Down]);
        assert!(down[0].contains(&(50.0, 40.0)));
        assert_eq!(arrow(b, &[Heading::Right, Heading::Down]).len(), 2);
        assert_eq!(heads(&[Heading::X, Heading::Up]), (2, 1));
    }
}
