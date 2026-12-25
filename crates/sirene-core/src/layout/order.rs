//! Ordering items within ranks to reduce crossings (LAYOUT-5).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

const SWEEPS: usize = 12;
/// The most times the elements of every layer are tried in each other's place after a sweep.
const SWAPS: usize = 4;
/// The most segments of a graph that is ordered again from other starting orders.
const RETRY_LIMIT: usize = 2_000;
/// How many places along an element's side a segment's end is told apart by.
pub(super) const PORTS: usize = 32;

/// A segment as one of its elements sees it: the element at the other end, and the places of
/// both ends.
#[derive(Debug, Clone, Copy)]
struct Link {
    to: usize,
    here: usize,
    there: usize,
}

/// What the order of a layer has to keep.
struct Rules<'a> {
    /// Per layer, the groups whose elements stay in the group's order.
    groups: Vec<Vec<&'a [usize]>>,
    /// The groups each element is in, in order.
    groups_of: Vec<Vec<usize>>,
    /// Two elements of a layer each, the first of which stays before the second.
    pairs: HashSet<(usize, usize)>,
    /// The elements that stay after each one.
    after: Vec<Vec<usize>>,
    /// Per layer, the elements in `pairs`.
    paired: Vec<Vec<usize>>,
}

impl<'a> Rules<'a> {
    fn new(
        layers: &[Vec<usize>],
        elements: usize,
        fixed: &'a [Vec<usize>],
        before: &[(usize, usize)],
    ) -> Self {
        let mut layer_of = vec![0usize; elements];
        for (l, layer) in layers.iter().enumerate() {
            for &e in layer {
                layer_of[e] = l;
            }
        }
        let mut groups = vec![Vec::new(); layers.len()];
        let mut groups_of = vec![Vec::new(); elements];
        for (i, g) in fixed.iter().enumerate().filter(|(_, g)| g.len() > 1) {
            groups[layer_of[g[0]]].push(g.as_slice());
            for &e in g {
                groups_of[e].push(i);
            }
        }
        let pairs: HashSet<(usize, usize)> = before.iter().copied().collect();
        let mut after = vec![Vec::new(); elements];
        let mut paired = vec![Vec::new(); layers.len()];
        let mut seen = vec![false; elements];
        for &(u, v) in before {
            after[u].push(v);
            for e in [u, v] {
                if !std::mem::replace(&mut seen[e], true) {
                    paired[layer_of[e]].push(e);
                }
            }
        }
        Rules {
            groups,
            groups_of,
            pairs,
            after,
            paired,
        }
    }

    /// Puts the elements of layer `l` in an order that keeps the rules, in the slots they hold.
    fn keep(&self, l: usize, layer: &mut [usize], pos: &mut [usize]) {
        keep(layer, &self.groups[l], pos);
        self.keep_pairs(l, layer, pos);
    }

    /// Puts each element of `paired` after those that stay before it, and otherwise in the order
    /// they have.
    fn keep_pairs(&self, l: usize, layer: &mut [usize], pos: &mut [usize]) {
        let paired = &self.paired[l];
        let kept = |&e: &usize| self.after[e].iter().all(|&v| pos[e] < pos[v]);
        if paired.iter().all(kept) {
            return;
        }
        let mut slots: Vec<usize> = paired.iter().map(|&e| pos[e]).collect();
        slots.sort_unstable();
        // How many elements each slot's one still waits for.
        let mut waits = vec![0usize; layer.len()];
        for &e in paired {
            for &v in &self.after[e] {
                waits[pos[v]] += 1;
            }
        }
        let mut ready: BinaryHeap<Reverse<usize>> = slots
            .iter()
            .filter(|&&slot| waits[slot] == 0)
            .map(|&slot| Reverse(slot))
            .collect();
        let mut order = Vec::with_capacity(slots.len());
        while let Some(Reverse(slot)) = ready.pop() {
            let e = layer[slot];
            order.push(e);
            for &v in &self.after[e] {
                waits[pos[v]] -= 1;
                if waits[pos[v]] == 0 {
                    ready.push(Reverse(pos[v]));
                }
            }
        }
        for (&slot, &e) in slots.iter().zip(&order) {
            layer[slot] = e;
            pos[e] = slot;
        }
    }

    /// Whether neighbors `a` and `b`, in this order, are to stay in it.
    fn bound(&self, a: usize, b: usize) -> bool {
        if self.pairs.contains(&(a, b)) {
            return true;
        }
        let (mut few, mut many) = (&self.groups_of[a], &self.groups_of[b]);
        if few.len() > many.len() {
            (few, many) = (many, few);
        }
        few.iter().any(|g| many.binary_search(g).is_ok())
    }

    /// How many elements are between the two of each pair, whose edge runs past them.
    fn passed(&self, pos: &[usize]) -> usize {
        self.pairs
            .iter()
            .map(|&(u, v)| pos[u].abs_diff(pos[v]).saturating_sub(1))
            .sum()
    }
}

/// Reorders `layers` (element ids per layer) in place. `segments` connect an element to one in
/// the next layer, as `(upper, lower)`, and `ports` are where each one's ends sit on their
/// elements, below [`PORTS`]; no `ports` puts them all in one place. `elements` is the number of
/// element ids. The elements of each `fixed` group, all in one layer, stay in the group's order,
/// and the first element of each pair of `before`, two of one layer, before the second. The pairs
/// have no cycle.
pub(super) fn order(
    layers: &mut [Vec<usize>],
    segments: &[(usize, usize)],
    ports: &[(usize, usize)],
    elements: usize,
    fixed: &[Vec<usize>],
    before: &[(usize, usize)],
) {
    let scale = if ports.is_empty() { 1 } else { PORTS };
    let mut up = vec![Vec::new(); elements];
    let mut down = vec![Vec::new(); elements];
    for (i, &(u, v)) in segments.iter().enumerate() {
        let (upper, lower) = ports.get(i).copied().unwrap_or_default();
        down[u].push(Link {
            to: v,
            here: upper,
            there: lower,
        });
        up[v].push(Link {
            to: u,
            here: lower,
            there: upper,
        });
    }
    let mut pos = vec![0usize; elements];
    index(layers, &mut pos);
    let rules = Rules::new(layers, elements, fixed, before);
    for (l, layer) in layers.iter_mut().enumerate() {
        rules.keep(l, layer, &mut pos);
    }
    let mut best = layers.to_vec();
    let mut best_crossings = crossings(layers, &down, &pos, scale) + rules.passed(&pos);
    // From the order given, then from the bottom up, then from the reverse of the order given:
    // the sweeps can settle on an order with crossings another start avoids.
    let starts = if segments.len() > RETRY_LIMIT { 1 } else { 3 };
    let given = best.clone();
    for (start, sweep) in (0..starts).flat_map(|start| (0..SWEEPS).map(move |s| (start, s))) {
        if best_crossings == 0 {
            break;
        }
        if start > 0 && sweep == 0 {
            layers.clone_from_slice(&given);
            if start == 2 {
                layers.iter_mut().for_each(|layer| layer.reverse());
            }
            index(layers, &mut pos);
            for (l, layer) in layers.iter_mut().enumerate() {
                rules.keep(l, layer, &mut pos);
            }
        }
        if (sweep + usize::from(start == 1)) % 2 == 0 {
            for (l, layer) in layers.iter_mut().enumerate().skip(1) {
                reorder(layer, &up, &mut pos, scale);
                rules.keep(l, layer, &mut pos);
            }
        } else {
            for (l, layer) in layers.iter_mut().enumerate().rev().skip(1) {
                reorder(layer, &down, &mut pos, scale);
                rules.keep(l, layer, &mut pos);
            }
        }
        // Trying neighbors that cross as much either way in each other's place gets out of
        // orders no single swap improves.
        let ties = start > 0 && sweep % 4 >= 2;
        for _ in 0..SWAPS {
            let mut swapped = false;
            for layer in layers.iter_mut() {
                let links = [&mut up, &mut down].map(|l| l.as_mut_slice());
                swapped |= swap_neighbors(layer, &rules, links, &mut pos, scale, ties);
            }
            if !swapped {
                break;
            }
        }
        let c = crossings(layers, &down, &pos, scale) + rules.passed(&pos);
        if c < best_crossings {
            best_crossings = c;
            best = layers.to_vec();
        }
    }
    layers.clone_from_slice(&best);
}

/// Swaps each two neighbors of `layer` whose segments cross each other less the other way
/// round (or as much, with `ties`), except two that `rules` keep in order. Returns whether any
/// were swapped.
fn swap_neighbors(
    layer: &mut [usize],
    rules: &Rules,
    [up, down]: [&mut [Vec<Link>]; 2],
    pos: &mut [usize],
    scale: usize,
    ties: bool,
) -> bool {
    for &e in layer.iter() {
        for links in [&mut up[e], &mut down[e]] {
            links.sort_unstable_by_key(|l| pos[l.to] * scale + l.there);
        }
    }
    let mut swapped = false;
    for i in 1..layer.len() {
        let (a, b) = (layer[i - 1], layer[i]);
        let (mut now, mut then) = (0, 0);
        for links in [&*up, &*down] {
            now += inversions(&links[a], &links[b], pos, scale);
            then += inversions(&links[b], &links[a], pos, scale);
        }
        if (then < now || (ties && then == now)) && !rules.bound(a, b) {
            layer.swap(i - 1, i);
            (pos[a], pos[b]) = (i, i - 1);
            swapped = true;
        }
    }
    swapped
}

/// How many segments of `right` cross ones of `left` on one side of the two elements, `left`'s
/// being first. Both are in the order of their other ends.
fn inversions(left: &[Link], right: &[Link], pos: &[usize], scale: usize) -> usize {
    let at = |l: &Link| pos[l.to] * scale + l.there;
    let mut passed = 0;
    let mut total = 0;
    for l in left {
        while passed < right.len() && at(&right[passed]) < at(l) {
            passed += 1;
        }
        total += passed;
    }
    total
}

fn index(layers: &[Vec<usize>], pos: &mut [usize]) {
    for layer in layers {
        for (i, &e) in layer.iter().enumerate() {
            pos[e] = i;
        }
    }
}

/// Puts each group's elements, in the group's order, into the slots they hold in `layer`.
fn keep(layer: &mut [usize], groups: &[&[usize]], pos: &mut [usize]) {
    for g in groups {
        let mut slots: Vec<usize> = g.iter().map(|&e| pos[e]).collect();
        slots.sort_unstable();
        for (&slot, &e) in slots.iter().zip(g.iter()) {
            layer[slot] = e;
            pos[e] = slot;
        }
    }
}

/// Sorts a layer by the mean position of each element's neighbors. Elements without neighbors
/// keep their slot.
fn reorder(layer: &mut [usize], adj: &[Vec<Link>], pos: &mut [usize], scale: usize) {
    let mut movable: Vec<(f64, usize, usize)> = layer
        .iter()
        .enumerate()
        .filter(|(_, e)| !adj[**e].is_empty())
        .map(|(i, &e)| {
            let sum: usize = adj[e].iter().map(|l| pos[l.to] * scale + l.there).sum();
            (sum as f64 / adj[e].len() as f64, i, e)
        })
        .collect();
    movable.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let next = movable.into_iter();
    for (slot, (_, _, element)) in layer
        .iter_mut()
        .filter(|slot| !adj[**slot].is_empty())
        .zip(next)
    {
        *slot = element;
    }
    for (i, &e) in layer.iter().enumerate() {
        pos[e] = i;
    }
}

/// Number of segment crossings between consecutive layers: pairs of segments whose upper ends
/// and lower ends are in opposite orders, counted with a Fenwick tree over lower positions.
fn crossings(layers: &[Vec<usize>], down: &[Vec<Link>], pos: &[usize], scale: usize) -> usize {
    let mut total = 0;
    for layer in layers {
        let mut pairs: Vec<(usize, usize)> = layer
            .iter()
            .flat_map(|&u| down[u].iter().map(move |l| (u, l)))
            .map(|(u, l)| (pos[u] * scale + l.here, pos[l.to] * scale + l.there))
            .collect();
        pairs.sort_unstable();
        let size = pairs.iter().map(|p| p.1 + 1).max().unwrap_or(0);
        // tree[i]: how many inserted segments have their lower end in a range ending at i.
        let mut tree = vec![0usize; size + 1];
        let mut inserted = 0;
        let mut i = 0;
        while i < pairs.len() {
            // Segments with the same upper end never cross each other: count the group against
            // the segments before it, then insert it.
            let group = pairs[i..].iter().take_while(|p| p.0 == pairs[i].0).count();
            for &(_, lower) in &pairs[i..i + group] {
                let mut at_most = 0;
                let mut k = lower + 1;
                while k > 0 {
                    at_most += tree[k];
                    k &= k - 1;
                }
                total += inserted - at_most;
            }
            for &(_, lower) in &pairs[i..i + group] {
                let mut k = lower + 1;
                while k <= size {
                    tree[k] += 1;
                    k += k & k.wrapping_neg();
                }
            }
            inserted += group;
            i += group;
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untangles_a_cross() {
        // 0 1 / 2 3 with 0->3 and 1->2.
        let mut layers = vec![vec![0, 1], vec![2, 3]];
        order(&mut layers, &[(0, 3), (1, 2)], &[], 4, &[], &[]);
        assert_eq!(layers, [vec![0, 1], vec![3, 2]]);
    }

    #[test]
    fn fixed_groups_keep_their_order() {
        // As above, but 2 must stay left of 3, so the top layer turns instead.
        let mut layers = vec![vec![0, 1], vec![2, 3]];
        order(&mut layers, &[(0, 3), (1, 2)], &[], 4, &[vec![2, 3]], &[]);
        assert_eq!(layers, [vec![1, 0], vec![2, 3]]);
        // A group out of order to begin with is put in order.
        let mut layers = vec![vec![0, 1, 2], vec![3, 4, 5]];
        order(&mut layers, &[], &[], 6, &[vec![5, 3]], &[]);
        assert_eq!(layers, [vec![0, 1, 2], vec![5, 4, 3]]);
    }

    #[test]
    fn pairs_keep_their_order() {
        // 3 stays before 2, though that crosses the segments, so the top layer turns.
        let mut layers = vec![vec![0, 1], vec![2, 3]];
        order(&mut layers, &[(0, 2), (1, 3)], &[], 4, &[], &[(3, 2)]);
        assert_eq!(layers, [vec![1, 0], vec![3, 2]]);
        // Pairs that share an element: each is after all that stay before it, and one in no
        // pair does not stay between them.
        let mut layers = vec![vec![4, 3, 2, 1, 0]];
        let pairs = [(0, 1), (1, 2), (0, 4)];
        order(&mut layers, &[], &[], 5, &[], &pairs);
        assert_eq!(layers, [vec![0, 4, 1, 2, 3]]);
    }

    #[test]
    fn keeps_order_without_crossings() {
        let mut layers = vec![vec![0, 1], vec![2, 3]];
        order(&mut layers, &[(0, 2), (1, 3)], &[], 4, &[], &[]);
        assert_eq!(layers, [vec![0, 1], vec![2, 3]]);
    }

    #[test]
    fn unconnected_elements_keep_their_slot() {
        // 4 has no neighbors and stays in the middle.
        let mut layers = vec![vec![0, 1], vec![2, 4, 3]];
        order(&mut layers, &[(0, 3), (1, 2)], &[], 5, &[], &[]);
        assert_eq!(layers[1][1], 4);
        assert_eq!(layers, [vec![0, 1], vec![3, 4, 2]]);
    }

    /// The count matches the pairwise definition on layers with shared ends.
    #[test]
    fn counts_crossings() {
        let slow = |segments: &[(usize, usize)]| {
            let mut n = 0;
            for (i, a) in segments.iter().enumerate() {
                for b in &segments[i + 1..] {
                    n += usize::from((a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1));
                }
            }
            n
        };
        let mut seed = 7u64;
        for _ in 0..200 {
            let mut next = |m: u64| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((seed >> 33) % m) as usize
            };
            let (top, bottom) = (next(6) + 1, next(6) + 1);
            let count = next(12);
            let mut down = vec![Vec::new(); top + bottom];
            let mut segments = Vec::new();
            for _ in 0..count {
                let (u, v) = (next(top as u64), next(bottom as u64));
                down[u].push(Link {
                    to: top + v,
                    here: 0,
                    there: 0,
                });
                segments.push((u, v));
            }
            let pos: Vec<usize> = (0..top).chain(0..bottom).collect();
            let layers = [(0..top).collect(), (top..top + bottom).collect()];
            assert_eq!(
                crossings(&layers, &down, &pos, 1),
                slow(&segments),
                "{segments:?}"
            );
        }
    }

    /// Two segments of one element cross when their ends on it are in the other order.
    #[test]
    fn ends_on_one_element_can_cross() {
        let mut layers = vec![vec![0], vec![1, 2]];
        let segments = [(0, 1), (0, 2)];
        order(&mut layers, &segments, &[(31, 16), (0, 16)], 3, &[], &[]);
        assert_eq!(layers, [vec![0], vec![2, 1]]);
        order(&mut layers, &segments, &[(0, 16), (31, 16)], 3, &[], &[]);
        assert_eq!(layers, [vec![0], vec![1, 2]]);
    }

    /// Every order of `items`.
    fn orders(items: &[usize]) -> Vec<Vec<usize>> {
        if items.is_empty() {
            return vec![Vec::new()];
        }
        let mut out = Vec::new();
        for i in 0..items.len() {
            let mut rest = items.to_vec();
            let first = rest.remove(i);
            for mut o in orders(&rest) {
                o.insert(0, first);
                out.push(o);
            }
        }
        out
    }

    /// Nearly every small graph gets as few crossings as any order of its layers has.
    #[test]
    fn small_graphs_are_ordered_best() {
        let mut seed = 11u64;
        let mut missed = 0;
        for _ in 0..200 {
            let mut next = |m: u64| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((seed >> 33) % m) as usize
            };
            let given: Vec<Vec<usize>> = (0..3).map(|l| (l * 4..l * 4 + 4).collect()).collect();
            let segments: Vec<(usize, usize)> = (0..10)
                .map(|_| {
                    let l = next(2);
                    (l * 4 + next(4), l * 4 + 4 + next(4))
                })
                .collect();
            let mut down = vec![Vec::new(); 12];
            for &(u, v) in &segments {
                down[u].push(Link {
                    to: v,
                    here: 0,
                    there: 0,
                });
            }
            let count = |layers: &[Vec<usize>]| {
                let mut pos = vec![0; 12];
                index(layers, &mut pos);
                crossings(layers, &down, &pos, 1)
            };
            let all: Vec<_> = given.iter().map(|l| orders(l)).collect();
            let mut best = usize::MAX;
            for a in &all[0] {
                for b in &all[1] {
                    for c in &all[2] {
                        best = best.min(count(&[a.clone(), b.clone(), c.clone()]));
                    }
                }
            }
            let mut layers = given;
            order(&mut layers, &segments, &[], 12, &[], &[]);
            missed += usize::from(count(&layers) > best);
        }
        assert!(missed <= 10, "{missed} of 200 have needless crossings");
    }

    #[test]
    fn upward_sweep_reorders_top_layer() {
        // Reordering the lower layer cannot remove the crossing; reordering the top one can.
        let mut layers = vec![vec![0, 1, 2], vec![3, 4]];
        order(&mut layers, &[(0, 4), (1, 3), (2, 4)], &[], 5, &[], &[]);
        assert_eq!(layers, [vec![1, 0, 2], vec![3, 4]]);
    }
}
