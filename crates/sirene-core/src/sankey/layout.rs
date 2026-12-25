//! A port of d3-sankey's layout, which Mermaid uses (MSANKEY-3): nodes in columns by depth,
//! heights by value, and six passes that pull each node toward the nodes it links to.
//!
//! Ported from d3-sankey (Copyright 2015, Mike Bostock; BSD-3-Clause). See THIRD-PARTY-NOTICES.

use super::{Align, Sankey};

/// Passes that relax node positions, as in d3-sankey.
const ITERATIONS: usize = 6;

/// A node's box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeBox {
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
    /// The larger of what flows in and what flows out.
    pub value: f64,
    /// The column it sits in.
    pub layer: usize,
}

/// A link's band: its width, and the middle of its ends on the source and target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkBand {
    pub width: f32,
    pub y0: f32,
    pub y1: f32,
}

/// Where everything sits, in a `width` by `height` box from the origin.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub nodes: Vec<NodeBox>,
    /// One per link, in the model's order.
    pub links: Vec<LinkBand>,
    /// The node indices of each column, top to bottom.
    pub columns: Vec<Vec<usize>>,
}

/// Lists of at most this many links stay one chunk, so walking one adds up exactly as the
/// plain port does; longer ones use chunks of about their square root, whose sums round
/// differently.
const CHUNK: usize = 64;

/// A link's place in a list: the other end's top when the list was last sorted, and its index.
type Entry = (f32, usize);

fn order(a: Entry, b: Entry) -> std::cmp::Ordering {
    a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
}

/// A run of a link list, with its widths summed.
struct Chunk {
    items: Vec<Entry>,
    /// The sum of its widths, and of its widths each plus the padding.
    w: f32,
    wpy: f32,
}

impl Chunk {
    fn new(items: Vec<Entry>, widths: &[f32], py: f32) -> Chunk {
        let mut c = Chunk {
            items,
            w: 0.0,
            wpy: 0.0,
        };
        c.sum(widths, py);
        c
    }

    fn sum(&mut self, widths: &[f32], py: f32) {
        self.w = self.items.iter().fold(0.0, |a, &(_, k)| a + widths[k]);
        self.wpy = self
            .items
            .iter()
            .fold(0.0, |a, &(_, k)| a + (widths[k] + py));
    }
}

/// One node's links at one end, ordered as d3-sankey keeps them: by the other end's top when
/// the list was last sorted, then by link index. d3-sankey sorts the whole list again whenever
/// a node at the other end is relaxed; this re-inserts only the links whose other end moved,
/// and sums chunks, so a hub's links cost no walk over all of them (LANGS-8).
#[derive(Default)]
struct Ends {
    chunks: Vec<Chunk>,
    len: usize,
    /// The most links a chunk holds before it splits.
    cap: usize,
    /// Links whose other end moved since their entry was made.
    changed: Vec<usize>,
    /// Sort before the next read: a node at the other end was relaxed.
    dirty: bool,
}

impl Ends {
    /// The list of `items`, in chunks of at least `least` links.
    fn new(mut items: Vec<Entry>, widths: &[f32], py: f32, least: usize) -> Ends {
        items.sort_by(|&a, &b| order(a, b));
        let len = items.len();
        let size = least.max(len.isqrt()).max(1);
        let chunks = items
            .chunks(size)
            .map(|c| Chunk::new(c.to_vec(), widths, py))
            .collect();
        Ends {
            chunks,
            len,
            cap: 2 * size,
            changed: Vec::new(),
            dirty: false,
        }
    }

    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.chunks
            .iter()
            .flat_map(|c| c.items.iter().map(|&(_, k)| k))
    }

    /// The chunk that holds `item`, or would.
    fn chunk(&self, item: Entry) -> usize {
        self.chunks.partition_point(|c| {
            c.items
                .last()
                .is_some_and(|&last| order(last, item).is_lt())
        })
    }

    fn remove(&mut self, item: Entry, widths: &[f32], py: f32) {
        let c = self.chunk(item);
        let Some(chunk) = self.chunks.get_mut(c) else {
            return;
        };
        if let Ok(i) = chunk.items.binary_search_by(|&x| order(x, item)) {
            chunk.items.remove(i);
            if chunk.items.is_empty() {
                self.chunks.remove(c);
            } else {
                chunk.sum(widths, py);
            }
        }
    }

    fn insert(&mut self, item: Entry, widths: &[f32], py: f32) {
        let c = self.chunk(item).min(self.chunks.len().saturating_sub(1));
        let Some(chunk) = self.chunks.get_mut(c) else {
            self.chunks.push(Chunk::new(vec![item], widths, py));
            return;
        };
        let i = chunk.items.partition_point(|&x| order(x, item).is_lt());
        chunk.items.insert(i, item);
        if chunk.items.len() > self.cap {
            let rest = chunk.items.split_off(chunk.items.len() / 2);
            chunk.sum(widths, py);
            self.chunks.insert(c + 1, Chunk::new(rest, widths, py));
        } else {
            chunk.sum(widths, py);
        }
    }

    /// `y` stepped past every link before `item`: by `whole` for each chunk before its own, then
    /// by `step` for each link, in order.
    fn past(
        &self,
        mut y: f32,
        item: Entry,
        whole: impl Fn(f32, &Chunk) -> f32,
        step: impl Fn(f32, usize) -> f32,
    ) -> f32 {
        let c = self.chunk(item);
        for chunk in self.chunks.iter().take(c) {
            y = whole(y, chunk);
        }
        if let Some(chunk) = self.chunks.get(c) {
            for &x in chunk.items.iter() {
                if !order(x, item).is_lt() {
                    break;
                }
                y = step(y, x.1);
            }
        }
        y
    }
}

/// Every node's links at one end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    /// Outgoing links, at their sources, ordered by their targets' tops.
    Out,
    /// Incoming links, at their targets, ordered by their sources' tops.
    Into,
}

struct Lists {
    ends: Vec<Ends>,
    /// Each link's key in its list.
    key: Vec<f32>,
    /// Whether each link is in its list's `changed`.
    queued: Vec<bool>,
}

impl Lists {
    fn new(nodes: usize, links: usize) -> Lists {
        Lists {
            ends: (0..nodes).map(|_| Ends::default()).collect(),
            key: vec![0.0; links],
            queued: vec![false; links],
        }
    }

    /// Notes that link `k`'s other end moved.
    fn moved(&mut self, i: usize, k: usize) {
        if !std::mem::replace(&mut self.queued[k], true) {
            self.ends[i].changed.push(k);
        }
    }

    /// Sorts node `i`'s list if it is dirty, by `now`, each link's other end's top.
    fn flush(&mut self, i: usize, now: impl Fn(usize) -> f32, widths: &[f32], py: f32) {
        let ends = &mut self.ends[i];
        if !std::mem::take(&mut ends.dirty) {
            return;
        }
        let changed = std::mem::take(&mut ends.changed);
        for &k in &changed {
            self.queued[k] = false;
        }
        if changed.len() * 4 >= ends.len {
            let items = ends
                .iter()
                .map(|k| {
                    self.key[k] = now(k);
                    (self.key[k], k)
                })
                .collect();
            *ends = Ends::new(items, widths, py, ends.cap / 2);
            return;
        }
        for k in changed {
            let key = now(k);
            if key.to_bits() != self.key[k].to_bits() {
                ends.remove((self.key[k], k), widths, py);
                ends.insert((key, k), widths, py);
                self.key[k] = key;
            }
        }
    }
}

struct State<'a> {
    s: &'a Sankey,
    nodes: Vec<NodeBox>,
    widths: Vec<f32>,
    /// Each node's outgoing and incoming links, by link index, in the model's order.
    outs: Vec<Vec<usize>>,
    ins: Vec<Vec<usize>>,
    /// The same, ordered as d3-sankey keeps them.
    out: Lists,
    into: Lists,
    /// The first link with the same source and target as each: d3-sankey's walks stop there.
    first: Vec<usize>,
    /// Lists marked dirty since the last flush.
    dirty: Vec<(Side, usize)>,
    /// The fewest links in a chunk of a link list.
    chunk: usize,
    py: f32,
    height: f32,
}

/// The most steps along `next` that end at each node: its depth, or its height when walking
/// backward. d3-sankey steps from every node at once until none are left, which gives the same
/// levels; this visits each link once. A node on a cycle, which lowering never leaves, is
/// stepped to only from outside the cycle.
fn levels(n: usize, next: impl Fn(usize) -> Vec<usize>) -> Vec<usize> {
    let next: Vec<Vec<usize>> = (0..n).map(next).collect();
    let mut waiting = vec![0usize; n];
    for &j in next.iter().flatten() {
        waiting[j] += 1;
    }
    let mut ready: Vec<usize> = (0..n).filter(|&i| waiting[i] == 0).collect();
    let mut level = vec![0; n];
    while let Some(i) = ready.pop() {
        for &j in &next[i] {
            level[j] = level[j].max(level[i] + 1);
            waiting[j] -= 1;
            if waiting[j] == 0 {
                ready.push(j);
            }
        }
    }
    level
}

/// Nodes in their columns, before any is placed: the boxes, the columns, each node's outgoing
/// and incoming links in the model's order, and the padding between nodes.
type Setup = (
    Vec<NodeBox>,
    Vec<Vec<usize>>,
    Vec<Vec<usize>>,
    Vec<Vec<usize>>,
    f32,
);

impl Sankey {
    /// The layout in a `self.width` by `self.height` box (MSANKEY-3).
    pub fn layout(&self) -> Layout {
        self.layout_in_chunks(CHUNK)
    }

    /// The layout, with link lists in chunks of at least `chunk` links.
    fn layout_in_chunks(&self, chunk: usize) -> Layout {
        let (nodes, mut columns, out, into, py) = self.setup();
        let n = nodes.len();
        let mut pairs = std::collections::HashMap::new();
        let first = (self.links.iter().enumerate())
            .map(|(k, l)| *pairs.entry((l.source, l.target)).or_insert(k))
            .collect();
        let mut st = State {
            s: self,
            nodes,
            widths: vec![0.0; self.links.len()],
            out: Lists::new(n, self.links.len()),
            into: Lists::new(n, self.links.len()),
            outs: out,
            ins: into,
            first,
            dirty: Vec::new(),
            chunk,
            py,
            height: self.height,
        };
        st.initialize(&columns);
        for i in 0..ITERATIONS {
            let alpha = 0.99f32.powi(i as i32);
            let beta = (1.0 - alpha).max((i + 1) as f32 / ITERATIONS as f32);
            st.relax_right_to_left(&mut columns, alpha, beta);
            st.relax_left_to_right(&mut columns, alpha, beta);
        }
        st.flush_all();
        let links = st.link_breadths();
        Layout {
            nodes: st.nodes,
            links,
            columns,
        }
    }

    fn setup(&self) -> Setup {
        let n = self.nodes.len();
        let mut out = vec![Vec::new(); n];
        let mut into = vec![Vec::new(); n];
        for (k, l) in self.links.iter().enumerate() {
            out[l.source].push(k);
            into[l.target].push(k);
        }
        let sum = |ls: &[usize]| ls.iter().map(|&k| self.links[k].value).sum::<f64>();
        let value: Vec<f64> = (0..n).map(|i| sum(&out[i]).max(sum(&into[i]))).collect();
        let depth = levels(n, |i| {
            out[i].iter().map(|&k| self.links[k].target).collect()
        });
        let height = levels(n, |i| {
            into[i].iter().map(|&k| self.links[k].source).collect()
        });

        // Columns.
        let x = depth.iter().max().map_or(1, |d| d + 1);
        // Leave enough room for every column, even when nodeWidth exceeds width.
        let dx = self.node_width.min(self.width / x as f32);
        let kx = if x > 1 {
            (self.width - dx) / (x - 1) as f32
        } else {
            0.0
        };
        let mut columns: Vec<Vec<usize>> = vec![Vec::new(); x];
        let mut nodes = Vec::with_capacity(n);
        for i in 0..n {
            let layer = match self.align {
                Align::Left => depth[i],
                Align::Right => (x - 1).saturating_sub(height[i]),
                Align::Justify => {
                    if out[i].is_empty() {
                        x - 1
                    } else {
                        depth[i]
                    }
                }
                Align::Center => {
                    if !into[i].is_empty() {
                        depth[i]
                    } else if !out[i].is_empty() {
                        out[i]
                            .iter()
                            .map(|&k| depth[self.links[k].target])
                            .min()
                            .unwrap_or(1)
                            .saturating_sub(1)
                    } else {
                        0
                    }
                }
            }
            .min(x - 1);
            columns[layer].push(i);
            let x0 = layer as f32 * kx;
            nodes.push(NodeBox {
                x0,
                x1: x0 + dx,
                y0: 0.0,
                y1: 0.0,
                value: value[i],
                layer,
            });
        }

        let longest = columns.iter().map(Vec::len).max().unwrap_or(1);
        let padding = self.padding();
        let py = if longest > 1 {
            padding.min(self.height / (longest - 1) as f32)
        } else {
            padding
        };
        (nodes, columns, out, into, py)
    }
}

impl State<'_> {
    fn initialize(&mut self, columns: &[Vec<usize>]) {
        // Normalize by a node value before scaling to screen coordinates. Casting an
        // input value to f32 first loses small but otherwise valid flows entirely.
        let scale = self.nodes.iter().map(|n| n.value).fold(0.0_f64, f64::max);
        let normalized = |v: f64| if scale > 0.0 { v / scale } else { 0.0 };
        let ky = columns
            .iter()
            .filter(|c| !c.is_empty())
            .map(|c| {
                let total: f64 = c.iter().map(|&i| normalized(self.nodes[i].value)).sum();
                f64::from(self.height - (c.len() - 1) as f32 * self.py) / total
            })
            .filter(|k| k.is_finite())
            .fold(f64::INFINITY, f64::min);
        let ky = if ky.is_finite() { ky.max(0.0) } else { 0.0 };
        for (k, l) in self.s.links.iter().enumerate() {
            self.widths[k] = (normalized(l.value) * ky) as f32;
        }
        for column in columns {
            let mut y = 0.0;
            for &i in column {
                let node = &mut self.nodes[i];
                node.y0 = y;
                node.y1 = y + (normalized(node.value) * ky) as f32;
                y = node.y1 + self.py;
            }
            let gap = (self.height - y + self.py) / (column.len() + 1) as f32;
            for (k, &i) in column.iter().enumerate() {
                self.nodes[i].y0 += gap * (k + 1) as f32;
                self.nodes[i].y1 += gap * (k + 1) as f32;
            }
            for &i in column {
                self.sort_links(i);
            }
        }
        // Later columns were placed after earlier ones sorted their links by those columns'
        // unplaced tops, so those entries are stale until a relaxed node sorts them again.
        for (k, l) in self.s.links.iter().enumerate() {
            if self.out.key[k].to_bits() != self.nodes[l.target].y0.to_bits() {
                self.out.moved(l.source, k);
            }
            if self.into.key[k].to_bits() != self.nodes[l.source].y0.to_bits() {
                self.into.moved(l.target, k);
            }
        }
    }

    /// Orders a node's outgoing links by their targets' tops, and incoming by their sources'.
    fn sort_links(&mut self, i: usize) {
        let links = &self.s.links;
        let nodes = &self.nodes;
        let out = (self.outs[i].iter())
            .map(|&k| (nodes[links[k].target].y0, k))
            .collect();
        self.out.ends[i] = Ends::new(out, &self.widths, self.py, self.chunk);
        let into = (self.ins[i].iter())
            .map(|&k| (nodes[links[k].source].y0, k))
            .collect();
        self.into.ends[i] = Ends::new(into, &self.widths, self.py, self.chunk);
        for &k in &self.outs[i] {
            self.out.key[k] = nodes[links[k].target].y0;
        }
        for &k in &self.ins[i] {
            self.into.key[k] = nodes[links[k].source].y0;
        }
    }

    /// Sorts node `i`'s list at `side` if a relaxed node made it dirty. d3-sankey sorts at once;
    /// waiting until the list is read, or nodes are pushed apart, sorts by the same tops.
    fn flush(&mut self, side: Side, i: usize) {
        let links = &self.s.links;
        let nodes = &self.nodes;
        match side {
            Side::Out => self
                .out
                .flush(i, |k| nodes[links[k].target].y0, &self.widths, self.py),
            Side::Into => self
                .into
                .flush(i, |k| nodes[links[k].source].y0, &self.widths, self.py),
        }
    }

    fn flush_all(&mut self) {
        for (side, i) in std::mem::take(&mut self.dirty) {
            self.flush(side, i);
        }
    }

    /// Where link `k` from `source` would meet the top of `target`, given its place among the
    /// source's links.
    fn target_top(&mut self, source: usize, target: usize, k: usize) -> f32 {
        self.flush(Side::Out, source);
        self.flush(Side::Into, target);
        let (widths, py, f) = (&self.widths, self.py, self.first[k]);
        let out = &self.out.ends[source];
        let y = self.nodes[source].y0 - (out.len as f32 - 1.0) * py / 2.0;
        let y = out.past(
            y,
            (self.out.key[f], f),
            |y, c| y + c.wpy,
            |y, k| y + (widths[k] + py),
        );
        self.into.ends[target].past(
            y,
            (self.into.key[f], f),
            |y, c| y - c.w,
            |y, k| y - widths[k],
        )
    }

    fn source_top(&mut self, source: usize, target: usize, k: usize) -> f32 {
        self.flush(Side::Out, source);
        self.flush(Side::Into, target);
        let (widths, py, f) = (&self.widths, self.py, self.first[k]);
        let into = &self.into.ends[target];
        let y = self.nodes[target].y0 - (into.len as f32 - 1.0) * py / 2.0;
        let y = into.past(
            y,
            (self.into.key[f], f),
            |y, c| y + c.wpy,
            |y, k| y + (widths[k] + py),
        );
        self.out.ends[source].past(
            y,
            (self.out.key[f], f),
            |y, c| y - c.w,
            |y, k| y - widths[k],
        )
    }

    /// Moves node `i`. When it was `relaxed`, d3-sankey then sorts the links of the nodes on
    /// its links' other ends again; a node pushed apart from another leaves them as they are.
    fn shift(&mut self, i: usize, dy: f32, relaxed: bool) {
        self.nodes[i].y0 += dy;
        self.nodes[i].y1 += dy;
        for &k in &self.ins[i] {
            let s = self.s.links[k].source;
            self.out.moved(s, k);
            if relaxed && !std::mem::replace(&mut self.out.ends[s].dirty, true) {
                self.dirty.push((Side::Out, s));
            }
        }
        for &k in &self.outs[i] {
            let t = self.s.links[k].target;
            self.into.moved(t, k);
            if relaxed && !std::mem::replace(&mut self.into.ends[t].dirty, true) {
                self.dirty.push((Side::Into, t));
            }
        }
    }

    fn relax_left_to_right(&mut self, columns: &mut [Vec<usize>], alpha: f32, beta: f32) {
        for column in columns.iter_mut().skip(1) {
            for &t in column.iter() {
                self.flush(Side::Into, t);
                let ks: Vec<usize> = self.into.ends[t].iter().collect();
                let (mut y, mut w) = (0.0f64, 0.0f64);
                for k in ks {
                    let s = self.s.links[k].source;
                    let v = f64::from(self.widths[k])
                        * (self.nodes[t].layer as f64 - self.nodes[s].layer as f64);
                    y += f64::from(self.target_top(s, t, k)) * v;
                    w += v;
                }
                if w > 0.0 {
                    let dy = (y / w - f64::from(self.nodes[t].y0)) as f32 * alpha;
                    self.shift(t, dy, true);
                }
            }
            self.flush_all();
            self.sort_column(column);
            self.resolve_collisions(column, beta);
        }
    }

    fn relax_right_to_left(&mut self, columns: &mut [Vec<usize>], alpha: f32, beta: f32) {
        for c in (0..columns.len().saturating_sub(1)).rev() {
            for &s in &columns[c] {
                self.flush(Side::Out, s);
                let ks: Vec<usize> = self.out.ends[s].iter().collect();
                let (mut y, mut w) = (0.0f64, 0.0f64);
                for k in ks {
                    let t = self.s.links[k].target;
                    let v = f64::from(self.widths[k])
                        * (self.nodes[t].layer as f64 - self.nodes[s].layer as f64);
                    y += f64::from(self.source_top(s, t, k)) * v;
                    w += v;
                }
                if w > 0.0 {
                    let dy = (y / w - f64::from(self.nodes[s].y0)) as f32 * alpha;
                    self.shift(s, dy, true);
                }
            }
            self.flush_all();
            self.sort_column(&mut columns[c]);
            self.resolve_collisions(&columns[c], beta);
        }
    }

    fn sort_column(&self, column: &mut [usize]) {
        column.sort_by(|&a, &b| self.nodes[a].y0.total_cmp(&self.nodes[b].y0));
    }

    fn resolve_collisions(&mut self, column: &[usize], alpha: f32) {
        if column.is_empty() {
            return;
        }
        let mid = column.len() / 2;
        let subject = self.nodes[column[mid]];
        self.bottom_to_top(column, subject.y0 - self.py, mid as isize - 1, alpha);
        self.top_to_bottom(column, subject.y1 + self.py, mid + 1, alpha);
        self.bottom_to_top(column, self.height, column.len() as isize - 1, alpha);
        self.top_to_bottom(column, 0.0, 0, alpha);
    }

    /// Pushes nodes down from `i` so each starts at least at `y`.
    fn top_to_bottom(&mut self, column: &[usize], mut y: f32, from: usize, alpha: f32) {
        for &i in &column[from.min(column.len())..] {
            let dy = (y - self.nodes[i].y0) * alpha;
            if dy > 1e-6 {
                self.shift(i, dy, false);
            }
            y = self.nodes[i].y1 + self.py;
        }
    }

    /// Pushes nodes up from `i` so each ends at most at `y`.
    fn bottom_to_top(&mut self, column: &[usize], mut y: f32, from: isize, alpha: f32) {
        let mut k = from;
        while k >= 0 {
            let i = column[k as usize];
            let dy = (self.nodes[i].y1 - y) * alpha;
            if dy > 1e-6 {
                self.shift(i, -dy, false);
            }
            y = self.nodes[i].y0 - self.py;
            k -= 1;
        }
    }

    fn link_breadths(&self) -> Vec<LinkBand> {
        let mut bands: Vec<LinkBand> = self
            .widths
            .iter()
            .map(|&width| LinkBand {
                width,
                y0: 0.0,
                y1: 0.0,
            })
            .collect();
        for (i, node) in self.nodes.iter().enumerate() {
            let mut y = node.y0;
            for k in self.out.ends[i].iter() {
                bands[k].y0 = y + bands[k].width / 2.0;
                y += bands[k].width;
            }
            let mut y = node.y0;
            for k in self.into.ends[i].iter() {
                bands[k].y1 = y + bands[k].width / 2.0;
                y += bands[k].width;
            }
        }
        bands
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sankey::Link;

    fn sankey(links: &[(usize, usize, f64)], n: usize) -> Sankey {
        Sankey {
            nodes: (0..n).map(|i| format!("n{i}")).collect(),
            links: links
                .iter()
                .map(|&(source, target, value)| Link {
                    source,
                    target,
                    value,
                })
                .collect(),
            ..Sankey::default()
        }
    }

    #[test]
    fn levels_and_columns() {
        // 0 -> 1 -> 2, and 3 -> 2: justified, 3 sits in the first column.
        let s = sankey(&[(0, 1, 5.0), (1, 2, 5.0), (3, 2, 2.0)], 4);
        let l = s.layout();
        let layers: Vec<usize> = l.nodes.iter().map(|n| n.layer).collect();
        assert_eq!(layers, [0, 1, 2, 0]);
        assert_eq!(l.columns.len(), 3);
        assert_eq!(l.nodes[2].value, 7.0);
        assert_eq!(l.nodes[0].x0, 0.0);
        assert_eq!(l.nodes[2].x1, s.width);
        // Right alignment moves 3 next to its target.
        let r = Sankey {
            align: Align::Right,
            ..s.clone()
        };
        assert_eq!(r.layout().nodes[3].layer, 1);
        let c = Sankey {
            align: Align::Center,
            ..s
        };
        assert_eq!(c.layout().nodes[3].layer, 1);
    }

    #[test]
    fn heights_follow_values() {
        let s = sankey(&[(0, 1, 30.0), (0, 2, 10.0)], 3);
        let l = s.layout();
        let h = |i: usize| l.nodes[i].y1 - l.nodes[i].y0;
        assert!((h(0) - h(1) - h(2)).abs() < 0.01);
        assert!((h(1) - 3.0 * h(2)).abs() < 0.01);
        // Inside the box, and the links fill their ends.
        for n in &l.nodes {
            assert!(n.y0 >= -0.01 && n.y1 <= s.height + 0.01, "{n:?}");
        }
        assert!((l.links[0].width + l.links[1].width - h(0)).abs() < 0.01);
        assert!(l.links[0].y0 < l.links[1].y0 || l.nodes[1].y0 > l.nodes[2].y0);
    }

    #[test]
    fn very_small_values_keep_their_proportions() {
        let layout = |v| sankey(&[(0, 1, 3.0 * v), (0, 2, v)], 3).layout();
        let ordinary = layout(1.0);
        for tiny in [1e-100, 1e-320] {
            let small = layout(tiny);
            for (a, b) in ordinary.nodes.iter().zip(&small.nodes) {
                assert!((a.y0 - b.y0).abs() < 0.02, "{a:?} {b:?}");
                assert!((a.y1 - b.y1).abs() < 0.02, "{a:?} {b:?}");
            }
            for (a, b) in ordinary.links.iter().zip(&small.links) {
                assert!((a.width - b.width).abs() < 0.02, "{a:?} {b:?}");
            }
        }
        let zero = sankey(&[(0, 1, 0.0)], 2).layout();
        assert!(zero.links[0].width.is_finite());
        assert_eq!(zero.links[0].width, 0.0);
    }

    #[test]
    fn wide_nodes_fit_without_reversing_columns() {
        let mut s = sankey(&[(0, 1, 1.0), (1, 2, 1.0)], 3);
        s.width = 100.0;
        s.node_width = 200.0;
        let layout = s.layout();
        for n in &layout.nodes {
            assert!(n.x0 >= 0.0 && n.x1 <= s.width + 0.001, "{n:?}");
        }
        assert!(layout.nodes[0].x1 <= layout.nodes[1].x0 + 0.001);
        assert!(layout.nodes[1].x1 <= layout.nodes[2].x0 + 0.001);
    }

    /// d3-sankey's levels: step from every node at once until none are left.
    fn stepped(n: usize, next: &[Vec<usize>]) -> Vec<usize> {
        let mut level = vec![0; n];
        let mut current: Vec<usize> = (0..n).collect();
        let mut x = 0;
        while !current.is_empty() {
            let mut seen = vec![false; n];
            let mut after = Vec::new();
            for &i in &current {
                level[i] = x;
                for &j in &next[i] {
                    if !std::mem::replace(&mut seen[j], true) {
                        after.push(j);
                    }
                }
            }
            x += 1;
            current = after;
        }
        level
    }

    #[test]
    fn levels_match_stepping() {
        let mut seed = 7u64;
        let mut rand = |m: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % m
        };
        for _ in 0..200 {
            let n = 1 + rand(12);
            // Links only go to higher indices, so there is no cycle; some repeat.
            let mut next = vec![Vec::new(); n];
            for _ in 0..rand(3 * n) {
                let a = rand(n);
                let b = rand(n);
                if a != b {
                    next[a.min(b)].push(a.max(b));
                }
            }
            assert_eq!(
                levels(n, |i| next[i].clone()),
                stepped(n, &next),
                "{next:?}"
            );
        }
    }

    #[test]
    fn empty() {
        let l = Sankey::default().layout();
        assert!(l.nodes.is_empty() && l.links.is_empty());
    }

    /// The layout as d3-sankey computes it: every walk from the start of a list, and every list
    /// sorted again in full after each relaxed node.
    fn reference(s: &Sankey) -> Layout {
        let (mut nodes, mut columns, mut out, mut into, py) = s.setup();
        let links = &s.links;
        let height = s.height;
        let scale = nodes.iter().map(|n| n.value).fold(0.0_f64, f64::max);
        let normalized = |v: f64| if scale > 0.0 { v / scale } else { 0.0 };
        let ky = (columns.iter().filter(|c| !c.is_empty()))
            .map(|c| {
                let total: f64 = c.iter().map(|&i| normalized(nodes[i].value)).sum();
                f64::from(height - (c.len() - 1) as f32 * py) / total
            })
            .filter(|k| k.is_finite())
            .fold(f64::INFINITY, f64::min);
        let ky = if ky.is_finite() { ky.max(0.0) } else { 0.0 };
        let widths: Vec<f32> = (links.iter())
            .map(|l| (normalized(l.value) * ky) as f32)
            .collect();
        let sort_out = |out: &mut Vec<usize>, nodes: &[NodeBox]| {
            out.sort_by(|&a, &b| {
                (nodes[links[a].target].y0)
                    .total_cmp(&nodes[links[b].target].y0)
                    .then(a.cmp(&b))
            })
        };
        let sort_into = |into: &mut Vec<usize>, nodes: &[NodeBox]| {
            into.sort_by(|&a, &b| {
                (nodes[links[a].source].y0)
                    .total_cmp(&nodes[links[b].source].y0)
                    .then(a.cmp(&b))
            })
        };
        for column in &columns {
            let mut y = 0.0;
            for &i in column {
                nodes[i].y0 = y;
                nodes[i].y1 = y + (normalized(nodes[i].value) * ky) as f32;
                y = nodes[i].y1 + py;
            }
            let gap = (height - y + py) / (column.len() + 1) as f32;
            for (k, &i) in column.iter().enumerate() {
                nodes[i].y0 += gap * (k + 1) as f32;
                nodes[i].y1 += gap * (k + 1) as f32;
            }
            for &i in column {
                sort_out(&mut out[i], &nodes);
                sort_into(&mut into[i], &nodes);
            }
        }
        let reorder = |i: usize, out: &mut [Vec<usize>], into: &mut [Vec<usize>], nodes: &[_]| {
            let sources: Vec<usize> = into[i].iter().map(|&k| links[k].source).collect();
            let targets: Vec<usize> = out[i].iter().map(|&k| links[k].target).collect();
            for s in sources {
                sort_out(&mut out[s], nodes);
            }
            for t in targets {
                sort_into(&mut into[t], nodes);
            }
        };
        // `down` walks `a` (adding widths plus padding) and `b` (subtracting widths) up to the
        // first link matching `stop`.
        let walk = |mut y: f32, a: &[usize], b: &[usize], stop: &dyn Fn(usize) -> bool| {
            for &k in a {
                if stop(k) {
                    break;
                }
                y += widths[k] + py;
            }
            for &k in b {
                if stop(k) {
                    break;
                }
                y -= widths[k];
            }
            y
        };
        let collide = |nodes: &mut [NodeBox], column: &[usize], alpha: f32| {
            if column.is_empty() {
                return;
            }
            let down = |nodes: &mut [NodeBox], mut y: f32, from: usize| {
                for &i in &column[from.min(column.len())..] {
                    let dy = (y - nodes[i].y0) * alpha;
                    if dy > 1e-6 {
                        nodes[i].y0 += dy;
                        nodes[i].y1 += dy;
                    }
                    y = nodes[i].y1 + py;
                }
            };
            let up = |nodes: &mut [NodeBox], mut y: f32, from: isize| {
                let mut k = from;
                while k >= 0 {
                    let i = column[k as usize];
                    let dy = (nodes[i].y1 - y) * alpha;
                    if dy > 1e-6 {
                        nodes[i].y0 -= dy;
                        nodes[i].y1 -= dy;
                    }
                    y = nodes[i].y0 - py;
                    k -= 1;
                }
            };
            let mid = column.len() / 2;
            let subject = nodes[column[mid]];
            up(nodes, subject.y0 - py, mid as isize - 1);
            down(nodes, subject.y1 + py, mid + 1);
            up(nodes, height, column.len() as isize - 1);
            down(nodes, 0.0, 0);
        };
        let sort_column = |column: &mut Vec<usize>, nodes: &[NodeBox]| {
            column.sort_by(|&a, &b| nodes[a].y0.total_cmp(&nodes[b].y0))
        };
        for i in 0..ITERATIONS {
            let alpha = 0.99f32.powi(i as i32);
            let beta = (1.0 - alpha).max((i + 1) as f32 / ITERATIONS as f32);
            for c in (0..columns.len().saturating_sub(1)).rev() {
                for &s in &columns[c] {
                    let (mut y, mut w) = (0.0f64, 0.0f64);
                    for &k in &out[s] {
                        let t = links[k].target;
                        let v =
                            f64::from(widths[k]) * (nodes[t].layer as f64 - nodes[s].layer as f64);
                        let start = nodes[t].y0 - (into[t].len() as f32 - 1.0) * py / 2.0;
                        let stop = |j: usize| links[j].source == s && links[j].target == t;
                        y += f64::from(walk(start, &into[t], &out[s], &stop)) * v;
                        w += v;
                    }
                    if w > 0.0 {
                        let dy = (y / w - f64::from(nodes[s].y0)) as f32 * alpha;
                        nodes[s].y0 += dy;
                        nodes[s].y1 += dy;
                        reorder(s, &mut out, &mut into, &nodes);
                    }
                }
                sort_column(&mut columns[c], &nodes);
                collide(&mut nodes, &columns[c], beta);
            }
            for column in columns.iter_mut().skip(1) {
                for &t in column.iter() {
                    let (mut y, mut w) = (0.0f64, 0.0f64);
                    for &k in &into[t] {
                        let s = links[k].source;
                        let v =
                            f64::from(widths[k]) * (nodes[t].layer as f64 - nodes[s].layer as f64);
                        let start = nodes[s].y0 - (out[s].len() as f32 - 1.0) * py / 2.0;
                        let stop = |j: usize| links[j].source == s && links[j].target == t;
                        y += f64::from(walk(start, &out[s], &into[t], &stop)) * v;
                        w += v;
                    }
                    if w > 0.0 {
                        let dy = (y / w - f64::from(nodes[t].y0)) as f32 * alpha;
                        nodes[t].y0 += dy;
                        nodes[t].y1 += dy;
                        reorder(t, &mut out, &mut into, &nodes);
                    }
                }
                sort_column(column, &nodes);
                collide(&mut nodes, column, beta);
            }
        }
        let mut bands: Vec<LinkBand> = (widths.iter())
            .map(|&width| LinkBand {
                width,
                y0: 0.0,
                y1: 0.0,
            })
            .collect();
        for (i, node) in nodes.iter().enumerate() {
            let mut y = node.y0;
            for &k in &out[i] {
                bands[k].y0 = y + bands[k].width / 2.0;
                y += bands[k].width;
            }
            let mut y = node.y0;
            for &k in &into[i] {
                bands[k].y1 = y + bands[k].width / 2.0;
                y += bands[k].width;
            }
        }
        Layout {
            nodes,
            links: bands,
            columns,
        }
    }

    /// Random acyclic links among `n` nodes, some repeated, with values from 1 to 9.
    fn random(rand: &mut impl FnMut(usize) -> usize, n: usize, m: usize) -> Sankey {
        let mut links = Vec::new();
        for _ in 0..m {
            let a = rand(n);
            let b = rand(n);
            if a != b {
                links.push((a.min(b), a.max(b), 1.0 + rand(9) as f64));
            }
        }
        let mut s = sankey(&links, n);
        // Drop nodes no link names, as lowering does.
        let mut used = vec![false; n];
        for l in &s.links {
            used[l.source] = true;
            used[l.target] = true;
        }
        let mut map = vec![0; n];
        let mut kept = 0;
        for i in 0..n {
            map[i] = kept;
            kept += usize::from(used[i]);
        }
        s.nodes.truncate(kept);
        for l in &mut s.links {
            l.source = map[l.source];
            l.target = map[l.target];
        }
        s
    }

    #[test]
    fn matches_d3_sankey_exactly_for_small_lists() {
        let mut seed = 11u64;
        let mut rand = |m: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % m.max(1)
        };
        for round in 0..300 {
            let n = 2 + rand(20);
            let m = 1 + rand(4 * n);
            let mut s = random(&mut rand, n, m);
            s.align = [Align::Justify, Align::Left, Align::Right, Align::Center][round % 4];
            assert_eq!(s.layout(), reference(&s), "{:?}", s.links);
        }
    }

    #[test]
    fn matches_d3_sankey_for_hubs() {
        let mut seed = 5u64;
        let mut rand = |m: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % m.max(1)
        };
        for round in 0..6 {
            let n = 150 + rand(150);
            let mut links: Vec<(usize, usize, f64)> = Vec::new();
            // A source hub into a column, part of which flows into a sink hub, and links
            // across, some repeated.
            for i in 1..n {
                links.push((0, i, 1.0 + rand(5) as f64));
                if rand(3) == 0 {
                    links.push((i, n, 1.0 + rand(5) as f64));
                }
            }
            for _ in 0..n {
                let a = 1 + rand(n - 1);
                let b = 1 + rand(n - 1);
                if a != b {
                    links.push((a.min(b), a.max(b), 1.0));
                }
            }
            let mut s = sankey(&links, n + 1);
            s.height = 4000.0;
            s.align = [Align::Justify, Align::Left, Align::Right][round % 3];
            // In one chunk each, the lists sort and step exactly as d3-sankey's.
            assert_eq!(s.layout_in_chunks(1 << 20), reference(&s));
            // In many, chunk sums round differently, and nodes at nearly the same top may swap.
            let l = s.layout_in_chunks(4);
            for node in &l.nodes {
                assert!(node.y0 >= -0.01 && node.y1 <= s.height + 0.01, "{node:?}");
            }
            for (k, link) in s.links.iter().enumerate() {
                let band = l.links[k];
                let (a, b) = (l.nodes[link.source], l.nodes[link.target]);
                assert!(band.y0 - band.width / 2.0 >= a.y0 - 0.01);
                assert!(band.y0 + band.width / 2.0 <= a.y1 + 0.01);
                assert!(band.y1 - band.width / 2.0 >= b.y0 - 0.01);
                assert!(band.y1 + band.width / 2.0 <= b.y1 + 0.01);
            }
            for column in &l.columns {
                for w in column.windows(2) {
                    assert!(l.nodes[w[0]].y1 <= l.nodes[w[1]].y0 + 0.01, "{column:?}");
                }
            }
        }
    }

    /// A chunked list keeps the order a sorted `Vec` has, and steps past links as a walk does.
    #[test]
    fn chunked_lists_match_a_sorted_vec() {
        let mut seed = 9u64;
        let mut rand = |m: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % m.max(1)
        };
        let n = 3000;
        let widths: Vec<f32> = (0..n).map(|_| rand(100) as f32 / 10.0).collect();
        let py = 2.5;
        // Few distinct keys, so many ties fall back to the link index.
        let mut keys: Vec<f32> = (0..n).map(|_| rand(50) as f32).collect();
        let mut ends = Ends::new((0..n).map(|k| (keys[k], k)).collect(), &widths, py, CHUNK);
        assert!(ends.chunks.len() > 10 && ends.len == n);
        for _ in 0..3000 {
            let k = rand(n);
            ends.remove((keys[k], k), &widths, py);
            keys[k] = rand(60) as f32;
            ends.insert((keys[k], k), &widths, py);
            if rand(10) == 0 {
                let mut sorted: Vec<usize> = (0..n).collect();
                sorted.sort_by(|&a, &b| order((keys[a], a), (keys[b], b)));
                assert_eq!(ends.iter().collect::<Vec<_>>(), sorted);
                assert!(ends.chunks.iter().all(|c| c.items.len() <= ends.cap));
                let at = rand(n);
                let i = sorted.iter().position(|&x| x == at).unwrap_or(0);
                let walk: f64 = (sorted[..i].iter())
                    .map(|&x| f64::from(widths[x]) + f64::from(py))
                    .sum();
                let past = ends.past(
                    0.0,
                    (keys[at], at),
                    |y, c| y + c.wpy,
                    |y, x| y + (widths[x] + py),
                );
                assert!((f64::from(past) - walk).abs() < 1e-3 * walk.max(1.0));
                let back = ends.past(0.0, (keys[at], at), |y, c| y - c.w, |y, x| y - widths[x]);
                let walk: f64 = sorted[..i].iter().map(|&x| f64::from(widths[x])).sum();
                assert!((f64::from(back) + walk).abs() < 1e-3 * walk.max(1.0));
            }
        }
    }

    #[test]
    fn a_hub_lays_out_in_near_linear_time() {
        let n = 20_000;
        let links: Vec<(usize, usize, f64)> = (1..=n).map(|i| (0, i, 1.0)).collect();
        let into: Vec<(usize, usize, f64)> = (1..=n).map(|i| (i, 0, 1.0)).collect();
        for links in [links, into] {
            let s = sankey(&links, n + 1);
            let start = cpu_time::ThreadTime::now();
            let l = s.layout();
            assert_eq!(l.nodes.len(), n + 1);
            // Quadratic, this took minutes.
            assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
        }
    }
}
