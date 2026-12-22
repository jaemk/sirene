//! Ordering items within ranks to reduce crossings (LAYOUT-5).

const SWEEPS: usize = 12;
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

/// Reorders `layers` (element ids per layer) in place. `segments` connect an element to one in
/// the next layer, as `(upper, lower)`, and `ports` are where each one's ends sit on their
/// elements, below [`PORTS`]; no `ports` puts them all in one place. `elements` is the number of
/// element ids. The elements of each `fixed` group, all in one layer, stay in the group's order.
pub(super) fn order(
    layers: &mut [Vec<usize>],
    segments: &[(usize, usize)],
    ports: &[(usize, usize)],
    elements: usize,
    fixed: &[Vec<usize>],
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
    let mut layer_of = vec![0usize; elements];
    for (l, layer) in layers.iter().enumerate() {
        for &e in layer {
            layer_of[e] = l;
        }
    }
    let mut groups = vec![Vec::new(); layers.len()];
    for g in fixed.iter().filter(|g| g.len() > 1) {
        groups[layer_of[g[0]]].push(g.as_slice());
    }
    for (layer, groups) in layers.iter_mut().zip(&groups) {
        keep(layer, groups, &mut pos);
    }
    let mut best = layers.to_vec();
    let mut best_crossings = crossings(layers, &down, &pos, scale);
    for sweep in 0..SWEEPS {
        if best_crossings == 0 {
            break;
        }
        if sweep % 2 == 0 {
            for (layer, groups) in layers.iter_mut().zip(&groups).skip(1) {
                reorder(layer, &up, &mut pos, scale);
                keep(layer, groups, &mut pos);
            }
        } else {
            for (layer, groups) in layers.iter_mut().zip(&groups).rev().skip(1) {
                reorder(layer, &down, &mut pos, scale);
                keep(layer, groups, &mut pos);
            }
        }
        let c = crossings(layers, &down, &pos, scale);
        if c < best_crossings {
            best_crossings = c;
            best = layers.to_vec();
        }
    }
    layers.clone_from_slice(&best);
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
        order(&mut layers, &[(0, 3), (1, 2)], &[], 4, &[]);
        assert_eq!(layers, [vec![0, 1], vec![3, 2]]);
    }

    #[test]
    fn fixed_groups_keep_their_order() {
        // As above, but 2 must stay left of 3, so the top layer turns instead.
        let mut layers = vec![vec![0, 1], vec![2, 3]];
        order(&mut layers, &[(0, 3), (1, 2)], &[], 4, &[vec![2, 3]]);
        assert_eq!(layers, [vec![1, 0], vec![2, 3]]);
        // A group out of order to begin with is put in order.
        let mut layers = vec![vec![0, 1, 2], vec![3, 4, 5]];
        order(&mut layers, &[], &[], 6, &[vec![5, 3]]);
        assert_eq!(layers, [vec![0, 1, 2], vec![5, 4, 3]]);
    }

    #[test]
    fn keeps_order_without_crossings() {
        let mut layers = vec![vec![0, 1], vec![2, 3]];
        order(&mut layers, &[(0, 2), (1, 3)], &[], 4, &[]);
        assert_eq!(layers, [vec![0, 1], vec![2, 3]]);
    }

    #[test]
    fn unconnected_elements_keep_their_slot() {
        // 4 has no neighbors and stays in the middle.
        let mut layers = vec![vec![0, 1], vec![2, 4, 3]];
        order(&mut layers, &[(0, 3), (1, 2)], &[], 5, &[]);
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
        order(&mut layers, &segments, &[(31, 16), (0, 16)], 3, &[]);
        assert_eq!(layers, [vec![0], vec![2, 1]]);
        order(&mut layers, &segments, &[(0, 16), (31, 16)], 3, &[]);
        assert_eq!(layers, [vec![0], vec![1, 2]]);
    }

    #[test]
    fn upward_sweep_reorders_top_layer() {
        // Reordering the lower layer cannot remove the crossing; reordering the top one can.
        let mut layers = vec![vec![0, 1, 2], vec![3, 4]];
        order(&mut layers, &[(0, 4), (1, 3), (2, 4)], &[], 5, &[]);
        assert_eq!(layers, [vec![1, 0, 2], vec![3, 4]]);
    }
}
