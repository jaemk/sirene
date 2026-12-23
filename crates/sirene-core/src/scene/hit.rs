//! Finding what is drawn at a point (DISPLA-10).

use super::shapes::flatten;
use super::{Owner, Primitive, Pt, Scene, Segment};

impl Scene {
    /// The node, edge, or cluster drawn topmost at `p`: inside a filled path, or within `slop`
    /// of a stroked one (plus half its width). A path with neither fill nor stroke is a hit
    /// area and counts as filled. A clipped path hits only inside its clip rectangle. Text and
    /// the diagram's own elements are ignored.
    pub fn hit(&self, p: Pt, slop: f32) -> Option<Owner> {
        self.elements.iter().rev().find_map(|e| {
            let Primitive::Path {
                segments,
                fill,
                stroke,
                clip,
            } = &e.primitive
            else {
                return None;
            };
            if e.owner == Owner::Diagram {
                return None;
            }
            if clip.is_some_and(|r| {
                !(r.x..=r.x + r.w).contains(&p.x) || !(r.y..=r.y + r.h).contains(&p.y)
            }) {
                return None;
            }
            let parts = subpaths(segments);
            let area = fill.is_some() || stroke.is_none();
            let inside = area && parts.iter().any(|(pts, _)| contains(pts, p));
            let near = stroke.is_some_and(|s| {
                let reach = slop + s.width / 2.0;
                parts
                    .iter()
                    .any(|(pts, closed)| near(pts, *closed, p, reach))
            });
            (inside || near).then_some(e.owner)
        })
    }

    /// The bounding box (top left, bottom right) of the paths drawn for `owner`, each cut to
    /// its clip rectangle.
    pub fn bounds(&self, owner: Owner) -> Option<(Pt, Pt)> {
        self.bounds_where(|o| o == owner)
    }

    /// The bounding box of the paths drawn for any of `owners`, in one pass over the scene.
    pub fn bounds_of(&self, owners: &[Owner]) -> Option<(Pt, Pt)> {
        let owners: std::collections::HashSet<Owner> = owners.iter().copied().collect();
        self.bounds_where(|o| owners.contains(&o))
    }

    fn bounds_where(&self, mut keep: impl FnMut(Owner) -> bool) -> Option<(Pt, Pt)> {
        let mut points = self
            .elements
            .iter()
            .filter(|e| keep(e.owner))
            .filter_map(|e| match &e.primitive {
                Primitive::Path { segments, clip, .. } => {
                    let mut pts = flatten(segments);
                    // Only the part inside the clip rectangle is drawn.
                    if let Some(r) = clip {
                        for q in &mut pts {
                            q.x = q.x.max(r.x).min(r.x + r.w);
                            q.y = q.y.max(r.y).min(r.y + r.h);
                        }
                    }
                    Some(pts)
                }
                Primitive::Text { .. } => None,
            })
            .flatten();
        let first = points.next()?;
        Some(points.fold((first, first), |(lo, hi), q| {
            (
                Pt::new(lo.x.min(q.x), lo.y.min(q.y)),
                Pt::new(hi.x.max(q.x), hi.y.max(q.y)),
            )
        }))
    }
}

/// The flattened subpaths of a path, each with whether it is closed.
fn subpaths(segments: &[Segment]) -> Vec<(Vec<Pt>, bool)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, s) in segments.iter().enumerate() {
        if matches!(s, Segment::Move(_)) && i > start {
            out.push(&segments[start..i]);
            start = i;
        }
    }
    out.push(&segments[start..]);
    out.into_iter()
        .map(|part| {
            let closed = matches!(part.last(), Some(Segment::Close));
            (flatten(part), closed)
        })
        .filter(|(pts, _)| !pts.is_empty())
        .collect()
}

/// Even-odd containment in the polygon `pts`.
fn contains(pts: &[Pt], p: Pt) -> bool {
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Whether `p` is within `reach` of the polyline `pts` (closed back to its start when
/// `closed`).
fn near(pts: &[Pt], closed: bool, p: Pt, reach: f32) -> bool {
    let wrap = closed.then(|| (pts[pts.len() - 1], pts[0]));
    let mut pairs = pts.windows(2).map(|w| (w[0], w[1])).chain(wrap);
    if pts.len() == 1 {
        return distance(pts[0], pts[0], p) <= reach;
    }
    pairs.any(|(a, b)| distance(a, b, p) <= reach)
}

/// Distance from `p` to the segment from `a` to `b`.
fn distance(a: Pt, b: Pt, p: Pt) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    };
    let (x, y) = (a.x + t * dx - p.x, a.y + t * dy - p.y);
    (x * x + y * y).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flowchart;
    use crate::scene::{Approx, Theme};

    fn scene(src: &str) -> Scene {
        super::super::flowchart(
            &flowchart::parse(src).lower().flowchart,
            &Approx,
            &Theme::LIGHT,
        )
        .unwrap()
    }

    fn center(s: &Scene, owner: Owner) -> Pt {
        let (lo, hi) = s.bounds(owner).unwrap();
        Pt::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0)
    }

    #[test]
    fn nodes_edges_and_clusters() {
        let s =
            scene("---\ntitle: T\n---\nflowchart TD\n    subgraph G\n        A --> B\n    end\n");
        assert_eq!(s.hit(center(&s, Owner::Node(0)), 0.0), Some(Owner::Node(0)));
        assert_eq!(s.hit(center(&s, Owner::Node(1)), 0.0), Some(Owner::Node(1)));
        // The middle of the edge between the two nodes.
        let a = s.bounds(Owner::Node(0)).unwrap();
        let b = s.bounds(Owner::Node(1)).unwrap();
        let mid = Pt::new(center(&s, Owner::Node(0)).x, (a.1.y + b.0.y) / 2.0);
        assert_eq!(s.hit(mid, 2.0), Some(Owner::Edge(0)));
        // Beside the edge, inside the cluster.
        let beside = Pt::new(mid.x + 12.0, mid.y);
        assert_eq!(s.hit(beside, 2.0), Some(Owner::Cluster(0)));
        // The title and empty space hit nothing.
        assert_eq!(s.hit(Pt::new(s.width / 2.0, 20.0), 2.0), None);
        assert_eq!(s.hit(Pt::new(1.0, s.height - 1.0), 2.0), None);
        assert_eq!(s.bounds(Owner::Diagram), None);
    }

    #[test]
    fn bounds_of_several_owners_join() {
        let s = scene("flowchart LR\n    A --> B\n    C\n");
        let (a, b) = (
            s.bounds(Owner::Node(0)).unwrap(),
            s.bounds(Owner::Node(1)).unwrap(),
        );
        let joined = (
            Pt::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y)),
            Pt::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y)),
        );
        assert_eq!(
            s.bounds_of(&[Owner::Node(1), Owner::Node(0), Owner::Node(1)]),
            Some(joined)
        );
        assert_eq!(s.bounds_of(&[Owner::Node(2)]), s.bounds(Owner::Node(2)));
        assert_eq!(s.bounds_of(&[]), None);
        assert_eq!(s.bounds_of(&[Owner::Diagram]), None);
    }

    #[test]
    fn edge_labels_hit_their_edge() {
        let s = scene("flowchart LR\n    A -->|a long label| B\n");
        let label = s
            .elements
            .iter()
            .find_map(|e| match &e.primitive {
                Primitive::Text { text, center, .. } if text == "a long label" => Some(*center),
                _ => None,
            })
            .unwrap();
        assert_eq!(s.hit(label, 0.0), Some(Owner::Edge(0)));
    }

    /// A clipped path counts only inside its clip rectangle, for bounds and for hits.
    #[test]
    fn clip_limits_bounds_and_hits() {
        let strip = Primitive::Path {
            segments: vec![
                Segment::Move(Pt::new(10.0, 10.0)),
                Segment::Line(Pt::new(5000.0, 10.0)),
                Segment::Line(Pt::new(5000.0, 12.0)),
                Segment::Line(Pt::new(10.0, 12.0)),
                Segment::Close,
            ],
            fill: Some(Theme::LIGHT.edge),
            stroke: None,
            clip: Some(crate::scene::Rect::new(10.0, 0.0, 20.0, 30.0)),
        };
        let s = Scene {
            width: 100.0,
            height: 100.0,
            background: Theme::LIGHT.background,
            elements: vec![crate::scene::Element {
                owner: Owner::Node(0),
                primitive: strip,
            }],
            links: Vec::new(),
        };
        assert_eq!(
            s.bounds(Owner::Node(0)),
            Some((Pt::new(10.0, 10.0), Pt::new(30.0, 12.0)))
        );
        assert_eq!(s.hit(Pt::new(20.0, 11.0), 0.0), Some(Owner::Node(0)));
        assert_eq!(s.hit(Pt::new(60.0, 11.0), 0.0), None);
    }

    /// A node with a square root is as wide as its box, not its radical's uncut rule.
    #[cfg(feature = "math")]
    #[test]
    fn radicals_do_not_widen_their_node() {
        let s = scene("flowchart LR\n    A[\"$$\\sqrt{x}$$\"] --> B\n");
        let (a, b) = (
            s.bounds(Owner::Node(0)).unwrap(),
            s.bounds(Owner::Node(1)).unwrap(),
        );
        assert!(a.1.x < b.0.x, "{a:?} reaches {b:?}");
        assert!(a.1.x <= s.width, "{a:?}");
        let over_b = Pt::new((b.0.x + b.1.x) / 2.0, (a.0.y + a.1.y) / 2.0);
        assert_ne!(s.hit(over_b, 0.0), Some(Owner::Node(0)));
    }

    /// A brace's body is drawn by nothing but still hits its node.
    #[test]
    fn brace_body_hits_its_node() {
        let s = scene(
            "flowchart LR\n    A@{ shape: brace, label: \"a comment that is fairly long\" }\n",
        );
        assert_eq!(s.hit(center(&s, Owner::Node(0)), 0.0), Some(Owner::Node(0)));
    }

    #[test]
    fn geometry() {
        let square = [
            Pt::new(0.0, 0.0),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 10.0),
            Pt::new(0.0, 10.0),
        ];
        assert!(contains(&square, Pt::new(5.0, 5.0)));
        assert!(!contains(&square, Pt::new(15.0, 5.0)));
        assert!(near(&square, true, Pt::new(-1.0, 5.0), 1.5));
        assert!(!near(&square[..3], false, Pt::new(-1.0, 5.0), 1.5));
        assert!(near(&square[..1], false, Pt::new(1.0, 0.0), 1.5));
        assert_eq!(
            distance(Pt::new(0.0, 0.0), Pt::new(0.0, 0.0), Pt::new(3.0, 4.0)),
            5.0
        );
        let parts = subpaths(&[
            Segment::Move(Pt::new(0.0, 0.0)),
            Segment::Line(Pt::new(1.0, 0.0)),
            Segment::Close,
            Segment::Move(Pt::new(5.0, 5.0)),
            Segment::Line(Pt::new(6.0, 5.0)),
        ]);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].1 && !parts[1].1);
    }
}
