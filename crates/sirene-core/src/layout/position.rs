//! Cross-axis positions within ranks (LAYOUT-6).

const ROUNDS: usize = 4;

/// How hard a floating element pulls toward the center, against the elements with edges in
/// its layer: next to nothing, so a cluster title gives way to the border ports beside it.
const FLOATING: f64 = 1e-3;

/// Cross-axis extent of an element around its anchor.
#[derive(Debug, Clone, Copy)]
pub(super) struct Span {
    /// Cells left of the anchor.
    pub left: i32,
    /// Cells right of the anchor.
    pub right: i32,
    /// An edge dummy, label-less proxy, or other one-cell line element.
    pub line: bool,
    /// Has no edges in this container and is pulled toward the content center.
    pub floating: bool,
    /// A place an edge passes through (a dummy, a label, or a border port), not one of its ends.
    pub passing: bool,
}

/// A segment between consecutive layers, with its port offsets from each end's anchor.
#[derive(Debug, Clone, Copy)]
pub(super) struct Link {
    pub upper: usize,
    pub lower: usize,
    pub upper_off: i32,
    pub lower_off: i32,
    /// Part of an edge kept straight before others, between two nodes of one group.
    pub heavy: bool,
    /// How much of the edge is to be straight at each end the segment has of it (LAYOUT-8).
    pub upper_lead: i32,
    pub lower_lead: i32,
}

/// How many times long edges are straightened, each time around the last one's places.
const STRAIGHTEN: usize = 3;

/// The most pairs of edges trading places between two layers that are moved apart, and the most
/// places each edge is compared with.
const PART_LIMIT: usize = 64;

/// How much harder a heavy link pulls, as in Graphviz.
const HEAVY: f64 = 100.0;

#[derive(Clone, Copy)]
enum Toward {
    Up,
    Down,
    Both,
}

struct Placer<'a> {
    spans: &'a [Span],
    links: &'a [Link],
    up: Vec<Vec<usize>>,
    down: Vec<Vec<usize>>,
    node_gap: i32,
    edge_gap: i32,
    x: Vec<f64>,
}

/// Returns each element's anchor. Elements in a layer keep their order and are separated by
/// `node_gap`, or `edge_gap` between two line elements. Two edges no more than `near` apart count
/// as on one line.
pub(super) fn position(
    layers: &[Vec<usize>],
    spans: &[Span],
    links: &[Link],
    node_gap: i32,
    edge_gap: i32,
    near: i32,
) -> Vec<i32> {
    let n = spans.len();
    let mut up = vec![Vec::new(); n];
    let mut down = vec![Vec::new(); n];
    for (i, l) in links.iter().enumerate() {
        up[l.lower].push(i);
        down[l.upper].push(i);
    }
    let mut p = Placer {
        spans,
        links,
        up,
        down,
        node_gap,
        edge_gap,
        x: vec![0.0; n],
    };
    for layer in layers {
        let mut at = 0;
        for (i, &e) in layer.iter().enumerate() {
            if i > 0 {
                at += p.sep(layer[i - 1], e);
            }
            p.x[e] = f64::from(at);
        }
    }
    for _ in 0..ROUNDS {
        for layer in layers.iter().skip(1) {
            p.place(layer, Toward::Up);
        }
        for layer in layers.iter().rev().skip(1) {
            p.place(layer, Toward::Down);
        }
    }
    for layer in layers {
        p.place(layer, Toward::Both);
    }
    let beside = Beside::new(layers, n);
    let runs = p.runs(layers);
    for _ in 0..STRAIGHTEN {
        let mut moved = false;
        for run in &runs {
            moved |= p.straighten(run, &beside);
        }
        for &e in layers.iter().flatten() {
            moved |= p.align(e, &beside);
        }
        if !moved {
            break;
        }
    }
    let mut anchors = vec![0; n];
    for layer in layers {
        for (i, &e) in layer.iter().enumerate() {
            // Half up, so positions an integer apart round the same way on either side of 0.
            let mut a = (p.x[e] + 0.5).floor() as i32;
            if i > 0 {
                let prev = layer[i - 1];
                a = a.max(anchors[prev] + p.sep(prev, e));
            }
            anchors[e] = a;
        }
    }
    p.part(layers, &runs, &beside, &mut anchors, near);
    anchors
}

impl Placer<'_> {
    /// Minimum anchor distance between neighbors `a` (left) and `b`.
    fn sep(&self, a: usize, b: usize) -> i32 {
        let (sa, sb) = (self.spans[a], self.spans[b]);
        let gap = if sa.line && sb.line {
            self.edge_gap
        } else {
            self.node_gap
        };
        sa.right + sb.left + 1 + gap
    }

    fn weight(&self, l: &Link) -> f64 {
        let w = match (self.spans[l.upper].line, self.spans[l.lower].line) {
            (true, true) => 8.0,
            (false, false) => 1.0,
            _ => 2.0,
        };
        if l.heavy { w * HEAVY } else { w }
    }

    /// Midpoint of the extent of all non-floating elements.
    fn center(&self) -> f64 {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for (e, s) in self.spans.iter().enumerate() {
            if !s.floating {
                lo = lo.min(self.x[e] - f64::from(s.left));
                hi = hi.max(self.x[e] + f64::from(s.right));
            }
        }
        if lo.is_finite() { (lo + hi) / 2.0 } else { 0.0 }
    }

    fn place(&mut self, layer: &[usize], toward: Toward) {
        if layer.is_empty() {
            return;
        }
        // Only layers with a floating element need the center, which costs a pass over all
        // elements.
        let center = if layer.iter().any(|&e| self.spans[e].floating) {
            self.center()
        } else {
            0.0
        };
        let mut desired = Vec::with_capacity(layer.len());
        let mut weights = Vec::with_capacity(layer.len());
        let mut values = Vec::new();
        for &e in layer {
            values.clear();
            if matches!(toward, Toward::Up | Toward::Both) {
                for &i in &self.up[e] {
                    let l = &self.links[i];
                    let v = self.x[l.upper] + f64::from(l.upper_off - l.lower_off);
                    values.push((v, self.weight(l)));
                }
            }
            if matches!(toward, Toward::Down | Toward::Both) {
                for &i in &self.down[e] {
                    let l = &self.links[i];
                    let v = self.x[l.lower] + f64::from(l.lower_off - l.upper_off);
                    values.push((v, self.weight(l)));
                }
            }
            let (d, w) = if self.spans[e].floating {
                (center, FLOATING)
            } else if values.is_empty() {
                (self.x[e], 0.01)
            } else {
                let total = values.iter().map(|v| v.1).sum();
                (weighted_median(&mut values), total)
            };
            desired.push(d);
            weights.push(w);
        }
        let seps: Vec<f64> = layer
            .windows(2)
            .map(|w| f64::from(self.sep(w[0], w[1])))
            .collect();
        for (&e, x) in layer.iter().zip(project(&desired, &weights, &seps)) {
            self.x[e] = x;
        }
        self.compact(layer);
    }

    /// The runs of passing elements linked one to one from layer to layer, from the top down:
    /// what an edge passes through between its ends.
    fn runs(&self, layers: &[Vec<usize>]) -> Vec<Vec<usize>> {
        let next = |e: usize| match self.down[e].as_slice() {
            &[i] if self.spans[e].passing => Some(self.links[i].lower),
            _ => None,
        };
        let inner = |e: usize| self.spans[e].passing && self.up[e].len() == 1;
        let mut runs = Vec::new();
        for &e in layers.iter().flatten() {
            let passing = self.spans[e].passing && self.up[e].len() + self.down[e].len() > 0;
            // Not the first: a run through the element above goes on through this one.
            let above = || self.links[self.up[e][0]].upper;
            if !passing || inner(e) && next(above()) == Some(e) {
                continue;
            }
            let mut run = vec![e];
            let mut at = e;
            while let Some(below) = next(at).filter(|&b| inner(b)) {
                run.push(below);
                at = below;
            }
            runs.push(run);
        }
        runs
    }

    /// Puts as much of `run` as fits between its neighbors on one line, in line with one of its
    /// ends when there is room: the one that is to be straight for longer, or else the lower.
    /// Returns whether anything moved.
    fn straighten(&mut self, run: &[usize], beside: &Beside) -> bool {
        // Where the ports of the ends are; a run from or to a border may have none.
        let (above, upper_lead) = match self.up[run[0]].as_slice() {
            &[i] => {
                let l = &self.links[i];
                let port = self.x[l.upper] + f64::from(l.upper_off - l.lower_off);
                (Some(port), l.upper_lead)
            }
            _ => (None, 0),
        };
        let (below, lower_lead) = match self.down[run[run.len() - 1]].as_slice() {
            &[i] => {
                let l = &self.links[i];
                let port = self.x[l.lower] + f64::from(l.lower_off - l.upper_off);
                (Some(port), l.lower_lead)
            }
            _ => (None, 0),
        };
        let mut moved = false;
        let mut start = 0;
        while start < run.len() {
            // The longest piece from here with a line free of the elements beside it.
            let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
            let mut end = start;
            while end < run.len() {
                let (l, h) = self.room(run[end], beside);
                let (l, h) = (lo.max(l), hi.min(h));
                if l > h && end > start {
                    break;
                }
                (lo, hi) = (l, h);
                end += 1;
            }
            // Rounding can leave an element a hair short of its room.
            hi = hi.max(lo);
            let piece = &run[start..end];
            let fits = |x: &f64| (lo..=hi).contains(x);
            let below = below.filter(|_| end == run.len()).filter(fits);
            let above = above.filter(|_| start == 0).filter(fits);
            let port = if upper_lead > lower_lead {
                above.or(below)
            } else {
                below.or(above)
            };
            let x = port.unwrap_or_else(|| {
                let mut xs: Vec<f64> = piece.iter().map(|&e| self.x[e]).collect();
                xs.sort_by(f64::total_cmp);
                xs[xs.len() / 2].clamp(lo, hi)
            });
            for &e in piece {
                moved |= (self.x[e] - x).abs() > 0.5;
                self.x[e] = x;
            }
            start = end;
        }
        moved
    }

    /// Moves an end with at most one edge on each side in line with one of them when it is in
    /// line with neither and there is room. Returns whether it moved. (An end with more edges
    /// stays in the middle of them.)
    fn align(&mut self, e: usize, beside: &Beside) -> bool {
        let (up, down) = (&self.up[e], &self.down[e]);
        if self.spans[e].passing || self.spans[e].floating || up.len() > 1 || down.len() > 1 {
            return false;
        }
        let up = up.iter().map(|&i| {
            let l = &self.links[i];
            self.x[l.upper] + f64::from(l.upper_off - l.lower_off)
        });
        let down = down.iter().map(|&i| {
            let l = &self.links[i];
            self.x[l.lower] + f64::from(l.lower_off - l.upper_off)
        });
        let ports: Vec<f64> = up.chain(down).collect();
        if ports.iter().any(|p| (p - self.x[e]).abs() < 0.5) {
            return false;
        }
        let (lo, hi) = self.room(e, beside);
        let near = |p: &f64| (p - self.x[e]).abs();
        let to = (ports.into_iter())
            .filter(|p| lo <= *p && *p <= hi)
            .min_by(|a, b| near(a).total_cmp(&near(b)));
        if let Some(to) = to {
            self.x[e] = to;
        }
        to.is_some()
    }

    /// Where the anchor of `e` can be between the elements beside it.
    fn room(&self, e: usize, beside: &Beside) -> (f64, f64) {
        let (before, after) = beside.0[e];
        let lo = before.map(|b| self.x[b] + f64::from(self.sep(b, e)));
        let hi = after.map(|a| self.x[a] - f64::from(self.sep(e, a)));
        (lo.unwrap_or(f64::NEG_INFINITY), hi.unwrap_or(f64::INFINITY))
    }

    /// Where a link leaves the upper layer and reaches the lower one.
    fn ends(&self, link: usize, x: &[i32]) -> (i32, i32) {
        let l = &self.links[link];
        (x[l.upper] + l.upper_off, x[l.lower] + l.lower_off)
    }

    /// Moves edges off each other's lines where two trade places between two layers, each
    /// arriving where the other leaves: whichever turns first, they would share a line.
    fn part(
        &self,
        layers: &[Vec<usize>],
        runs: &[Vec<usize>],
        beside: &Beside,
        x: &mut [i32],
        near: i32,
    ) {
        let mut pairs = Vec::new();
        for layer in layers {
            let mut moving: Vec<(i32, i32, usize)> = (layer.iter().flat_map(|&e| &self.down[e]))
                .map(|&i| {
                    let (top, bottom) = self.ends(i, x);
                    (top, bottom, i)
                })
                .filter(|&(top, bottom, _)| top != bottom)
                .collect();
            moving.sort_unstable();
            let found = moving.iter().flat_map(|&(top, bottom, i)| {
                let from = moving.partition_point(|m| m.0 < bottom.saturating_sub(near));
                (moving[from..].iter().take(PART_LIMIT))
                    .take_while(move |m| m.0 <= bottom.saturating_add(near))
                    .filter(move |m| i < m.2 && trade((top, bottom), (m.0, m.1), near))
                    .map(move |m| (i, m.2))
            });
            pairs.extend(found.take(PART_LIMIT));
        }
        if pairs.is_empty() {
            return;
        }
        // The straight piece of its run that each passing element is in.
        let mut pieces: Vec<&[usize]> = Vec::new();
        let mut piece_of = vec![None; x.len()];
        for piece in runs.iter().flat_map(|r| r.chunk_by(|&a, &b| x[a] == x[b])) {
            for &e in piece {
                piece_of[e] = Some(pieces.len());
            }
            pieces.push(piece);
        }
        let extent = |x: &[i32]| {
            let sides = self.spans.iter().zip(x);
            sides.fold((i32::MAX, i32::MIN), |(lo, hi), (s, &x)| {
                (lo.min(x - s.left), hi.max(x + s.right))
            })
        };
        let (lo, hi) = extent(x);
        for (i, j) in pairs {
            let (a, b) = (self.ends(i, x), self.ends(j, x));
            if !trade(a, b, near) {
                continue;
            }
            let (la, lb) = (self.links[i], self.links[j]);
            // Each end of the two, where it is, and where on the other's line that is.
            let ends = [
                (la.upper, a.0, b.1),
                (la.lower, a.1, b.0),
                (lb.upper, b.0, a.1),
                (lb.lower, b.1, a.0),
            ];
            let mut best: Option<((i32, i32, i32), usize, i32)> = None;
            for (e, at, line) in ends {
                let Some(piece) = piece_of[e] else { continue };
                for by in [line + near + 1 - at, line - near - 1 - at] {
                    let Some(bends) = self.bends_after(pieces[piece], by, beside, x, near) else {
                        continue;
                    };
                    let (s, to) = (self.spans[e], x[e] + by);
                    let wider = (lo - (to - s.left)).max(0) + (to + s.right - hi).max(0);
                    let cost = (bends, wider, by.abs());
                    if best.is_none_or(|(least, _, _)| cost < least) {
                        best = Some((cost, piece, by));
                    }
                }
            }
            if let Some((_, piece, by)) = best {
                for &e in pieces[piece] {
                    x[e] += by;
                }
            }
        }
    }

    /// How many more of its two ends' links turn with `piece` moved `by`; `None` when it does not
    /// fit between its neighbors there, or would trade places with another edge.
    fn bends_after(
        &self,
        piece: &[usize],
        by: i32,
        beside: &Beside,
        x: &mut [i32],
        near: i32,
    ) -> Option<i32> {
        let fits = piece.iter().all(|&e| {
            let (before, after) = beside.0[e];
            let to = x[e] + by;
            before.is_none_or(|b| x[b] + self.sep(b, e) <= to)
                && after.is_none_or(|a| to + self.sep(e, a) <= x[a])
        });
        let (&first, &last) = (piece.first()?, piece.last()?);
        if !fits {
            return None;
        }
        let ends = || self.up[first].iter().chain(&self.down[last]);
        let turns = |x: &[i32]| {
            let turning = ends().filter(|&&i| {
                let (top, bottom) = self.ends(i, x);
                top != bottom
            });
            turning.count() as i32
        };
        let before = turns(x);
        for &e in piece {
            x[e] += by;
        }
        let after = turns(x);
        let trades = ends().any(|&i| {
            let at = self.ends(i, x);
            // The other links between the same two layers.
            let layer = beside.around(self.links[i].upper);
            let mut others = layer.flat_map(|e| &self.down[e]);
            others.any(|&o| o != i && trade(at, self.ends(o, x), near))
        });
        for &e in piece {
            x[e] -= by;
        }
        (!trades).then_some(after - before)
    }

    fn isolated(&self, e: usize) -> bool {
        !self.spans[e].floating && self.up[e].is_empty() && self.down[e].is_empty()
    }

    /// Packs elements without links against their neighbors, so they do not stay where earlier
    /// passes pushed them: toward the previous element, or the next one for a leading run.
    fn compact(&mut self, layer: &[usize]) {
        let lead = layer
            .iter()
            .position(|&e| !self.isolated(e))
            .unwrap_or(layer.len());
        for i in (0..lead.min(layer.len().saturating_sub(1))).rev() {
            self.x[layer[i]] = self.x[layer[i + 1]] - f64::from(self.sep(layer[i], layer[i + 1]));
        }
        for i in lead.max(1)..layer.len() {
            if self.isolated(layer[i]) {
                self.x[layer[i]] =
                    self.x[layer[i - 1]] + f64::from(self.sep(layer[i - 1], layer[i]));
            }
        }
    }
}

/// The elements before and after each element in its layer.
struct Beside(Vec<(Option<usize>, Option<usize>)>);

impl Beside {
    fn new(layers: &[Vec<usize>], elements: usize) -> Self {
        let mut beside = vec![(None, None); elements];
        for layer in layers {
            for w in layer.windows(2) {
                beside[w[0]].1 = Some(w[1]);
                beside[w[1]].0 = Some(w[0]);
            }
        }
        Beside(beside)
    }

    /// The elements of the layer of `e`, itself included.
    fn around(&self, e: usize) -> impl Iterator<Item = usize> + '_ {
        let before = std::iter::successors(self.0[e].0, |&b| self.0[b].0);
        let after = std::iter::successors(Some(e), |&a| self.0[a].1);
        before.chain(after)
    }
}

/// Whether two links between the same layers, each as `(top, bottom)`, go opposite ways between
/// the same two places, or ones at most `near` from them.
fn trade(a: (i32, i32), b: (i32, i32), near: i32) -> bool {
    let close = |p: i32, q: i32| p.abs_diff(q) <= near.unsigned_abs();
    close(a.0, b.1) && close(b.0, a.1) && (a.0 < a.1) != (b.0 < b.1) && a.0 != a.1 && b.0 != b.1
}

/// The weighted median of `(value, weight)` pairs; an exact tie averages the two middle values.
fn weighted_median(values: &mut [(f64, f64)]) -> f64 {
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = values.iter().map(|v| v.1).sum::<f64>() / 2.0;
    let mut acc = 0.0;
    for i in 0..values.len() - 1 {
        acc += values[i].1;
        if acc == half {
            return (values[i].0 + values[i + 1].0) / 2.0;
        }
        if acc > half {
            return values[i].0;
        }
    }
    values[values.len() - 1].0
}

/// Positions closest (weighted least squares) to `desired` with `x[i+1] - x[i] >= seps[i]`,
/// by pool-adjacent-violators on the separation-shifted targets.
fn project(desired: &[f64], weights: &[f64], seps: &[f64]) -> Vec<f64> {
    let mut offsets = vec![0.0; desired.len()];
    for i in 1..desired.len() {
        offsets[i] = offsets[i - 1] + seps[i - 1];
    }
    // (weighted sum, total weight, count)
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for i in 0..desired.len() {
        blocks.push((weights[i] * (desired[i] - offsets[i]), weights[i], 1));
        while blocks.len() >= 2 {
            let b = blocks[blocks.len() - 1];
            let a = blocks[blocks.len() - 2];
            if a.0 / a.1 <= b.0 / b.1 {
                break;
            }
            blocks.pop();
            let n = blocks.len() - 1;
            blocks[n] = (a.0 + b.0, a.1 + b.1, a.2 + b.2);
        }
    }
    let mut out = Vec::with_capacity(desired.len());
    for (sum, weight, count) in blocks {
        for _ in 0..count {
            out.push(sum / weight + offsets[out.len()]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(w: i32) -> Span {
        Span {
            left: w / 2,
            right: w - 1 - w / 2,
            line: false,
            floating: false,
            passing: false,
        }
    }

    fn link(upper: usize, lower: usize) -> Link {
        Link {
            upper,
            lower,
            upper_off: 0,
            lower_off: 0,
            heavy: false,
            upper_lead: 0,
            lower_lead: 0,
        }
    }

    #[test]
    fn heavy_links_win() {
        // 0 and 1 above 2: 2 sits under the middle, or under 1 when its link is heavy.
        let layers = vec![vec![0, 1], vec![2]];
        let spans = [node(5), node(5), node(5)];
        let x = position(&layers, &spans, &[link(0, 2), link(1, 2)], 3, 1, 0);
        assert_eq!(x[2] * 2, x[0] + x[1]);
        let heavy = Link {
            heavy: true,
            ..link(1, 2)
        };
        let x = position(&layers, &spans, &[link(0, 2), heavy], 3, 1, 0);
        assert_eq!(x[2], x[1]);
    }

    #[test]
    fn projection_keeps_separation() {
        assert_eq!(project(&[0.0, 0.0], &[1.0, 1.0], &[4.0]), [-2.0, 2.0]);
        assert_eq!(project(&[0.0, 10.0], &[1.0, 1.0], &[4.0]), [0.0, 10.0]);
        assert_eq!(project(&[0.0, 0.0], &[3.0, 1.0], &[4.0]), [-1.0, 3.0]);
        assert!(project(&[], &[], &[]).is_empty());
    }

    #[test]
    fn medians() {
        assert_eq!(weighted_median(&mut [(4.0, 1.0)]), 4.0);
        assert_eq!(weighted_median(&mut [(10.0, 1.0), (0.0, 1.0)]), 5.0);
        assert_eq!(weighted_median(&mut [(0.0, 1.0), (10.0, 8.0)]), 10.0);
        assert_eq!(
            weighted_median(&mut [(0.0, 1.0), (1.0, 1.0), (9.0, 1.0)]),
            1.0
        );
    }

    #[test]
    fn parent_centers_over_children() {
        // 0 above 1 and 2.
        let layers = vec![vec![0], vec![1, 2]];
        let spans = [node(5), node(5), node(5)];
        let x = position(&layers, &spans, &[link(0, 1), link(0, 2)], 3, 1, 0);
        assert_eq!(x[2] - x[1], 8);
        assert_eq!(x[0] * 2, x[1] + x[2]);
    }

    #[test]
    fn chain_is_straight_and_ports_align() {
        let layers = vec![vec![0], vec![1]];
        let spans = [node(7), node(4)];
        let l = Link {
            upper: 0,
            lower: 1,
            upper_off: 2,
            lower_off: -1,
            heavy: false,
            upper_lead: 0,
            lower_lead: 0,
        };
        let x = position(&layers, &spans, &[l], 3, 1, 0);
        assert_eq!(x[0] + 2, x[1] - 1);
    }

    /// An edge past nodes of other widths is one line, in line with the end that is to be
    /// straight for longer.
    #[test]
    fn long_edges_are_straight() {
        let line = Span {
            passing: true,
            line: true,
            ..node(1)
        };
        // 0 above 1, 2, and 3, each beside a dummy (4, 5, 6) of the edge from 0 to 7.
        let layers = vec![vec![0], vec![1, 4], vec![2, 5], vec![3, 6], vec![7]];
        let mut spans = vec![node(9), node(5), node(21), node(11)];
        spans.extend([line, line, line, node(5)]);
        for (upper_lead, lower_lead) in [(0, 9), (9, 0)] {
            let mut links = vec![link(0, 1), link(1, 2), link(2, 3)];
            links.extend([link(0, 4), link(4, 5), link(5, 6), link(6, 7)]);
            links[3].upper_off = 3;
            links[3].upper_lead = upper_lead;
            links[6].lower_lead = lower_lead;
            let x = position(&layers, &spans, &links, 3, 1, 0);
            assert_eq!((x[4], x[5]), (x[5], x[6]), "{x:?}");
            assert!(x[7] == x[6] || x[0] + 3 == x[4], "{x:?}");
        }
    }

    /// An edge from beside one node to the next, and one from the first node to beside the next,
    /// do not run on the same two lines.
    #[test]
    fn edges_do_not_trade_places() {
        let line = Span {
            passing: true,
            line: true,
            ..node(1)
        };
        // Nodes 0 and 2 in line, with a dummy beside each: 1 -> 2 passes 0, and 0 -> 3 passes 2.
        let layers = vec![vec![0, 1], vec![2, 3]];
        let spans = [node(9), line, node(9), line];
        let side = |upper, upper_off, lower, lower_off| Link {
            upper_off,
            lower_off,
            ..link(upper, lower)
        };
        let between = Link {
            heavy: true,
            ..side(0, -2, 2, -2)
        };
        let links = [between, side(1, 0, 2, 2), side(0, 2, 3, 0)];
        for near in [0, 2] {
            let x = position(&layers, &spans, &links, 3, 1, near);
            assert_eq!(x[0], x[2], "{x:?}");
            assert_eq!((x[1] - x[3]).abs(), near + 1, "{x:?}");
            assert!(x[1] - x[0] >= 8 && x[3] - x[2] >= 8, "{x:?}");
        }
    }

    #[test]
    fn trades() {
        assert!(trade((0, 5), (5, 0), 0));
        assert!(!trade((0, 5), (6, 0), 0));
        assert!(trade((0, 5), (6, 1), 1));
        // The same way, or straight.
        assert!(!trade((0, 1), (1, 2), 1));
        assert!(!trade((3, 3), (3, 3), 1));
    }

    #[test]
    fn floating_elements_move_to_the_center() {
        let layers = vec![vec![0, 1, 2], vec![3]];
        let mut spans = vec![node(3); 4];
        spans[3].floating = true;
        spans[3].line = true;
        let x = position(&layers, &spans, &[], 3, 1, 0);
        assert_eq!(x[3], x[1]);
    }

    #[test]
    fn line_elements_use_the_edge_gap() {
        let line = Span {
            left: 0,
            right: 0,
            line: true,
            floating: false,
            passing: true,
        };
        let layers = vec![vec![0, 1], vec![2, 3]];
        let spans = [node(3), node(3), line, line];
        let x = position(&layers, &spans, &[link(0, 2), link(1, 3)], 3, 1, 0);
        assert!(x[3] - x[2] >= 2);
        assert_eq!(x[1] - x[0], 6);
    }
}
