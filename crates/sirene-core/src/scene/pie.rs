//! Pie chart to scene (MPIE-3).

use std::f32::consts::{FRAC_PI_2, TAU};

use super::git::{ink, pie_color};
use super::shapes::{self, BoxF};
use super::{
    Color, Element, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics, TextStyle, Theme,
};
use crate::pie::{Pie, percent};

const MARGIN: f32 = 16.0;
const RADIUS: f32 = 130.0;
/// Space between the circle and the legend.
const LEGEND_GAP: f32 = 40.0;
/// Side of a legend swatch.
const SWATCH: f32 = 14.0;
/// Space between a swatch and its text.
const SWATCH_GAP: f32 = 8.0;
/// Height of a legend row.
const ROW: f32 = 22.0;
/// Where a slice's percentage sits, as a fraction of the radius.
const LABEL_AT: f32 = 0.7;
/// Space between the circle and a percentage outside it.
const LABEL_GAP: f32 = 5.0;
/// How many places further out a percentage may move to clear the ones before it.
const RINGS: usize = 4;

fn path(
    owner: Owner,
    segments: Vec<Segment>,
    fill: Option<Color>,
    stroke: Option<Stroke>,
) -> Element {
    Element {
        owner,
        primitive: Primitive::Path {
            clip: None,
            segments,
            fill,
            stroke,
        },
    }
}

fn text(owner: Owner, text: String, center: Pt, size: f32, color: Color) -> Element {
    Element {
        owner,
        primitive: Primitive::Text {
            text,
            center,
            size,
            color,
            style: TextStyle::default(),
        },
    }
}

/// The point at `angle` (radians, clockwise from three o'clock) on a circle.
fn on_circle(c: Pt, r: f32, angle: f32) -> Pt {
    Pt::new(c.x + r * angle.cos(), c.y + r * angle.sin())
}

/// The box of `size` centered at `c`.
fn around(c: Pt, (w, h): (f32, f32)) -> BoxF {
    BoxF {
        x: c.x - w / 2.0,
        y: c.y - h / 2.0,
        w,
        h,
    }
}

fn overlap(a: BoxF, b: BoxF) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// Whether a box of `size` at `at` lies in the slice of `sweep` around the angle `mid`, in a
/// circle centered on the origin.
fn fits(at: Pt, size: (f32, f32), mid: f32, sweep: f32) -> bool {
    let b = around(at, size);
    [
        (b.x, b.y),
        (b.right(), b.y),
        (b.right(), b.bottom()),
        (b.x, b.bottom()),
    ]
    .into_iter()
    .all(|(x, y)| {
        // The corner's angle from the middle, from -PI to PI.
        let (sin, cos) = mid.sin_cos();
        let off = (y * cos - x * sin).atan2(x * cos + y * sin);
        x.hypot(y) < RADIUS && off.abs() < sweep / 2.0
    })
}

/// Where a percentage of `size` goes outside a circle centered on the origin, beside the middle
/// of its slice at `angle`: the nearest place clear of `taken`.
fn outside(angle: f32, size: (f32, f32), taken: &[BoxF]) -> Option<Pt> {
    let reach = (angle.cos().abs() * size.0 + angle.sin().abs() * size.1) / 2.0;
    (0..RINGS)
        .map(|k| {
            let out = RADIUS + LABEL_GAP + reach + k as f32 * (2.0 * reach + 2.0);
            on_circle(Pt::new(0.0, 0.0), out, angle)
        })
        // A slice's neighbors are the only ones near it, and the last may meet the first.
        .find(|&at| {
            let b = around(at, size);
            !taken.iter().any(|t| overlap(b, *t))
        })
}

/// The legend line for a slice: its label, and with `showData` its value.
fn legend_text(pie: &Pie, label: &str, value: f64) -> String {
    if pie.show_data {
        format!("{label} [{value}]")
    } else {
        label.to_owned()
    }
}

/// Draws `pie` (MPIE-3). A slice's wedge, percentage, and legend row are owned by
/// `Owner::Node(i)`, `i` its index in [`Pie::slices`] (WYSIWY-28).
pub fn pie(pie: &Pie, metrics: &impl TextMetrics, theme: &Theme) -> Scene {
    let lh = theme.line_height;
    let fs = theme.font_size;
    let title = pie
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let title_h = if title.is_some() { lh + 16.0 } else { 0.0 };
    let top = MARGIN + title_h;
    let order = pie.order();
    let ordered: Vec<_> = order.iter().map(|&i| &pie.slices[i]).collect();
    let owners: Vec<Owner> = order.into_iter().map(Owner::Node).collect();
    let total = pie.total();
    let legend: Vec<String> = ordered
        .iter()
        .map(|s| legend_text(pie, &s.label, s.value))
        .collect();
    let legend_h = legend.len() as f32 * ROW;
    let mut wedges = Vec::new();
    let edge = Stroke {
        width: 2.0,
        color: theme.background,
        dash: None,
    };
    // As in Mermaid, slices under 1% are left out and the others fill the circle; percentages
    // stay shares of the whole total.
    let shown = |v: f64| total > 0.0 && v / total >= 0.01;
    let drawn: f64 = ordered
        .iter()
        .map(|s| s.value)
        .filter(|&v| shown(v))
        .map(|v| v / total)
        .sum();
    // Slices and percentages are placed around the origin, then moved to the circle's center.
    let o = Pt::new(0.0, 0.0);
    let mut taken: Vec<BoxF> = Vec::new();
    let mut angle = -FRAC_PI_2;
    for (i, s) in ordered.iter().enumerate() {
        if !shown(s.value) {
            continue;
        }
        let share = (s.value / total / drawn) as f32;
        let sweep = share * TAU;
        let start = angle;
        angle += sweep;
        let fill = pie_color(theme, i);
        let segments = if share >= 0.9999 {
            shapes::ellipse(o, RADIUS, RADIUS)
        } else {
            vec![
                Segment::Move(o),
                Segment::Line(on_circle(o, RADIUS, start)),
                Segment::Arc {
                    radii: Pt::new(RADIUS, RADIUS),
                    large: sweep > std::f32::consts::PI,
                    sweep: true,
                    to: on_circle(o, RADIUS, angle),
                },
                Segment::Close,
            ]
        };
        wedges.push(path(owners[i], segments, Some(fill), Some(edge)));
        let pct = format!("{}%", percent(s.value, total));
        if share >= 0.9999 {
            wedges.push(text(owners[i], pct, o, fs, ink(fill)));
            continue;
        }
        let mid = start + sweep / 2.0;
        let size = (metrics.width(&pct, fs), fs);
        let at = on_circle(o, RADIUS * LABEL_AT, mid);
        if fits(at, size, mid, sweep) {
            wedges.push(text(owners[i], pct, at, fs, ink(fill)));
        } else if let Some(at) = outside(mid, size, &taken) {
            taken.push(around(at, size));
            wedges.push(text(owners[i], pct, at, fs, theme.text));
        }
    }
    // The circle keeps its place unless a percentage outside it needs the room.
    let far = |side: fn(&BoxF) -> f32| taken.iter().map(side).fold(RADIUS, f32::max);
    let (left, right) = (far(|b| -b.x), far(|b| b.right()));
    let above = far(|b| -b.y).max(legend_h / 2.0);
    let below = far(|b| b.bottom()).max(legend_h / 2.0);
    let c = Pt::new(MARGIN + left, top + above);
    let mut elements = wedges;
    for e in &mut elements {
        e.primitive.translate(c);
    }
    let outline = Stroke {
        width: 1.5,
        color: theme.edge,
        dash: None,
    };
    elements.push(path(
        Owner::Diagram,
        shapes::ellipse(c, RADIUS, RADIUS),
        None,
        Some(outline),
    ));
    // The legend, centered beside the circle.
    let lx = c.x + (RADIUS + LEGEND_GAP).max(right + MARGIN);
    let ly = c.y - legend_h / 2.0;
    let mut right = c.x + right;
    for (i, line) in legend.into_iter().enumerate() {
        let cy = ly + (i as f32 + 0.5) * ROW;
        let b = BoxF {
            x: lx,
            y: cy - SWATCH / 2.0,
            w: SWATCH,
            h: SWATCH,
        };
        elements.push(path(
            owners[i],
            shapes::rounded(b, 2.0),
            Some(pie_color(theme, i)),
            None,
        ));
        let w = metrics.width(&line, fs);
        let tx = lx + SWATCH + SWATCH_GAP;
        right = right.max(tx + w);
        let at = Pt::new(tx + w / 2.0, cy);
        elements.push(text(owners[i], line, at, fs, theme.text));
    }
    let title_size = fs * 1.2;
    let width =
        (right + MARGIN).max(title.map_or(0.0, |t| metrics.width(t, title_size)) + 2.0 * MARGIN);
    if let Some(t) = title {
        let at = Pt::new(width / 2.0, MARGIN + lh / 2.0);
        let title = text(Owner::Diagram, t.to_owned(), at, title_size, theme.text);
        elements.insert(0, title);
    }
    Scene::new(width, c.y + below + MARGIN, theme.page_color(), elements)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pie::Slice;
    use crate::scene::Approx;

    /// Percentages are inside their slices or clear of the circle, clear of each other, and in
    /// the drawing.
    #[test]
    fn percentages_do_not_overlap() {
        for values in [
            vec![386.0, 85.0, 15.0],
            vec![40.0, 30.0, 12.0, 8.0, 3.0, 2.0, 2.0, 1.0, 1.0, 1.0],
            vec![1.0; 60],
            (1..=30).map(f64::from).collect(),
            vec![97.0, 1.0, 1.0, 1.0],
        ] {
            let chart = Pie {
                slices: (values.iter().enumerate())
                    .map(|(i, &value)| Slice {
                        label: format!("s{i}"),
                        value,
                    })
                    .collect(),
                ..Default::default()
            };
            let scene = pie(&chart, &Approx, &Theme::LIGHT);
            let (a, z) = scene.bounds(Owner::Diagram).unwrap();
            let c = Pt::new((a.x + z.x) / 2.0, (a.y + z.y) / 2.0);
            let boxes: Vec<BoxF> = (scene.elements.iter())
                .filter_map(|e| match &e.primitive {
                    Primitive::Text {
                        text, center, size, ..
                    } if text.ends_with('%') => {
                        Some(around(*center, (Approx.width(text, *size), *size)))
                    }
                    _ => None,
                })
                .collect();
            // Slices under 1% are not drawn.
            let total: f64 = values.iter().sum();
            let shown = values.iter().filter(|v| **v / total >= 0.01).count();
            assert!(
                boxes.len() * 10 >= shown * 9,
                "{values:?}: {} of {shown}",
                boxes.len()
            );
            for (i, b) in boxes.iter().enumerate() {
                assert!(
                    b.x >= 0.0
                        && b.y >= 0.0
                        && b.right() <= scene.width
                        && b.bottom() <= scene.height,
                    "{values:?}: {b:?}"
                );
                assert!(
                    !boxes[..i].iter().any(|a| overlap(*a, *b)),
                    "{values:?}: {b:?}"
                );
                // Its corners are all in the circle, or its middle is past the rim.
                let far = (b.center().x - c.x).hypot(b.center().y - c.y);
                assert!(far < RADIUS * LABEL_AT + 1.0 || far > RADIUS + LABEL_GAP);
            }
        }
    }

    #[test]
    fn owners_are_source_indices_and_linear() {
        let small = Pie {
            slices: vec![
                Slice {
                    label: "a".into(),
                    value: 1.0,
                },
                Slice {
                    label: "b".into(),
                    value: 3.0,
                },
            ],
            ..Default::default()
        };
        let scene = pie(&small, &Approx, &Theme::LIGHT);
        let owner = |label: &str| {
            scene.elements.iter().find_map(|e| match &e.primitive {
                Primitive::Text { text, .. } if text == label => Some(e.owner),
                _ => None,
            })
        };
        assert_eq!(owner("a"), Some(Owner::Node(0)));
        assert_eq!(owner("b"), Some(Owner::Node(1)));

        let many = Pie {
            slices: (0..100_000)
                .map(|i| Slice {
                    label: format!("s{i}"),
                    value: 1.0,
                })
                .collect(),
            ..Default::default()
        };
        let started = cpu_time::ThreadTime::now();
        let scene = pie(&many, &Approx, &Theme::LIGHT);
        assert!(started.elapsed().as_secs() < 10);
        assert!(scene.elements.len() > 100_000);
    }
}
