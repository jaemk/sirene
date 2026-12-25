//! Track assignment for the cross-axis part of routes in a gap between ranks (LAYOUT-8).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

/// A route segment through a gap, entering at cross position `top` and leaving at `bottom`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Jog {
    pub top: i32,
    pub bottom: i32,
    /// A flat edge's: it enters and leaves through the top of the gap, `bottom` being where it
    /// goes back up.
    pub flat: bool,
}

impl Jog {
    fn lo(self) -> i32 {
        self.top.min(self.bottom)
    }

    fn hi(self) -> i32 {
        self.top.max(self.bottom)
    }

    fn strictly_inside(self, x: i32) -> bool {
        self.lo() < x && x < self.hi()
    }
}

/// Assigns each jog that changes position a track, numbered from the upper rank. Returns the
/// track per jog (`None` for straight ones) and the number of tracks.
///
/// A jog whose upper part shares a column with another's lower part turns first, so the two do
/// not overlap; one whose upper part is within `near` of another's lower part does too where
/// possible. Where possible a jog also turns before crossing another's cross-axis part.
pub(super) fn tracks(jogs: &[Jog], near: i32) -> (Vec<Option<usize>>, usize) {
    let moving = (0..jogs.len())
        .filter(|&i| jogs[i].top != jogs[i].bottom)
        .count();
    assign(jogs, moving <= PREFER_LIMIT, near)
}

/// [`tracks`], ordered by [`preferred`] when `prefer`, else by [`Columns`] alone.
fn assign(jogs: &[Jog], prefer: bool, near: i32) -> (Vec<Option<usize>>, usize) {
    let moving: Vec<usize> = (0..jogs.len())
        .filter(|&i| jogs[i].top != jogs[i].bottom)
        .collect();
    let m = moving.len();
    // The jogs that must turn first: pairwise, or by shared column (the same relation as
    // `same_column`, which can have a number of pairs quadratic in the jogs).
    let (order, pairs, columns) = if prefer {
        let after = preferred(jogs, &moving, near);
        let mut before: Vec<Vec<usize>> = vec![Vec::new(); m];
        for (a, next) in after.iter().enumerate() {
            for &b in next {
                before[b].push(a);
            }
        }
        (topological(&after, &before), before, None)
    } else {
        let columns = Columns::new(jogs, &moving);
        (columns.order(), Vec::new(), Some(columns))
    };
    // With columns, the highest track taken so far by a jog with an upper part in each.
    let mut highest: Vec<Option<usize>> =
        vec![None; columns.as_ref().map_or(0, |c| c.uppers.len())];
    let mut track = vec![None; jogs.len()];
    let mut rows: Vec<Track> = Vec::new();
    // Per cross position at a jog's end, a track below which every track is taken there.
    let mut taken_below: HashMap<i32, usize> = HashMap::new();
    let mut assigned = vec![None; m];
    for &a in &order {
        let j = jogs[moving[a]];
        let below = |x: i32| taken_below.get(&x).copied().unwrap_or(0);
        let min = match &columns {
            Some(c) => c
                .lower
                .get(a)
                .copied()
                .flatten()
                .and_then(|c| highest.get(c).copied().flatten())
                .map_or(0, |t| t + 1),
            None => pairs
                .get(a)
                .into_iter()
                .flatten()
                .filter_map(|&p| assigned[p])
                .map(|t: usize| t + 1)
                .max()
                .unwrap_or(0),
        };
        // The lowest free track at or above `min` (first fit); past `PROBE_LIMIT` taken tracks,
        // a new one.
        let mut t = min.max(below(j.lo())).max(below(j.hi()));
        let mut probes = 0;
        while rows.get(t).is_some_and(|row| row.overlaps(j.lo(), j.hi())) {
            probes += 1;
            t = if probes < PROBE_LIMIT {
                t + 1
            } else {
                rows.len()
            };
        }
        if rows.len() <= t {
            rows.resize_with(t + 1, Track::default);
        }
        if let Some(row) = rows.get_mut(t) {
            row.insert(j.lo(), j.hi());
        }
        // Moved only when the jog took the track it stood at: amortized constant for a column
        // shared by many routes, nothing for a column of one.
        for x in [j.lo(), j.hi()] {
            if taken_below.get(&x).copied().unwrap_or(0) != t {
                continue;
            }
            let at = taken_below.entry(x).or_insert(0);
            let mut steps = 0;
            while steps < PROBE_LIMIT && rows.get(*at).is_some_and(|row| row.overlaps(x, x)) {
                *at += 1;
                steps += 1;
            }
        }
        if let Some(c) = &columns {
            for &col in c.upper.get(a).into_iter().flatten().flatten() {
                if let Some(h) = highest.get_mut(col) {
                    *h = Some(h.map_or(t, |h| h.max(t)));
                }
            }
        }
        assigned[a] = Some(t);
        track[moving[a]] = Some(t);
    }
    (track, rows.len())
}

/// The [`same_column`] relation by column: every jog with an upper part in a column turns
/// before every jog with its lower part there. Its size is linear in the jogs.
struct Columns {
    /// Per moving jog, the column of its lower part (none for a flat jog).
    lower: Vec<Option<usize>>,
    /// Per moving jog, the columns of its upper parts (two for a flat jog).
    upper: Vec<[Option<usize>; 2]>,
    /// Per column, the number of jogs with an upper part there.
    uppers: Vec<usize>,
    /// Per column, the jogs with their lower part there, ascending.
    lowers: Vec<Vec<usize>>,
}

impl Columns {
    fn new(jogs: &[Jog], moving: &[usize]) -> Self {
        let mut ids: HashMap<i32, usize> = HashMap::new();
        let mut c = Columns {
            lower: Vec::with_capacity(moving.len()),
            upper: Vec::with_capacity(moving.len()),
            uppers: Vec::new(),
            lowers: Vec::new(),
        };
        let mut id = |x: i32, c: &mut Columns| {
            let next = ids.len();
            let id = *ids.entry(x).or_insert(next);
            if id == c.uppers.len() {
                c.uppers.push(0);
                c.lowers.push(Vec::new());
            }
            id
        };
        for (a, &i) in moving.iter().enumerate() {
            let j = jogs[i];
            let top = id(j.top, &mut c);
            let bottom = id(j.bottom, &mut c);
            if j.flat {
                c.lower.push(None);
                c.upper.push([Some(top), Some(bottom)]);
            } else {
                c.lower.push(Some(bottom));
                c.upper.push([Some(top), None]);
                if let Some(l) = c.lowers.get_mut(bottom) {
                    l.push(a);
                }
            }
            for col in [Some(top), j.flat.then_some(bottom)].into_iter().flatten() {
                if let Some(n) = c.uppers.get_mut(col) {
                    *n += 1;
                }
            }
        }
        c
    }

    /// The order [`topological`] gives `same_column`: the lowest index with no jog left that
    /// must turn before it; on a cycle, the jog with the fewest such jogs left, then the
    /// lowest index. A jog's count is its lower part's column's count of jogs left with an
    /// upper part there.
    fn order(&self) -> Vec<usize> {
        let m = self.lower.len();
        let mut waiting = self.uppers.clone();
        let mut done = vec![false; m];
        // Per column, where its first jog not yet ordered may be in `lowers`.
        let mut first = vec![0; self.lowers.len()];
        let lowest = |c: usize, first: &mut [usize], done: &[bool]| -> Option<usize> {
            let (list, at) = (self.lowers.get(c)?, first.get_mut(c)?);
            while list.get(*at).is_some_and(|&b| done[b]) {
                *at += 1;
            }
            list.get(*at).copied()
        };
        let count = |b: usize, waiting: &[usize]| {
            self.lower[b].map_or(0, |c| waiting.get(c).copied().unwrap_or(0))
        };
        let mut ready: BinaryHeap<Reverse<usize>> = (0..m)
            .filter(|&b| count(b, &waiting) == 0)
            .map(Reverse)
            .collect();
        // On a cycle, columns by (count, lowest jog left); entries go stale as either changes.
        let mut cyclic: Option<BinaryHeap<Reverse<(usize, usize, usize)>>> = None;
        let mut order = Vec::with_capacity(m);
        while order.len() < m {
            let next = match ready.pop() {
                Some(Reverse(b)) => b,
                None => {
                    let heap = cyclic.get_or_insert_with(|| {
                        (0..self.lowers.len())
                            .filter_map(|c| {
                                let b = lowest(c, &mut first, &done)?;
                                Some(Reverse((waiting[c], b, c)))
                            })
                            .collect()
                    });
                    let mut next = None;
                    while let Some(Reverse((w, b, c))) = heap.pop() {
                        if w == waiting[c] && lowest(c, &mut first, &done) == Some(b) {
                            next = Some(b);
                            break;
                        }
                    }
                    match next {
                        Some(b) => b,
                        None => break,
                    }
                }
            };
            done[next] = true;
            order.push(next);
            let mut touched = [self.lower[next], None, None];
            for (k, col) in self.upper[next].iter().flatten().enumerate() {
                let c = *col;
                waiting[c] -= 1;
                if waiting[c] == 0 {
                    for &b in &self.lowers[c] {
                        if !done[b] {
                            ready.push(Reverse(b));
                        }
                    }
                } else {
                    touched[k + 1] = Some(c);
                }
            }
            if let Some(heap) = &mut cyclic {
                for c in touched.into_iter().flatten() {
                    if waiting[c] > 0
                        && let Some(b) = lowest(c, &mut first, &done)
                    {
                        heap.push(Reverse((waiting[c], b, c)));
                    }
                }
            }
        }
        order
    }
}

/// The most moving jogs in one gap for which every pair is checked for crossings; past it only
/// shared columns order the tracks ([`Columns`]), so a gap costs time near linear in its jogs.
const PREFER_LIMIT: usize = 1_000;

/// The most taken tracks a jog tries before it opens a new track. Below it the assignment is
/// first fit; it bounds the work per jog in a gap crowded with overlapping routes.
const PROBE_LIMIT: usize = 64;

/// One track's jogs as disjoint ranges `lo -> hi`, and their extent.
struct Track {
    lo: i32,
    hi: i32,
    ranges: BTreeMap<i32, i32>,
}

impl Default for Track {
    fn default() -> Self {
        Track {
            lo: i32::MAX,
            hi: i32::MIN,
            ranges: BTreeMap::new(),
        }
    }
}

impl Track {
    /// Whether a jog on the track shares a cross position with `lo..=hi`.
    fn overlaps(&self, lo: i32, hi: i32) -> bool {
        self.lo <= hi
            && lo <= self.hi
            // One range is the extent. The ranges are disjoint, so the last one starting at or
            // before `hi` reaches furthest.
            && (self.ranges.len() == 1
                || self
                .ranges
                .range(..=hi)
                .next_back()
                .is_some_and(|(_, &end)| end >= lo))
    }

    fn insert(&mut self, lo: i32, hi: i32) {
        self.lo = self.lo.min(lo);
        self.hi = self.hi.max(hi);
        self.ranges.insert(lo, hi);
    }
}

/// For each moving jog, the ones that must take a higher track: those whose lower part shares
/// a column with one of its upper parts. A flat jog has two upper parts and no lower part.
fn same_column(jogs: &[Jog], moving: &[usize]) -> Vec<Vec<usize>> {
    let mut by_bottom: HashMap<i32, Vec<usize>> = HashMap::new();
    for (b, &i) in moving.iter().enumerate() {
        if !jogs[i].flat {
            by_bottom.entry(jogs[i].bottom).or_default().push(b);
        }
    }
    let below = |x: i32| by_bottom.get(&x).into_iter().flatten().copied();
    moving
        .iter()
        .map(|&i| {
            let j = jogs[i];
            let mut next: Vec<usize> = below(j.top).collect();
            if j.flat {
                next.extend(below(j.bottom));
            }
            next
        })
        .collect()
}

/// [`same_column`], plus a jog turning before another when its upper part is within `near` of
/// the other's lower part, or when it would cross the other's cross-axis part, unless the other
/// must already come first.
fn preferred(jogs: &[Jog], moving: &[usize], near: i32) -> Vec<Vec<usize>> {
    let m = moving.len();
    let mut before = vec![vec![false; m]; m];
    for (a, next) in same_column(jogs, moving).into_iter().enumerate() {
        for b in next {
            before[a][b] = true;
        }
    }
    if near > 0 {
        for a in 0..m {
            for b in 0..m {
                let (ja, jb) = (jogs[moving[a]], jogs[moving[b]]);
                let beside = |x: i32| (x - jb.bottom).abs() <= near;
                let prefer = a != b && !jb.flat && (beside(ja.top) || ja.flat && beside(ja.bottom));
                if prefer && !before[b][a] {
                    before[a][b] = true;
                }
            }
        }
    }
    for a in 0..m {
        for b in 0..m {
            let (ja, jb) = (jogs[moving[a]], jogs[moving[b]]);
            let prefer = a != b
                && !ja.flat
                && !jb.flat
                && (jb.strictly_inside(ja.top) || ja.strictly_inside(jb.bottom))
                && !(ja.strictly_inside(jb.top) || jb.strictly_inside(ja.bottom));
            if prefer && !before[b][a] {
                before[a][b] = true;
            }
        }
    }
    before
        .iter()
        .map(|row| (0..m).filter(|&b| row[b]).collect())
        .collect()
}

/// A topological order of the relation `after` (with `before`, its inverse), taking the lowest
/// index first; on a cycle, the remaining node with the fewest remaining predecessors goes next.
fn topological(after: &[Vec<usize>], before: &[Vec<usize>]) -> Vec<usize> {
    let m = after.len();
    let mut waiting: Vec<usize> = before.iter().map(Vec::len).collect();
    let mut done = vec![false; m];
    // Nodes with no predecessors left, lowest index first.
    let mut ready: BinaryHeap<Reverse<usize>> =
        (0..m).filter(|&b| waiting[b] == 0).map(Reverse).collect();
    // On a cycle, the remaining nodes by fewest predecessors left, built at the first cycle so
    // acyclic relations never pay for it. Entries go stale as counts drop; a node's current
    // entry is the one matching its count.
    let mut cyclic: Option<BinaryHeap<Reverse<(usize, usize)>>> = None;
    let mut order = Vec::with_capacity(m);
    while order.len() < m {
        let next = match ready.pop() {
            Some(Reverse(b)) => b,
            None => {
                let heap = cyclic.get_or_insert_with(|| {
                    (0..m)
                        .filter(|&b| !done[b])
                        .map(|b| Reverse((waiting[b], b)))
                        .collect()
                });
                let mut next = None;
                while let Some(Reverse((w, b))) = heap.pop() {
                    if !done[b] && w == waiting[b] {
                        next = Some(b);
                        break;
                    }
                }
                match next {
                    Some(b) => b,
                    None => break,
                }
            }
        };
        done[next] = true;
        order.push(next);
        for &b in &after[next] {
            if !done[b] {
                waiting[b] -= 1;
                if waiting[b] == 0 {
                    ready.push(Reverse(b));
                } else if let Some(heap) = &mut cyclic {
                    heap.push(Reverse((waiting[b], b)));
                }
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jog(top: i32, bottom: i32) -> Jog {
        Jog {
            top,
            bottom,
            flat: false,
        }
    }

    #[test]
    fn flat_jogs_turn_above_lower_parts_in_their_columns() {
        let flat = Jog {
            top: 0,
            bottom: 6,
            flat: true,
        };
        // Jog 1 comes down in the flat jog's second column, so the flat jog turns first.
        let (t, _) = tracks(&[jog(9, 6), flat], 0);
        assert!(t[1] < t[0], "{t:?}");
        let (t, _) = tracks(&[jog(3, 0), flat], 0);
        assert!(t[1] < t[0], "{t:?}");
    }

    #[test]
    fn straight_jogs_need_no_track() {
        assert_eq!(tracks(&[jog(3, 3)], 0), (vec![None], 0));
        assert_eq!(tracks(&[], 0), (vec![], 0));
    }

    #[test]
    fn disjoint_jogs_share_a_track() {
        assert_eq!(
            tracks(&[jog(0, 4), jog(6, 9)], 0),
            (vec![Some(0), Some(0)], 1)
        );
    }

    #[test]
    fn close_columns_turn_in_order() {
        // The second jog leaves the top beside where the first one reaches the bottom.
        let jogs = [jog(30, 10), jog(12, 24)];
        assert_eq!(tracks(&jogs, 0).0, [Some(0), Some(1)]);
        assert_eq!(tracks(&jogs, 5).0, [Some(1), Some(0)]);
    }

    #[test]
    fn overlapping_jogs_get_separate_tracks() {
        let (t, n) = tracks(&[jog(0, 6), jog(4, 9)], 0);
        assert_eq!(n, 2);
        assert_ne!(t[0], t[1]);
    }

    #[test]
    fn shared_column_turns_first() {
        // Jog 1 ends where jog 0 starts, so jog 0 must turn above it.
        let (t, _) = tracks(&[jog(5, 0), jog(9, 5)], 0);
        assert!(t[0] < t[1]);
        let (t, _) = tracks(&[jog(9, 5), jog(5, 0)], 0);
        assert!(t[1] < t[0]);
    }

    #[test]
    fn avoids_crossing_a_stub() {
        // Both go right: jog 1 starts inside jog 0's span, so it turns first.
        let (t, _) = tracks(&[jog(0, 4), jog(2, 8)], 0);
        assert!(t[1] < t[0]);
        // Both go left: jog 0 starts inside jog 1's span, so it turns first.
        let (t, _) = tracks(&[jog(4, 0), jog(8, 2)], 0);
        assert!(t[0] < t[1]);
        // Jogs that must cross get no preference.
        let (t, _) = tracks(&[jog(4, 2), jog(0, 8)], 0);
        assert_eq!(t, [Some(0), Some(1)]);
    }

    /// The order matches taking the remaining node with the fewest remaining predecessors, then
    /// the lowest index, on relations with and without cycles.
    #[test]
    fn topological_takes_fewest_waiting_then_lowest() {
        let reference = |after: &[Vec<usize>], before: &[Vec<usize>]| {
            let mut waiting: Vec<usize> = before.iter().map(Vec::len).collect();
            let mut queue: std::collections::BTreeSet<(usize, usize)> =
                (0..after.len()).map(|b| (waiting[b], b)).collect();
            let mut order = Vec::new();
            while let Some((_, next)) = queue.pop_first() {
                order.push(next);
                for &b in &after[next] {
                    if queue.remove(&(waiting[b], b)) {
                        waiting[b] -= 1;
                        queue.insert((waiting[b], b));
                    }
                }
            }
            order
        };
        let mut seed = 11u64;
        let mut next = |m: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % m) as usize
        };
        for _ in 0..500 {
            let m = next(12) + 1;
            let edges = next(3 * m as u64);
            let mut after = vec![Vec::new(); m];
            let mut before = vec![Vec::new(); m];
            for _ in 0..edges {
                let (a, b) = (next(m as u64), next(m as u64));
                if a != b && !after[a].contains(&b) {
                    after[a].push(b);
                    before[b].push(a);
                }
            }
            assert_eq!(
                topological(&after, &before),
                reference(&after, &before),
                "{after:?}"
            );
        }
    }

    /// Checks that every moving jog has a track and no two jogs on one track share a cross
    /// position.
    fn check_tracks(jogs: &[Jog], t: &[Option<usize>], n: usize) {
        let mut on: Vec<Vec<Jog>> = vec![Vec::new(); n];
        for (j, t) in jogs.iter().zip(t) {
            match t {
                Some(t) => on[*t].push(*j),
                None => assert_eq!(j.top, j.bottom),
            }
        }
        for row in &mut on {
            row.sort_by_key(|j| j.lo());
            for w in row.windows(2) {
                assert!(w[0].hi() < w[1].lo(), "{w:?}");
            }
        }
    }

    /// Small gaps, where no jog tries `PROBE_LIMIT` tracks, get the plain first-fit tracks, in
    /// the order of the pairwise relation; by column, as from the pairs of `same_column`.
    #[test]
    fn small_gaps_match_first_fit() {
        let first_fit = |jogs: &[Jog], prefer: bool| {
            let moving: Vec<usize> = (0..jogs.len())
                .filter(|&i| jogs[i].top != jogs[i].bottom)
                .collect();
            let after = if prefer {
                preferred(jogs, &moving, 0)
            } else {
                same_column(jogs, &moving)
            };
            let mut before: Vec<Vec<usize>> = vec![Vec::new(); moving.len()];
            for (a, next) in after.iter().enumerate() {
                for &b in next {
                    before[b].push(a);
                }
            }
            let mut rows: Vec<Vec<Jog>> = Vec::new();
            let mut assigned = vec![None; moving.len()];
            let mut track = vec![None; jogs.len()];
            for a in topological(&after, &before) {
                let j = jogs[moving[a]];
                let mut t = before[a]
                    .iter()
                    .filter_map(|&p| assigned[p])
                    .map(|t: usize| t + 1)
                    .max()
                    .unwrap_or(0);
                while rows
                    .get(t)
                    .is_some_and(|r| r.iter().any(|o| o.hi() >= j.lo() && j.hi() >= o.lo()))
                {
                    t += 1;
                }
                if rows.len() <= t {
                    rows.resize(t + 1, Vec::new());
                }
                rows[t].push(j);
                assigned[a] = Some(t);
                track[moving[a]] = Some(t);
            }
            (track, rows.len())
        };
        let mut seed = 7u64;
        let mut next = |m: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % m) as i32
        };
        for _ in 0..2_000 {
            let m = next(60) + 1;
            let width = next(40) as u64 + 2;
            let jogs: Vec<Jog> = (0..m)
                .map(|_| Jog {
                    top: next(width),
                    bottom: next(width),
                    flat: next(8) == 0,
                })
                .collect();
            let (t, n) = tracks(&jogs, 0);
            check_tracks(&jogs, &t, n);
            assert_eq!((t, n), first_fit(&jogs, true), "{jogs:?}");
            let (t, n) = assign(&jogs, false, 0);
            check_tracks(&jogs, &t, n);
            assert_eq!((t, n), first_fit(&jogs, false), "{jogs:?}");
        }
    }

    /// A star (every route from one node) and a product of two ranks (every node of one rank to
    /// every node of the next) put tens of thousands of overlapping routes in one gap.
    #[test]
    fn crowded_gaps_take_near_linear_time() {
        let start = cpu_time::ThreadTime::now();
        let star: Vec<Jog> = (0..20_000)
            .map(|i| jog(100_000, i * 10))
            .chain((0..20_000).map(|i| jog(i, 300_000 + i * 7)))
            .collect();
        let (t, n) = tracks(&star, 0);
        check_tracks(&star, &t, n);
        // First fit: every route from the hub overlaps every other.
        assert!(n >= 20_000, "{n}");
        // Once with a port per route, once with the routes of a node sharing its column, which
        // puts every route between a pair of columns in a cycle.
        for spread in [3, 0] {
            let product: Vec<Jog> = (0..200)
                .flat_map(|a| {
                    (0..200).map(move |b| jog(a * 1_000 + b * spread, b * 1_000 + a * spread))
                })
                .collect();
            let (t, n) = tracks(&product, 0);
            check_tracks(&product, &t, n);
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn swapped_columns_still_get_tracks() {
        // A cycle of hard constraints: one overlap is unavoidable.
        let (t, n) = tracks(&[jog(0, 5), jog(5, 0)], 0);
        assert_eq!(n, 2);
        assert!(t[0].is_some() && t[1].is_some());
    }
}
