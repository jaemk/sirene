//! Wire diagrams to a scene (PWIRE-2): boxes, spots, links, and text at their pixel positions.

use super::shapes;
use super::{
    Color, Element, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics, TextStyle, Theme,
};
use crate::wire::{Wire, WireLink};

const MARGIN: f32 = 10.0;
const NAME_SIZE: f32 = 12.0;
const TEXT_SIZE: f32 = 10.0;
/// Length of an arrowhead of a line, and of a bus.
const ARROW: f32 = 5.0;
const BUS_ARROW: f32 = 15.0;
/// The width of a bus band.
const BAND: f32 = 10.0;

fn el(primitive: Primitive) -> Element {
    Element {
        owner: Owner::Diagram,
        primitive,
    }
}

fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::rgb(u32::from_be_bytes([0, r, g, b]))
}

/// The outline of a bus band along its axis: `u` along the link, `v` across it.
fn bus(len: f32, arrows: (bool, bool)) -> Vec<(f32, f32)> {
    let mut p = Vec::new();
    if arrows.0 {
        p.extend([(0.0, 0.0), (BUS_ARROW, -10.0), (BUS_ARROW, -5.0)]);
    } else {
        p.push((0.0, -5.0));
    }
    if arrows.1 {
        p.extend([
            (len - BUS_ARROW, -5.0),
            (len - BUS_ARROW, -10.0),
            (len, 0.0),
            (len - BUS_ARROW, 10.0),
            (len - BUS_ARROW, 5.0),
        ]);
    } else {
        p.extend([(len, -5.0), (len, 5.0)]);
    }
    if arrows.0 {
        p.extend([(BUS_ARROW, 5.0), (BUS_ARROW, 10.0)]);
    } else {
        p.push((0.0, 5.0));
    }
    p
}

fn link(
    l: &WireLink,
    metrics: &impl TextMetrics,
    theme: &Theme,
    out: &mut Vec<Element>,
    extent: &mut (f32, f32),
) {
    let color = l.color.map_or(theme.edge, rgb);
    let len = (l.end - if l.vertical { l.y } else { l.x }).max(0.0);
    // Maps a point along (`u`) and across (`v`) the link to the drawing.
    let at = |u: f32, v: f32| {
        if l.vertical {
            (l.x + v, l.y + u)
        } else {
            (l.x + u, l.y + v)
        }
    };
    let (ex, ey) = at(len, 0.0);
    *extent = (extent.0.max(ex + 10.0), extent.1.max(ey + 10.0));
    if l.bus {
        // PlantUML draws the band from the start to 10 px across it, not centered on it.
        let points: Vec<_> = bus(len, l.arrows)
            .into_iter()
            .map(|(u, v)| at(u, v + BAND / 2.0))
            .collect();
        out.push(el(Primitive::Path {
            clip: None,
            segments: shapes::polygon(&points),
            fill: Some(theme.background),
            stroke: Some(Stroke {
                width: 1.0,
                color,
                dash: None,
            }),
        }));
    } else {
        out.push(el(Primitive::Path {
            clip: None,
            segments: vec![
                Segment::Move(Pt::new(at(1.0, 0.0).0, at(1.0, 0.0).1)),
                Segment::Line(Pt::new(at(len - 2.0, 0.0).0, at(len - 2.0, 0.0).1)),
            ],
            fill: None,
            stroke: Some(Stroke {
                width: 1.0,
                color,
                dash: None,
            }),
        }));
        let heads = [(l.arrows.0, 1.0, 1.0), (l.arrows.1, len - 2.0, -1.0)];
        for (on, tip, dir) in heads {
            if on {
                let points = [
                    at(tip, 0.0),
                    at(tip + dir * ARROW, -ARROW),
                    at(tip + dir * ARROW, ARROW),
                ];
                out.push(el(Primitive::Path {
                    clip: None,
                    segments: shapes::polygon(&points),
                    fill: Some(color),
                    stroke: None,
                }));
            }
        }
    }
    if !l.label.is_empty() {
        let w = metrics.width(&l.label, TEXT_SIZE);
        let (cx, cy) = if l.vertical {
            // PlantUML does not draw the label of a vertical link; it goes beside the line.
            (l.x + 12.0 + w / 2.0, l.y + len / 2.0)
        } else {
            // Left-aligned for a forward arrow, right-aligned for a backward one, else
            // centered; on the line, or on the band of a bus.
            let x = match l.arrows {
                (false, true) => l.x + 4.0,
                (true, false) => l.x + len - w - 4.0,
                _ => l.x + (len - w) / 2.0,
            };
            (x + w / 2.0, if l.bus { l.y + BAND / 2.0 } else { l.y })
        };
        out.push(el(Primitive::Path {
            clip: None,
            segments: shapes::polygon(&[
                (cx - w / 2.0, cy - TEXT_SIZE / 2.0),
                (cx + w / 2.0, cy - TEXT_SIZE / 2.0),
                (cx + w / 2.0, cy + TEXT_SIZE / 2.0),
                (cx - w / 2.0, cy + TEXT_SIZE / 2.0),
            ]),
            fill: Some(theme.background),
            stroke: None,
        }));
        out.push(el(Primitive::Text {
            text: l.label.clone(),
            center: Pt::new(cx, cy),
            size: TEXT_SIZE,
            color,
            style: TextStyle::default(),
        }));
    }
}

/// Draws `wire` (PWIRE-2).
pub fn wire(wire: &Wire, metrics: &impl TextMetrics, theme: &Theme) -> Scene {
    let mut out = Vec::new();
    let mut extent = (wire.width, wire.height);
    for b in &wire.boxes {
        extent = (extent.0.max(b.x + b.w), extent.1.max(b.y + b.h));
        out.push(el(Primitive::Path {
            clip: None,
            segments: shapes::polygon(&[
                (b.x, b.y),
                (b.x + b.w, b.y),
                (b.x + b.w, b.y + b.h),
                (b.x, b.y + b.h),
            ]),
            fill: b.fill.map(rgb),
            stroke: Some(Stroke {
                width: 1.0,
                color: theme.edge,
                dash: None,
            }),
        }));
        let w = metrics.width(&b.name, NAME_SIZE);
        out.push(el(Primitive::Text {
            text: b.name.clone(),
            center: Pt::new(b.x + 5.0 + w / 2.0, b.y + NAME_SIZE / 2.0 + 2.0),
            size: NAME_SIZE,
            color: theme.text,
            style: TextStyle::default(),
        }));
    }
    for l in &wire.links {
        link(l, metrics, theme, &mut out, &mut extent);
    }
    for s in &wire.spots {
        out.push(el(Primitive::Path {
            clip: None,
            segments: shapes::ellipse(Pt::new(s.x, s.y), 2.5, 2.5),
            fill: Some(rgb(s.color)),
            stroke: None,
        }));
    }
    for t in &wire.texts {
        for (i, line) in t.text.split('\n').enumerate() {
            let w = metrics.width(line, TEXT_SIZE);
            extent = (
                extent.0.max(t.x + w),
                extent.1.max(t.y + 12.0 * (i + 1) as f32),
            );
            out.push(el(Primitive::Text {
                text: line.to_string(),
                center: Pt::new(t.x + w / 2.0, t.y + 12.0 * i as f32 + TEXT_SIZE / 2.0 + 1.0),
                size: TEXT_SIZE,
                color: theme.text,
                style: TextStyle::default(),
            }));
        }
    }
    Scene {
        width: extent.0 + MARGIN,
        height: extent.1 + MARGIN,
        background: theme.background,
        elements: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Approx;

    #[test]
    fn draws_boxes_links_and_text() {
        let w = Wire {
            boxes: vec![crate::wire::WireBox {
                x: 10.0,
                y: 20.0,
                w: 100.0,
                h: 100.0,
                name: "A".into(),
                fill: None,
            }],
            links: vec![WireLink {
                vertical: false,
                bus: false,
                arrows: (false, true),
                x: 110.0,
                y: 25.0,
                end: 200.0,
                color: None,
                label: "go".into(),
            }],
            width: 120.0,
            height: 130.0,
            ..Wire::default()
        };
        let scene = wire(&w, &Approx, &Theme::LIGHT);
        assert!(scene.width >= 210.0 && scene.height >= 130.0);
        // Box and name, line and head, label background and text.
        assert_eq!(scene.elements.len(), 2 + 2 + 2);
    }
}
