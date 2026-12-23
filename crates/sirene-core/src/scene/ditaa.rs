//! Ditaa drawings to a scene (PDITAA-3): shapes at their character-grid positions.

use super::shapes::{self, BoxF};
use super::{
    Color, Element, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics, TextStyle, Theme,
};
use crate::ditaa::Drawing;

const MARGIN: f32 = 10.0;
/// A cell is this many times the font size tall.
const CELL_H: f32 = 1.3;
const ARROW: f32 = 6.0;
const DEFAULT_FILL: Color = Color::rgb(0xffffff);

fn el(primitive: Primitive) -> Element {
    Element {
        owner: Owner::Diagram,
        primitive,
    }
}

/// The outline of the box `r` for a `{x}` shape tag (PDITAA-1), or `None` for a tag with no
/// shape of its own. `cw` and `ch` are the cell size: slants and curves are a cell deep.
fn outline(tag: &str, r: BoxF, cw: f32, ch: f32) -> Option<Vec<Segment>> {
    let (left, top, right, bottom) = (r.x, r.y, r.right(), r.bottom());
    let (mx, my) = ((left + right) / 2.0, (top + bottom) / 2.0);
    let slant = (cw * 1.5).min(r.w / 4.0);
    Some(match tag {
        // Choice: a diamond.
        "c" => shapes::polygon(&[(mx, top), (right, my), (mx, bottom), (left, my)]),
        // Input and output: a parallelogram leaning right.
        "io" => shapes::polygon(&[
            (left + slant, top),
            (right, top),
            (right - slant, bottom),
            (left, bottom),
        ]),
        // Trapezoid: narrower at the top.
        "tr" => shapes::polygon(&[
            (left + slant, top),
            (right - slant, top),
            (right, bottom),
            (left, bottom),
        ]),
        // Manual operation: narrower at the bottom.
        "mo" => shapes::polygon(&[
            (left, top),
            (right, top),
            (right - slant, bottom),
            (left + slant, bottom),
        ]),
        "o" => shapes::ellipse(Pt::new(mx, my), r.w / 2.0, r.h / 2.0),
        // Document: a wavy bottom edge.
        "d" => {
            let wave = (ch * 0.4).min(r.h / 4.0);
            let base = bottom - wave;
            vec![
                Segment::Move(Pt::new(left, top)),
                Segment::Line(Pt::new(right, top)),
                Segment::Line(Pt::new(right, base)),
                Segment::Cubic {
                    c1: Pt::new(left + r.w * 0.75, base + wave * 2.0),
                    c2: Pt::new(left + r.w * 0.25, base - wave * 2.0),
                    to: Pt::new(left, base),
                },
                Segment::Close,
            ]
        }
        // Storage: a cylinder, its top rim drawn in full.
        "s" => {
            let ry = (ch * 0.5).min(r.h / 4.0);
            let rx = Pt::new(r.w / 2.0, ry);
            vec![
                Segment::Move(Pt::new(left, top + ry)),
                Segment::Arc {
                    radii: rx,
                    large: false,
                    sweep: true,
                    to: Pt::new(right, top + ry),
                },
                Segment::Line(Pt::new(right, bottom - ry)),
                Segment::Arc {
                    radii: rx,
                    large: false,
                    sweep: true,
                    to: Pt::new(left, bottom - ry),
                },
                Segment::Close,
                Segment::Move(Pt::new(left, top + ry)),
                Segment::Arc {
                    radii: rx,
                    large: false,
                    sweep: false,
                    to: Pt::new(right, top + ry),
                },
            ]
        }
        _ => return None,
    })
}

/// Draws `drawing` (PDITAA-3).
pub fn ditaa(drawing: &Drawing, metrics: &impl TextMetrics, theme: &Theme) -> Scene {
    let size = theme.font_size;
    let scale = if drawing.scale > 0.0 {
        drawing.scale
    } else {
        1.0
    };
    let cw = metrics.width("MMMMMMMMMM", size) / 10.0 * scale;
    let ch = size * CELL_H * scale;
    // The center of the cell at `(x, y)`.
    let pt = |x: usize, y: usize| {
        Pt::new(
            MARGIN + (x as f32 + 0.5) * cw,
            MARGIN + (y as f32 + 0.5) * ch,
        )
    };
    let line_stroke = |dashed: bool| Stroke {
        width: 1.5,
        color: theme.edge,
        dash: dashed.then_some((5.0, 3.0)),
    };
    let mut out = Vec::new();
    for b in &drawing.boxes {
        let (a, c) = (pt(b.x, b.y), pt(b.x + b.w, b.y + b.h));
        let rect = BoxF {
            x: a.x,
            y: a.y,
            w: c.x - a.x,
            h: c.y - a.y,
        };
        let tagged = b.tag.as_deref().and_then(|t| outline(t, rect, cw, ch));
        let segments = match tagged {
            Some(segments) => segments,
            None if b.round => shapes::rounded(rect, ch.min(cw * 2.0)),
            None => shapes::polygon(&[
                (rect.x, rect.y),
                (rect.right(), rect.y),
                (rect.right(), rect.bottom()),
                (rect.x, rect.bottom()),
            ]),
        };
        let fill = b.fill.map_or(DEFAULT_FILL, |[r, g, bl]| {
            Color::rgb(u32::from_be_bytes([0, r, g, bl]))
        });
        out.push(el(Primitive::Path {
            clip: None,
            segments,
            fill: Some(fill),
            stroke: Some(line_stroke(b.dashed)),
        }));
    }
    for l in &drawing.lines {
        let (a, b) = (pt(l.x1, l.y1), pt(l.x2, l.y2));
        let horizontal = l.y1 == l.y2;
        let (mut a, mut b) = (a, b);
        // An arrowhead is drawn in the cell past the line's end.
        let (dx, dy) = if horizontal { (cw, 0.0) } else { (0.0, ch) };
        if l.arrows.0 {
            a = Pt::new(a.x - dx, a.y - dy);
        }
        if l.arrows.1 {
            b = Pt::new(b.x + dx, b.y + dy);
        }
        out.push(el(Primitive::Path {
            clip: None,
            segments: vec![Segment::Move(a), Segment::Line(b)],
            fill: None,
            stroke: Some(line_stroke(l.dashed)),
        }));
        for (on, tip, dir) in [(l.arrows.0, a, -1.0f32), (l.arrows.1, b, 1.0)] {
            if !on {
                continue;
            }
            let (back_x, back_y) = if horizontal {
                (tip.x - dir * ARROW, tip.y)
            } else {
                (tip.x, tip.y - dir * ARROW)
            };
            let (wx, wy) = if horizontal {
                (0.0, ARROW / 2.0)
            } else {
                (ARROW / 2.0, 0.0)
            };
            out.push(el(Primitive::Path {
                clip: None,
                segments: shapes::polygon(&[
                    (tip.x, tip.y),
                    (back_x + wx, back_y + wy),
                    (back_x - wx, back_y - wy),
                ]),
                fill: Some(theme.edge),
                stroke: None,
            }));
        }
    }
    // Wide characters can run past their cells; the scene grows to hold them.
    let mut right = drawing.cols as f32 * cw;
    for t in &drawing.texts {
        let w = metrics.width(&t.text, size) * scale;
        right = right.max(t.x as f32 * cw + w);
        let c = pt(t.x, t.y);
        out.push(el(Primitive::Text {
            text: t.text.clone(),
            center: Pt::new(MARGIN + t.x as f32 * cw + w / 2.0, c.y),
            size: size * scale,
            color: theme.text,
            style: TextStyle::default(),
        }));
    }
    Scene {
        width: MARGIN * 2.0 + right,
        height: MARGIN * 2.0 + drawing.rows as f32 * ch,
        background: theme.background,
        elements: out,
        links: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Approx;

    #[test]
    fn wide_text_fits_in_the_scene() {
        let (d, _) =
            crate::ditaa::parse("\u{4e16}\u{4e16}\u{4e16}\u{4e16}\u{4e16}\u{4e16}\n", "", 0);
        let scene = ditaa(&d, &Approx, &Theme::LIGHT);
        for e in &scene.elements {
            if let Primitive::Text {
                text, center, size, ..
            } = &e.primitive
            {
                assert!(center.x + Approx.width(text, *size) / 2.0 <= scene.width);
            }
        }
    }

    #[test]
    fn shape_tags_change_the_outline() {
        let path = |tag: &str| {
            let src = format!(
                "+--------+\n| {{{tag}}} a{}|\n+--------+\n",
                " ".repeat(3 - tag.len())
            );
            let (d, diags) = crate::ditaa::parse(&src, "", 0);
            assert!(diags.is_empty(), "{tag}: {diags:?}");
            let scene = ditaa(&d, &Approx, &Theme::LIGHT);
            match &scene.elements[0].primitive {
                Primitive::Path { segments, .. } => segments.clone(),
                other => panic!("{other:?}"),
            }
        };
        let rect = path("x");
        for tag in ["c", "d", "io", "mo", "o", "s", "tr"] {
            assert_ne!(path(tag), rect, "{tag}");
        }
        // A diamond has four corners and a cylinder two arcs and a rim.
        assert_eq!(path("c").len(), 5);
        let arcs = |tag| {
            path(tag)
                .iter()
                .filter(|s| matches!(s, Segment::Arc { .. }))
                .count()
        };
        assert_eq!(arcs("s"), 3);
        assert_eq!(arcs("o"), 2);
    }

    #[test]
    fn draws_boxes_lines_and_text() {
        let (d, diags) = crate::ditaa::parse(
            "+------+    +----+\n| Hi   |--->| Yo |\n+------+    +----+\n",
            "",
            0,
        );
        assert!(diags.is_empty(), "{diags:?}");
        let scene = ditaa(&d, &Approx, &Theme::LIGHT);
        let texts: Vec<_> = scene
            .elements
            .iter()
            .filter_map(|e| match &e.primitive {
                Primitive::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["Hi", "Yo"]);
        // Two boxes, one line, one arrowhead.
        assert_eq!(scene.elements.len(), 2 + 1 + 1 + 2);
        assert!(scene.width > 100.0 && scene.height > 40.0);
    }
}
