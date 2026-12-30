//! Places an architecture diagram (MARCH-3). Each group, and the diagram, is a grid: an edge
//! `a:R -- L:b` puts `b` one column right of `a`, `a:T -- B:b` one row above, and an edge between
//! an across side and an up-or-down side one diagonal step, as Mermaid's positions do. A group is
//! placed in its parent's grid as one item. Units are the caller's: pixels or characters.

use std::collections::{HashMap, VecDeque};

use super::{Architecture, Side};

/// A box by its top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn right(self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(self) -> f64 {
        self.y + self.h
    }

    pub fn center(self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The middle of `side`.
    fn port(self, side: Side) -> (f64, f64) {
        let (cx, cy) = self.center();
        match side {
            Side::Left => (self.x, cy),
            Side::Right => (self.right(), cy),
            Side::Top => (cx, self.y),
            Side::Bottom => (cx, self.bottom()),
        }
    }
}

/// A point.
pub type Xy = (f64, f64);

/// A node's box size and the size of its label below.
type NodeSize = (Xy, Xy);

/// What `layout` needs to know about sizes.
pub struct Sizes<'a> {
    /// A node's box, and the room under it for its label (width, height).
    pub node: &'a dyn Fn(usize) -> NodeSize,
    /// A group's title: its size, at the top.
    pub title: &'a dyn Fn(usize) -> (f64, f64),
    /// The gap an edge's label needs, by edge: across a column gap it runs through, and down a
    /// row gap; zero for no label.
    pub label: &'a dyn Fn(usize) -> (f64, f64),
    /// Between grid cells, at least.
    pub gap_x: f64,
    pub gap_y: f64,
    /// Inside a group's border.
    pub pad: f64,
}

/// Where everything goes, with the top-left of the whole at the origin.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Placed {
    pub width: f64,
    pub height: f64,
    /// Each node's box (without its label).
    pub nodes: Vec<Rect>,
    pub groups: Vec<Rect>,
    /// Each edge's path from end to end, and the middle of its longest run for a label.
    pub edges: Vec<(Vec<Xy>, Xy)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Cell {
    Node(usize),
    Group(usize),
}

/// The grid step from an item to its neighbor, leaving by `from` and entering by `to`.
fn step(from: Side, to: Side) -> (i32, i32) {
    let dx = if from.is_x() {
        if from == Side::Right { 1 } else { -1 }
    } else if to.is_x() {
        if to == Side::Left { 1 } else { -1 }
    } else {
        0
    };
    let dy = if !from.is_x() {
        if from == Side::Bottom { 1 } else { -1 }
    } else if !to.is_x() {
        if to == Side::Top { 1 } else { -1 }
    } else {
        0
    };
    (dx, dy)
}

/// A group's contents laid out: its size and each item's box inside it.
struct Local {
    w: f64,
    h: f64,
    items: Vec<(Cell, Rect)>,
}

/// What is directly in each container (a group, or `None` for the diagram), in source order.
type Within = HashMap<Option<usize>, Vec<usize>>;

fn within(m: &Within, container: Option<usize>) -> &[usize] {
    m.get(&container).map_or(&[], Vec::as_slice)
}

struct Ctx<'a> {
    arch: &'a Architecture,
    s: &'a Sizes<'a>,
    nodes_in: Within,
    groups_in: Within,
    /// Each edge is in the innermost container that holds both of its ends.
    ports_in: Within,
    /// Each `align` is in every container that holds one of its members.
    aligns_in: Within,
}

impl<'a> Ctx<'a> {
    fn new(arch: &'a Architecture, s: &'a Sizes<'a>) -> Self {
        let mut ctx = Ctx {
            arch,
            s,
            nodes_in: Within::new(),
            groups_in: Within::new(),
            ports_in: Within::new(),
            aligns_in: Within::new(),
        };
        for (n, &parent) in arch.node_parent.iter().enumerate() {
            ctx.nodes_in.entry(parent).or_default().push(n);
        }
        for (g, &parent) in arch.group_parent.iter().enumerate() {
            if parent != Some(g) {
                ctx.groups_in.entry(parent).or_default().push(g);
            }
        }
        // The containers around a node, innermost first, ending at the diagram.
        let around = |n: usize| {
            let mut chain = vec![arch.node_parent[n]];
            while let Some(g) = chain[chain.len() - 1] {
                if chain.len() > arch.group_parent.len() {
                    break;
                }
                chain.push(arch.group_parent[g]);
            }
            chain
        };
        for (i, p) in arch.ports.iter().enumerate() {
            let to = around(p.to);
            if let Some(&shared) = around(p.from).iter().find(|c| to.contains(c)) {
                ctx.ports_in.entry(shared).or_default().push(i);
            }
        }
        for (i, al) in arch.aligns.iter().enumerate() {
            for &n in &al.nodes {
                let list = ctx.aligns_in.entry(arch.node_parent[n]).or_default();
                if list.last() != Some(&i) {
                    list.push(i);
                }
            }
        }
        ctx
    }

    /// The item directly in `container` that holds node `n`, if any.
    fn item_in(&self, container: Option<usize>, n: usize) -> Option<Cell> {
        let mut cell = Cell::Node(n);
        let mut parent = self.arch.node_parent[n];
        let mut guard = 0;
        while parent != container {
            let g = parent?;
            cell = Cell::Group(g);
            parent = self.arch.group_parent[g];
            guard += 1;
            if guard > self.arch.group_parent.len() {
                return None;
            }
        }
        Some(cell)
    }

    fn layout(&self, container: Option<usize>, done: &mut HashMap<usize, Local>) -> Local {
        let a = self.arch;
        let mut cells: Vec<Cell> = Vec::new();
        cells.extend(
            within(&self.nodes_in, container)
                .iter()
                .map(|&n| Cell::Node(n)),
        );
        cells.extend(
            within(&self.groups_in, container)
                .iter()
                .map(|&g| Cell::Group(g)),
        );
        // Each item's own size; a cell's label room below.
        let mut sizes: HashMap<Cell, NodeSize> = HashMap::new();
        for &c in &cells {
            let size = match c {
                Cell::Node(n) => (self.s.node)(n),
                Cell::Group(g) => {
                    let local = self.layout(Some(g), done);
                    let size = ((local.w, local.h), (0.0, 0.0));
                    done.insert(g, local);
                    size
                }
            };
            sizes.insert(c, size);
        }
        // Neighbors by edges inside this container.
        type Step = (i32, i32);
        let mut next: HashMap<Cell, Vec<(Cell, Step)>> = HashMap::new();
        for &i in within(&self.ports_in, container) {
            let p = &a.ports[i];
            let (Some(x), Some(y)) = (
                self.item_in(container, p.from),
                self.item_in(container, p.to),
            ) else {
                continue;
            };
            if x == y {
                continue;
            }
            let (dx, dy) = step(p.from_side, p.to_side);
            next.entry(x).or_default().push((y, (dx, dy)));
            next.entry(y).or_default().push((x, (-dx, -dy)));
        }
        let mut at: HashMap<Cell, (i32, i32)> = HashMap::new();
        let mut taken: HashMap<(i32, i32), Cell> = HashMap::new();
        let free = |taken: &HashMap<(i32, i32), Cell>, mut p: (i32, i32), d: (i32, i32)| {
            while taken.contains_key(&p) {
                p = (p.0 + d.0, p.1 + d.1);
            }
            p
        };
        // While placing, cells are only taken, so a walk from a cell resumes where the last
        // one from it stopped: many neighbors pushed aside from one cell walk once in all.
        let mut resume: HashMap<(Step, Step), Step> = HashMap::new();
        let mut place = |taken: &HashMap<(i32, i32), Cell>, p: (i32, i32), d: (i32, i32)| {
            let q = free(taken, resume.get(&(p, d)).copied().unwrap_or(p), d);
            resume.insert((p, d), q);
            q
        };
        // The column right of every one taken so far.
        let mut col = 0;
        for &start in &cells {
            if at.contains_key(&start) {
                continue;
            }
            let p = place(&taken, (col, 0), (1, 0));
            at.insert(start, p);
            taken.insert(p, start);
            col = col.max(p.0 + 1);
            let mut queue = VecDeque::from([start]);
            while let Some(c) = queue.pop_front() {
                let here = at[&c];
                for &(n, d) in next.get(&c).map(Vec::as_slice).unwrap_or(&[]) {
                    if at.contains_key(&n) {
                        continue;
                    }
                    // A taken cell pushes the neighbor aside (down or right), not on along
                    // the edge, which would run the edge through the item in the way.
                    let want = (here.0 + d.0, here.1 + d.1);
                    let p = if taken.contains_key(&want) {
                        let aside = (d.1.abs(), d.0.abs());
                        place(&taken, (want.0 + aside.0, want.1 + aside.1), aside)
                    } else {
                        want
                    };
                    at.insert(n, p);
                    taken.insert(p, n);
                    col = col.max(p.0 + 1);
                    queue.push_back(n);
                }
            }
        }
        // `align`: a row shares the first member's row, a column its column, in order.
        for &i in within(&self.aligns_in, container) {
            let al = &a.aligns[i];
            let members: Vec<Cell> = al
                .nodes
                .iter()
                .filter(|&&n| a.node_parent[n] == container)
                .map(|&n| Cell::Node(n))
                .collect();
            let Some(&first) = members.first() else {
                continue;
            };
            let base = at[&first];
            let mut prev = base;
            for &m in &members[1..] {
                taken.remove(&at[&m]);
                let mut p = at[&m];
                if al.row {
                    p.1 = base.1;
                    p.0 = p.0.max(prev.0 + 1);
                } else {
                    p.0 = base.0;
                    p.1 = p.1.max(prev.1 + 1);
                }
                let d = if al.row { (1, 0) } else { (0, 1) };
                let p = free(&taken, p, d);
                at.insert(m, p);
                taken.insert(p, m);
                prev = p;
            }
        }
        // Columns and rows in use, each as wide and tall as its largest item.
        let mut cols: Vec<i32> = at.values().map(|p| p.0).collect();
        let mut rows: Vec<i32> = at.values().map(|p| p.1).collect();
        cols.sort_unstable();
        cols.dedup();
        rows.sort_unstable();
        rows.dedup();
        // Boxes in a row share a middle line, with the labels hanging below.
        let mut col_w = vec![0.0f64; cols.len()];
        let mut row_box = vec![0.0f64; rows.len()];
        // How far the row reaches below its middle line.
        let mut row_below = vec![0.0f64; rows.len()];
        let index = |v: &[i32], x: i32| v.binary_search(&x).unwrap_or(0);
        for (&c, &(x, y)) in &at {
            let ((w, h), (lw, lh)) = sizes[&c];
            let (i, j) = (index(&cols, x), index(&rows, y));
            col_w[i] = col_w[i].max(w.max(lw));
            row_box[j] = row_box[j].max(h);
            row_below[j] = row_below[j].max(h / 2.0 + lh);
        }
        let row_h: Vec<f64> = row_box
            .iter()
            .zip(&row_below)
            .map(|(b, below)| b / 2.0 + below)
            .collect();
        // The gap after each column and row: wider where a label sits in it. A label goes on an
        // edge's longest run, which for an edge between neighboring columns (or rows) out of
        // facing sides lies in the gap between them.
        let mut gap_x = vec![self.s.gap_x; cols.len().saturating_sub(1)];
        let mut gap_y = vec![self.s.gap_y; rows.len().saturating_sub(1)];
        for &i in within(&self.ports_in, container) {
            let p = &a.ports[i];
            let (lw, lh) = (self.s.label)(i);
            let ends = (
                self.item_in(container, p.from).and_then(|c| at.get(&c)),
                self.item_in(container, p.to).and_then(|c| at.get(&c)),
            );
            let (Some(&u), Some(&v)) = ends else {
                continue;
            };
            let (cu, cv) = (index(&cols, u.0), index(&cols, v.0));
            let (ru, rv) = (index(&rows, u.1), index(&rows, v.1));
            let widen = |gaps: &mut [f64], a: usize, b: usize, need: f64| {
                if a.abs_diff(b) == 1
                    && let Some(g) = gaps.get_mut(a.min(b))
                {
                    *g = g.max(need);
                }
            };
            match (p.from_side.is_x(), p.to_side.is_x()) {
                (true, true) => widen(&mut gap_x, cu, cv, lw),
                (false, false) => {
                    widen(&mut gap_y, ru, rv, lh);
                    // On a straight run down a column, the label spreads across the column.
                    if cu == cv
                        && let Some(w) = col_w.get_mut(cu)
                    {
                        *w = w.max(lw);
                    }
                }
                _ => {}
            }
        }
        let (pad, title) = match container {
            Some(g) => (self.s.pad, (self.s.title)(g)),
            None => (0.0, (0.0, 0.0)),
        };
        let top = pad + title.1;
        let mut xs = Vec::with_capacity(cols.len());
        let mut x = pad;
        for (i, w) in col_w.iter().enumerate() {
            xs.push(x);
            x += w + gap_x.get(i).copied().unwrap_or(0.0);
        }
        let mut ys = Vec::with_capacity(rows.len());
        let mut y = top;
        for (j, h) in row_h.iter().enumerate() {
            ys.push(y);
            y += h + gap_y.get(j).copied().unwrap_or(0.0);
        }
        let grid_w = x - pad;
        let grid_h = y - top;
        // The items are in the middle of a group wider than them for its title.
        let aside = ((title.0 - grid_w) / 2.0).max(0.0);
        let items = cells
            .iter()
            .map(|&c| {
                let (x, y) = at[&c];
                let (i, j) = (index(&cols, x), index(&rows, y));
                let ((w, h), _) = sizes[&c];
                let r = Rect {
                    x: xs[i] + aside + (col_w[i] - w) / 2.0,
                    y: ys[j] + (row_box[j] - h) / 2.0,
                    w,
                    h,
                };
                (c, r)
            })
            .collect();
        Local {
            w: (grid_w + 2.0 * pad).max(title.0 + 2.0 * pad),
            h: grid_h + top + pad,
            items,
        }
    }
}

fn assign(local: &Local, origin: (f64, f64), done: &HashMap<usize, Local>, placed: &mut Placed) {
    for &(c, r) in &local.items {
        let r = Rect {
            x: r.x + origin.0,
            y: r.y + origin.1,
            ..r
        };
        match c {
            Cell::Node(n) => placed.nodes[n] = r,
            Cell::Group(g) => {
                placed.groups[g] = r;
                if let Some(inner) = done.get(&g) {
                    assign(inner, (r.x, r.y), done, placed);
                }
            }
        }
    }
}

/// Places every node and group of `arch`, and routes its edges.
pub fn layout(arch: &Architecture, s: &Sizes) -> Placed {
    let ctx = Ctx::new(arch, s);
    let mut done = HashMap::new();
    let root = ctx.layout(None, &mut done);
    let mut placed = Placed {
        width: root.w,
        height: root.h,
        nodes: vec![Rect::default(); arch.chart.nodes.len()],
        groups: vec![Rect::default(); arch.chart.subgraphs.len()],
        edges: Vec::new(),
    };
    assign(&root, (0.0, 0.0), &done, &mut placed);
    let boxes = Boxes::new(&placed.nodes);
    placed.edges = arch
        .ports
        .iter()
        .map(|p| route(arch, s, &placed, &boxes, p))
        .collect();
    placed
}

/// Boxes by the slabs of one axis they cross: between two box edges, or on one. Boxes that
/// cross one slab overlap on that axis, so they do not overlap on the other, and a line through
/// the slab meets them in order.
struct Slabs {
    /// Every box edge on this axis, sorted, once each.
    cuts: Vec<f64>,
    /// Slab `2j` is before cut `j`, slab `2j + 1` on it. Each holds the boxes that cross it, by
    /// start and end on the other axis, sorted by start, with the furthest end so far.
    slabs: Vec<Vec<(f64, f64, f64, usize)>>,
}

impl Slabs {
    fn new(spans: impl Iterator<Item = (f64, f64, f64, f64)> + Clone) -> Slabs {
        let mut cuts: Vec<f64> = spans.clone().flat_map(|(lo, hi, _, _)| [lo, hi]).collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        let mut slabs = vec![Vec::new(); 2 * cuts.len() + 1];
        let cut = |x: f64| cuts.partition_point(|&c| c < x);
        for (i, (lo, hi, start, end)) in spans.enumerate() {
            // From the slab after `lo` to the one before `hi`.
            for slab in slabs.iter_mut().take(2 * cut(hi) + 1).skip(2 * cut(lo) + 2) {
                slab.push((start, end, 0.0, i));
            }
        }
        for slab in &mut slabs {
            slab.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut reach = f64::NEG_INFINITY;
            for e in slab.iter_mut() {
                reach = reach.max(e.1);
                e.2 = reach;
            }
        }
        Slabs { cuts, slabs }
    }

    /// Whether a line at `x` on this axis, from `y0` to `y1` on the other, runs through the
    /// inside of a box that `skip` does not name.
    fn hits(&self, x: f64, y0: f64, y1: f64, skip: impl Fn(usize) -> bool) -> bool {
        let j = self.cuts.partition_point(|&c| c < x);
        let on = self.cuts.get(j) == Some(&x);
        let Some(slab) = self.slabs.get(2 * j + usize::from(on)) else {
            return false;
        };
        let end = slab.partition_point(|e| e.0 < y1);
        slab[..end]
            .iter()
            .rev()
            .take_while(|e| e.2 > y0)
            .any(|e| e.1 > y0 && !skip(e.3))
    }
}

/// Node boxes, indexed for asking which an edge segment runs through.
struct Boxes<'a> {
    nodes: &'a [Rect],
    /// For vertical segments, by x; for horizontal ones, by y.
    by_x: Slabs,
    by_y: Slabs,
}

impl<'a> Boxes<'a> {
    fn new(nodes: &'a [Rect]) -> Boxes<'a> {
        Boxes {
            nodes,
            by_x: Slabs::new(nodes.iter().map(|r| (r.x, r.right(), r.y, r.bottom()))),
            by_y: Slabs::new(nodes.iter().map(|r| (r.y, r.bottom(), r.x, r.right()))),
        }
    }

    /// Whether the segment from `u` to `v` runs through a node `skip` does not name.
    fn blocked(&self, u: Xy, v: Xy, skip: impl Fn(usize) -> bool) -> bool {
        let (x0, x1) = (u.0.min(v.0), u.0.max(v.0));
        let (y0, y1) = (u.1.min(v.1), u.1.max(v.1));
        if x0 == x1 {
            self.by_x.hits(x0, y0, y1, skip)
        } else if y0 == y1 {
            self.by_y.hits(y0, x0, x1, skip)
        } else {
            self.nodes
                .iter()
                .enumerate()
                .any(|(i, r)| !skip(i) && x0 < r.right() && x1 > r.x && y0 < r.bottom() && y1 > r.y)
        }
    }
}

/// An edge's path: out of one side, with one or two turns, into the other.
fn route(
    arch: &Architecture,
    s: &Sizes,
    placed: &Placed,
    boxes: &Boxes,
    p: &super::Port,
) -> (Vec<(f64, f64)>, (f64, f64)) {
    let end = |n: usize, side: Side, group: bool| -> (f64, f64) {
        let node = placed.nodes[n];
        match arch.node_parent[n].filter(|_| group) {
            Some(g) => {
                let r = placed.groups[g];
                let (cx, cy) = node.center();
                match side {
                    Side::Left => (r.x, cy),
                    Side::Right => (r.right(), cy),
                    Side::Top => (cx, r.y),
                    Side::Bottom => (cx, r.bottom()),
                }
            }
            // Below a node is its label; the edge starts under it.
            None if side == Side::Bottom => {
                let (_, (_, lh)) = (s.node)(n);
                let (x, y) = node.port(side);
                (x, y + lh)
            }
            None => node.port(side),
        }
    };
    let a = end(p.from, p.from_side, p.from_group);
    let b = end(p.to, p.to_side, p.to_group);
    // Whether the segment from `u` to `v` (one axis) runs through a node other than the ends.
    let blocked = |u: (f64, f64), v: (f64, f64)| boxes.blocked(u, v, |i| i == p.from || i == p.to);
    // The middle turn, or one in the gap beside either end when the middle one runs through a
    // node.
    let turn = |mid: f64, near_a: f64, near_b: f64, path: &dyn Fn(f64) -> Vec<(f64, f64)>| {
        [mid, near_a, near_b]
            .into_iter()
            .find(|&t| !path(t).windows(2).any(|w| blocked(w[0], w[1])))
            .unwrap_or(mid)
    };
    let toward = |from: f64, to: f64, gap: f64| from + (to - from).signum() * gap / 2.0;
    let points = match (p.from_side.is_x(), p.to_side.is_x()) {
        (true, true) if a.1 == b.1 => vec![a, b],
        (true, true) => {
            let path = |mx: f64| vec![a, (mx, a.1), (mx, b.1), b];
            let mx = turn(
                (a.0 + b.0) / 2.0,
                toward(a.0, b.0, s.gap_x),
                toward(b.0, a.0, s.gap_x),
                &path,
            );
            path(mx)
        }
        (false, false) if a.0 == b.0 => vec![a, b],
        (false, false) => {
            let path = |my: f64| vec![a, (a.0, my), (b.0, my), b];
            let my = turn(
                (a.1 + b.1) / 2.0,
                toward(a.1, b.1, s.gap_y),
                toward(b.1, a.1, s.gap_y),
                &path,
            );
            path(my)
        }
        (true, false) => vec![a, (b.0, a.1), b],
        (false, true) => vec![a, (a.0, b.1), b],
    };
    let mid = points
        .windows(2)
        .max_by(|x, y| {
            let len = |s: &[(f64, f64)]| (s[1].0 - s[0].0).abs() + (s[1].1 - s[0].1).abs();
            len(x).total_cmp(&len(y))
        })
        .map_or(a, |s| ((s[0].0 + s[1].0) / 2.0, (s[0].1 + s[1].1) / 2.0));
    (points, mid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{self, Diagram};

    fn placed(src: &str) -> (Architecture, Placed) {
        let Diagram::Architecture(a) = diagram::lower(src).diagram else {
            panic!("not an architecture diagram")
        };
        // A label needs a cell across and down per character.
        let label = |e: usize| {
            let n = a.chart.edges[e].label.as_ref().map_or(0, |l| l.text.len());
            (n as f64, n as f64)
        };
        let sizes = Sizes {
            node: &|_| ((10.0, 10.0), (0.0, 0.0)),
            title: &|_| (0.0, 2.0),
            label: &label,
            gap_x: 4.0,
            gap_y: 4.0,
            pad: 1.0,
        };
        let p = layout(&a, &sizes);
        (a, p)
    }

    #[test]
    fn steps_follow_the_sides() {
        assert_eq!(step(Side::Right, Side::Left), (1, 0));
        assert_eq!(step(Side::Left, Side::Right), (-1, 0));
        assert_eq!(step(Side::Bottom, Side::Top), (0, 1));
        assert_eq!(step(Side::Top, Side::Bottom), (0, -1));
        assert_eq!(step(Side::Top, Side::Left), (1, -1));
        assert_eq!(step(Side::Right, Side::Top), (1, 1));
    }

    /// Two neighbors wanted on the same side: the second goes below, and its edge turns in the
    /// gap instead of running through the first.
    #[test]
    fn crowded_sides_are_routed_around() {
        let (_, p) =
            placed("architecture-beta\nservice a\nservice b\nservice c\nb:L -- R:a\na:R -- L:c\n");
        let (a, b, c) = (p.nodes[0], p.nodes[1], p.nodes[2]);
        assert_eq!(b.y, a.y);
        assert!(c.y > a.y && c.x > a.x, "{c:?}");
        let path = &p.edges[1].0;
        for w in path.windows(2) {
            let (x0, x1) = (w[0].0.min(w[1].0), w[0].0.max(w[1].0));
            let (y0, y1) = (w[0].1.min(w[1].1), w[0].1.max(w[1].1));
            let hits = x0 < b.right() && x1 > b.x && y0 < b.bottom() && y1 > b.y;
            assert!(!hits, "{path:?} crosses {b:?}");
        }
    }

    #[test]
    fn edges_place_neighbors() {
        let (_, p) =
            placed("architecture-beta\nservice a\nservice b\nservice c\na:R -- L:b\nb:B -- T:c\n");
        let (a, b, c) = (p.nodes[0], p.nodes[1], p.nodes[2]);
        assert_eq!((a.x, a.y), (0.0, 0.0));
        assert_eq!((b.x, b.y), (14.0, 0.0));
        assert_eq!((c.x, c.y), (14.0, 14.0));
        assert_eq!(p.edges[0].0, [(10.0, 5.0), (14.0, 5.0)]);
        assert_eq!((p.width, p.height), (24.0, 24.0));
    }

    #[test]
    fn groups_hold_their_items() {
        let (_, p) = placed(
            "architecture-beta\ngroup g\nservice a in g\nservice b in g\nservice c\n\
             a:R -- L:b\nc:L -- R:b{group}\n",
        );
        let g = p.groups[0];
        for i in [0, 1] {
            let r = p.nodes[i];
            assert!(r.x >= g.x && r.right() <= g.right() && r.y >= g.y + 2.0);
        }
        assert!(p.nodes[2].x > g.right());
        // The edge ends at the group's side, level with `b`.
        let path = &p.edges[1].0;
        assert_eq!(path.last().unwrap().0, g.right());
    }

    /// The slab index answers as checking every box does.
    #[test]
    fn indexed_boxes_match_a_scan() {
        let mut seed = 3u64;
        let mut rand = |m: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((seed >> 33) % m) as f64
        };
        for _ in 0..50 {
            // A grid of boxes with shared edges, some of them empty.
            let nodes: Vec<Rect> = (0..30)
                .map(|_| Rect {
                    x: 4.0 * rand(6),
                    y: 4.0 * rand(6),
                    w: 2.0 * rand(4),
                    h: 2.0 * rand(4),
                })
                .collect();
            let boxes = Boxes::new(&nodes);
            for _ in 0..200 {
                let u = (rand(26), rand(26));
                let v = if rand(2) == 0.0 {
                    (u.0, rand(26))
                } else {
                    (rand(26), u.1)
                };
                let skip = |i: usize| i == 3;
                let (x0, x1) = (u.0.min(v.0), u.0.max(v.0));
                let (y0, y1) = (u.1.min(v.1), u.1.max(v.1));
                let scan = nodes.iter().enumerate().any(|(i, r)| {
                    !skip(i) && x0 < r.right() && x1 > r.x && y0 < r.bottom() && y1 > r.y
                });
                assert_eq!(boxes.blocked(u, v, skip), scan, "{u:?} {v:?} {nodes:?}");
            }
        }
    }

    /// Many neighbors on one side of a hub: each is pushed below the last without walking past
    /// all of them, and each edge is checked against the boxes near it only.
    #[test]
    fn a_crowded_hub_lays_out_quickly() {
        let n = 8000;
        let mut src = String::from("architecture-beta\nservice hub\n");
        for i in 0..n {
            src.push_str(&format!("service s{i}\n"));
        }
        for i in 0..n {
            src.push_str(&format!("hub:R -- L:s{i}\n"));
        }
        let start = cpu_time::ThreadTime::now();
        let (_, p) = placed(&src);
        assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
        // One column right of the hub, one row each.
        assert_eq!(p.nodes.len(), n + 1);
        for (i, node) in p.nodes[1..].iter().enumerate() {
            assert_eq!((node.x, node.y), (14.0, 14.0 * i as f64));
        }
    }

    /// A label wider than the gap widens the column (or row) gap its edge crosses, and only
    /// that one.
    #[test]
    fn labels_widen_their_gap() {
        let (_, p) = placed(
            "architecture-beta\nservice a\nservice b\nservice c\nservice d\n\
             a:R -[a long label]- L:b\nb:R -- L:c\nc:B -[sixteen chars ab]- T:d\n",
        );
        let [a, b, c, d] = [0, 1, 2, 3].map(|i| p.nodes[i]);
        assert_eq!(b.x - a.right(), 12.0);
        assert_eq!(d.y - c.bottom(), 16.0);
        // The column of `c` and `d` is as wide as the label down it, 16 rather than 10.
        assert_eq!(c.x - b.right(), 4.0 + 3.0);
        assert_eq!(p.width, c.right() + 3.0);
        assert_eq!(p.edges[0].0, [(10.0, 5.0), (22.0, 5.0)]);
    }

    /// The label of a service beside a taller group takes no space below the group.
    #[test]
    fn rows_are_as_tall_as_their_items() {
        let src = "architecture-beta\ngroup g\nservice a in g\nservice b in g\nservice c\n\
                   a:B -- T:b\na:R -- L:c\n";
        let Diagram::Architecture(a) = diagram::lower(src).diagram else {
            panic!("not an architecture diagram")
        };
        let sizes = Sizes {
            node: &|_| ((10.0, 10.0), (0.0, 2.0)),
            title: &|_| (0.0, 2.0),
            label: &|_| (0.0, 0.0),
            gap_x: 4.0,
            gap_y: 4.0,
            pad: 1.0,
        };
        let p = layout(&a, &sizes);
        assert!(p.nodes[2].bottom() + 2.0 < p.groups[0].bottom());
        assert_eq!(p.height, p.groups[0].bottom());
    }

    /// An item is in the middle of a group its title makes wider, so an edge to it from above
    /// goes straight.
    #[test]
    fn items_are_centered_under_a_wide_title() {
        let src = "architecture-beta\ngroup g\nservice a\nservice b in g\na:B -- T:b\n";
        let Diagram::Architecture(a) = diagram::lower(src).diagram else {
            panic!("not an architecture diagram")
        };
        let sizes = Sizes {
            node: &|_| ((10.0, 10.0), (0.0, 0.0)),
            title: &|_| (40.0, 2.0),
            label: &|_| (0.0, 0.0),
            gap_x: 4.0,
            gap_y: 4.0,
            pad: 1.0,
        };
        let p = layout(&a, &sizes);
        let g = p.groups[0];
        assert_eq!((g.x, g.w), (0.0, 42.0));
        assert_eq!((p.nodes[1].x, p.nodes[1].right()), (16.0, 26.0));
        assert_eq!(p.edges[0].0.len(), 2, "{:?}", p.edges[0]);
    }

    #[test]
    fn align_makes_a_row() {
        let (_, p) = placed(
            "architecture-beta\nservice a\nservice b\nservice c\na:B -- T:b\na:B -- T:c\n\
             align row b c\n",
        );
        assert_eq!(p.nodes[1].y, p.nodes[2].y);
        assert!(p.nodes[1].x < p.nodes[2].x);
    }
}
