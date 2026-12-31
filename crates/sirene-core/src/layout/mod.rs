//! Layered layout of compound graphs into integer cells (LAYOUT-*).

mod order;
mod position;
mod rank;
mod route;

use std::collections::{HashMap, HashSet};

use crate::flowchart::{Compass, Direction, EdgeOrder, RankEnd};
use crate::profile::Phase;
use position::{Link, Span};
use rank::RankEdge;
use route::Jog;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}

impl Size {
    pub fn new(w: i32, h: i32) -> Self {
        Self { w, h }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Cells `x..x+w` by `y..y+h` (LAYOUT-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// The last column, saturating at the ends of `i32`.
    pub fn right(&self) -> i32 {
        last(self.x, self.w)
    }

    /// The last row, saturating at the ends of `i32`.
    pub fn bottom(&self) -> i32 {
        last(self.y, self.h)
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }

    /// Whether `p` lies on the outermost row or column.
    pub fn on_border(&self, p: Point) -> bool {
        self.contains(p)
            && (p.x == self.x || p.x == self.right() || p.y == self.y || p.y == self.bottom())
    }

    fn translate(self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
}

/// `start + len - 1`, in i64 so a box drawn from sizes past `i32` does not overflow.
fn last(start: i32, len: i32) -> i32 {
    let end = i64::from(start) + i64::from(len) - 1;
    end.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// An edge endpoint or layout item: a node or a cluster, by index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    Node(usize),
    Cluster(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeSpec {
    pub size: Size,
    /// The cluster directly containing the node.
    pub parent: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterSpec {
    pub parent: Option<usize>,
    pub direction: Option<Direction>,
    /// Size of the title, whose rect starts on the top border row; empty for no title.
    pub title: Size,
    /// A top-level cluster laid out as a lane (LAYOUT-12): its items join the diagram's ranks,
    /// and it is a band across the whole diagram along the flow, beside the other lanes.
    pub lane: bool,
}

/// The longest `EdgeSpec::min_len` the layout reads.
pub const MAX_MIN_LEN: u32 = 100;

/// The most ranks that edges may pass through, summed over every edge and every container
/// (LAYOUT-5): each takes an element, and a few long edges between many ranks would otherwise
/// take time and memory in their product. Past it, layout fails.
const MAX_DUMMIES: usize = 500_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeSpec {
    pub from: Item,
    pub to: Item,
    /// Minimum length in ranks; 0 lets the ends share a rank. More than `MAX_MIN_LEN` counts as
    /// `MAX_MIN_LEN`.
    pub min_len: u32,
    pub label: Option<Size>,
    /// The room a label beside each end takes, with its distance from the line and the end;
    /// empty for none (LAYOUT-7, LAYOUT-8).
    pub ends: [Size; 2],
    /// How much of the route is to be straight and clear of its label at each end, for its
    /// arrowhead (LAYOUT-8).
    pub leads: [i32; 2],
    /// How wide the arrowhead at each end is, across the line; 0 for none, or for one its node
    /// does not grow for (LAYOUT-7).
    pub heads: [i32; 2],
    /// Whether the edge ranks its ends (LAYOUT-4); when false they are ranked as if it were
    /// absent, and it may run up or along a rank.
    pub constraint: bool,
    /// Where on a node end the edge attaches (LAYOUT-7): a compass point's part along the
    /// rank puts its port before or after the others on that side.
    pub ports: [Option<Compass>; 2],
    /// Where on a node end the edge attaches, in cells from the start of the side it joins: the
    /// node's top when its container runs left-right or right-left, else its left edge
    /// (LAYOUT-7); this wins over `ports`.
    pub anchors: [Option<i32>; 2],
}

/// A box placed beside a node or a cluster, in the same rank (LANGS-3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSpec {
    pub target: Item,
    pub size: Size,
    /// On the cross axis's far side (right, or below in a horizontal container) rather than
    /// its near side.
    pub after: bool,
}

/// Layout input. Endpoint and parent indexes must be in range.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Graph {
    pub direction: Direction,
    pub nodes: Vec<NodeSpec>,
    pub clusters: Vec<ClusterSpec>,
    pub edges: Vec<EdgeSpec>,
    pub notes: Vec<NoteSpec>,
    /// Groups of nodes that share a rank (LAYOUT-4). Only the nodes directly in one container
    /// are grouped: a group's nodes in different containers form a group per container.
    pub same_rank: Vec<Vec<usize>>,
    /// Groups of nodes ranked first or last (LAYOUT-4), per container as `same_rank` groups
    /// are.
    pub end_ranks: Vec<(RankEnd, Vec<usize>)>,
    /// Nodes whose edges of one direction keep their input order along the rank (LAYOUT-5).
    pub ordering: Vec<(usize, EdgeOrder)>,
    /// Groups of nodes whose edges to each other are kept straight before others (LAYOUT-6).
    /// A node in two groups is in the last.
    pub groups: Vec<Vec<usize>>,
}

/// Spacing for one orientation, in canonical terms: the cross axis runs along a rank and the
/// main axis runs from rank to rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spacing {
    /// Cross-axis gap between items in a rank.
    pub node_gap: i32,
    /// Cross-axis gap between two edge dummies.
    pub edge_gap: i32,
    /// Minimum main-axis gap between ranks. Edges span at least two ranks, so the gap between
    /// adjacent nodes is at least twice this.
    pub rank_gap: i32,
    /// Main-axis distance between tracks in a gap.
    pub track_gap: i32,
    pub cluster_cross_pad: i32,
    pub cluster_main_pad: i32,
    /// Ports keep this distance from a side's corners when the side is wide enough.
    pub port_inset: i32,
    /// How far a self-loop extends from its item.
    pub loop_size: i32,
    /// How far a turn reaches into the run after it, past the straight run an edge needs at its
    /// end (`EdgeSpec::leads`).
    pub turn: i32,
    /// Distance of a self-loop's ends from the item's upstream and downstream sides.
    pub loop_inset: i32,
    /// Main-axis gap between two self-loops of one item.
    pub loop_gap: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Spacing for top-bottom and bottom-top containers.
    pub vertical: Spacing,
    /// Spacing for left-right and right-left containers.
    pub horizontal: Spacing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// Orthogonal path from the source's border to the target's border.
    pub points: Vec<Point>,
    pub label: Option<Rect>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layout {
    pub size: Size,
    pub nodes: Vec<Rect>,
    pub clusters: Vec<Rect>,
    /// Title rect per cluster, `None` when the title is empty.
    pub titles: Vec<Option<Rect>>,
    /// `None` for unroutable edges (LAYOUT-10).
    pub edges: Vec<Option<Route>>,
    /// One rect per note, in input order.
    pub notes: Vec<Rect>,
}

/// Segment indices per element: those leaving it downward and those reaching it from above.
struct Incident {
    down: Vec<Vec<usize>>,
    up: Vec<Vec<usize>>,
}

/// Lays out `graph`.
pub fn layout(graph: &Graph, config: &Config) -> crate::Result<Layout> {
    let _phase = Phase::start("layout");
    let valid = |item: Item| match item {
        Item::Node(n) => n < graph.nodes.len(),
        Item::Cluster(c) => c < graph.clusters.len(),
    };
    for (i, edge) in graph.edges.iter().enumerate() {
        if !valid(edge.from) || !valid(edge.to) {
            return Err(crate::Error::new(format!(
                "edge {i} has an unknown endpoint"
            )));
        }
    }
    let start = log::log_enabled!(log::Level::Debug)
        .then(crate::profile::now)
        .flatten();
    let out = Builder::new(graph, config).run()?;
    log::debug!(
        "laid out {} nodes, {} clusters, {} edges ({} routed) in {}x{} cells, {:.1?}",
        graph.nodes.len(),
        graph.clusters.len(),
        graph.edges.len(),
        out.edges.iter().filter(|e| e.is_some()).count(),
        out.size.w,
        out.size.h,
        start.map(|s| s.elapsed()).unwrap_or_default()
    );
    Ok(out)
}

fn horizontal(d: Direction) -> bool {
    matches!(d, Direction::LeftRight | Direction::RightLeft)
}

/// Converts between real and canonical sizes (they differ by a swap for horizontal directions).
fn swap_if(d: Direction, s: Size) -> Size {
    if horizontal(d) {
        Size::new(s.h, s.w)
    } else {
        s
    }
}

/// Maps a canonical cell of an area `h` cells tall into direction `d`.
fn to_real(d: Direction, h: i32, p: Point) -> Point {
    match d {
        Direction::TopBottom => p,
        Direction::BottomTop => Point::new(p.x, h - 1 - p.y),
        Direction::LeftRight => Point::new(p.y, p.x),
        Direction::RightLeft => Point::new(h - 1 - p.y, p.x),
    }
}

fn rect_to_real(d: Direction, h: i32, r: Rect) -> Rect {
    let a = to_real(d, h, Point::new(r.x, r.y));
    let b = to_real(d, h, Point::new(r.right(), r.bottom()));
    Rect::new(
        a.x.min(b.x),
        a.y.min(b.y),
        (a.x - b.x).abs() + 1,
        (a.y - b.y).abs() + 1,
    )
}

/// Canonical side of a cluster: `Top` is upstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Top,
    Bottom,
}

/// Where an edge crosses a cluster's border.
#[derive(Debug, Clone, Copy)]
struct Proxy {
    edge: usize,
    side: Side,
    /// The item inside the cluster the edge continues to; `None` when the edge ends at the
    /// cluster itself.
    inner: Option<Item>,
    /// Position of this route piece in the edge's full route.
    key: i32,
}

#[derive(Debug, Clone)]
enum Class {
    Unroutable,
    Loop,
    /// An edge between two items of the innermost scope holding both endpoints.
    Normal {
        /// Clusters strictly inside the scope that contain each endpoint, outermost first.
        from_chain: Vec<usize>,
        to_chain: Vec<usize>,
    },
}

#[derive(Debug, Default)]
struct Scope {
    items: Vec<Item>,
    /// `(edge, from item, to item)` for edges between items of this scope.
    edges: Vec<(usize, Item, Item)>,
    /// `(edge, item)` for self-loops on items of this scope.
    loops: Vec<(usize, Item)>,
    proxies: Vec<Proxy>,
    ranks: HashMap<Item, i32>,
}

/// A laid-out container in its own real coordinates.
#[derive(Debug, Default)]
struct Placed {
    size: Size,
    nodes: Vec<(usize, Rect)>,
    clusters: Vec<(usize, Rect)>,
    /// Route pieces, each from its upper end to its lower end.
    pieces: Vec<(usize, i32, Vec<Point>)>,
    labels: Vec<(usize, Rect)>,
    loops: Vec<(usize, Vec<Point>, Option<Rect>)>,
    notes: Vec<(usize, Rect)>,
    title: Option<Rect>,
    /// Title rects of the lanes, in the diagram.
    lane_titles: Vec<(usize, Rect)>,
    /// Canonical cross offset of each border crossing from the block's anchor.
    ports: HashMap<(usize, Side), i32>,
    /// Edge dummies and labels placed between the ends of route pieces (see `MAX_DUMMIES`).
    dummies: usize,
}

struct Builder<'a> {
    graph: &'a Graph,
    config: &'a Config,
    cluster_parent: Vec<Option<usize>>,
    node_parent: Vec<Option<usize>>,
    /// Scope 0 is the diagram; scope `c + 1` is cluster `c`.
    scopes: Vec<Scope>,
    classes: Vec<Class>,
    directions: Vec<Direction>,
    reversed: Vec<bool>,
    /// Edges whose ends share a rank: they run along it rather than across.
    flat: Vec<bool>,
    /// Lane clusters in input order.
    lanes: Vec<usize>,
    /// The position in `lanes` of each cluster that is a lane.
    lane_of: Vec<Option<usize>>,
    /// The position in `lanes` of each diagram-scope item that is in a lane.
    item_lane: HashMap<Item, usize>,
    /// For each edge, whether it joins two nodes of one group (LAYOUT-6); empty without groups.
    heavy: Vec<bool>,
    /// For each node, the `ordering` of its edges (LAYOUT-5); empty without orderings.
    edge_order: Vec<Option<EdgeOrder>>,
    /// Notes per scope, in input order (filled by `structure`).
    scope_notes: Vec<Vec<usize>>,
    /// Clusters that a routed edge ends at (filled by `structure`).
    edge_end: Vec<bool>,
    /// The self-loops of each item that has any (filled by `structure`).
    item_loops: HashMap<Item, Loops>,
}

/// The self-loops of one item.
#[derive(Debug, Clone, Copy)]
struct Loops {
    count: usize,
    /// The main-axis size that holds them one after another.
    main: i32,
    /// Whether one has a label at an end.
    ends: bool,
}

impl<'a> Builder<'a> {
    fn new(graph: &'a Graph, config: &'a Config) -> Self {
        let nc = graph.clusters.len();
        let mut cluster_parent: Vec<Option<usize>> = graph
            .clusters
            .iter()
            .map(|c| c.parent.filter(|&p| p < nc))
            .collect();
        for c in 0..nc {
            let mut current = cluster_parent[c];
            let mut steps = 0;
            while let Some(p) = current {
                steps += 1;
                if p == c || steps > nc {
                    cluster_parent[c] = None;
                    break;
                }
                current = cluster_parent[p];
            }
        }
        let mut node_parent: Vec<Option<usize>> = graph
            .nodes
            .iter()
            .map(|n| n.parent.filter(|&p| p < nc))
            .collect();
        // A lane's items move up into the diagram, remembering their lane.
        let lanes: Vec<usize> = (0..nc)
            .filter(|&c| graph.clusters[c].lane && cluster_parent[c].is_none())
            .collect();
        let mut lane_of = vec![None; nc];
        for (i, &c) in lanes.iter().enumerate() {
            lane_of[c] = Some(i);
        }
        let mut item_lane = HashMap::new();
        let lane_index = |p: Option<usize>| p.and_then(|p| lane_of.get(p).copied().flatten());
        for (n, parent) in node_parent.iter_mut().enumerate() {
            if let Some(i) = lane_index(*parent) {
                item_lane.insert(Item::Node(n), i);
                *parent = None;
            }
        }
        for (c, parent) in cluster_parent.iter_mut().enumerate() {
            if let Some(i) = lane_index(*parent) {
                item_lane.insert(Item::Cluster(c), i);
                *parent = None;
            }
        }
        let mut edge_order = Vec::new();
        if !graph.ordering.is_empty() {
            edge_order = vec![None; graph.nodes.len()];
            for &(n, o) in &graph.ordering {
                if let Some(slot) = edge_order.get_mut(n) {
                    *slot = Some(o);
                }
            }
        }
        Builder {
            graph,
            config,
            cluster_parent,
            node_parent,
            scopes: (0..=nc).map(|_| Scope::default()).collect(),
            classes: Vec::new(),
            directions: vec![graph.direction; nc + 1],
            reversed: vec![false; graph.edges.len()],
            flat: vec![false; graph.edges.len()],
            lanes,
            lane_of,
            item_lane,
            heavy: grouped_edges(graph),
            edge_order,
            scope_notes: vec![Vec::new(); nc + 1],
            edge_end: vec![false; nc],
            item_loops: HashMap::new(),
        }
    }

    fn is_lane(&self, item: Item) -> bool {
        matches!(item, Item::Cluster(c) if self.lane_of.get(c).is_some_and(Option::is_some))
    }

    fn parent(&self, item: Item) -> Option<usize> {
        match item {
            Item::Node(n) => self.node_parent[n],
            Item::Cluster(c) => self.cluster_parent[c],
        }
    }

    /// Clusters containing `item`, outermost first.
    fn path(&self, item: Item) -> Vec<usize> {
        let mut path = Vec::new();
        let mut current = self.parent(item);
        while let Some(c) = current {
            path.push(c);
            current = self.cluster_parent[c];
        }
        path.reverse();
        path
    }

    fn run(mut self) -> crate::Result<Layout> {
        self.structure();
        self.rank_scopes();
        self.add_proxies();
        let order = self.bottom_up();
        let mut placed: Vec<Option<Placed>> = (0..self.scopes.len()).map(|_| None).collect();
        let mut budget = MAX_DUMMIES;
        for &s in &order {
            // A lane is placed with the diagram.
            let p = if s > 0 && self.is_lane(Item::Cluster(s - 1)) {
                Placed::default()
            } else {
                Placer::new(&self, s, &placed, budget).run()?
            };
            budget = budget.saturating_sub(p.dummies);
            placed[s] = Some(p);
        }
        let placed = placed
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                p.ok_or_else(|| crate::Error::new(format!("layout scope {i} was not placed")))
            })
            .collect::<crate::Result<Vec<_>>>()?;
        Ok(self.compose(&order, &placed))
    }

    /// Classifies edges, fills scopes, and resolves directions (LAYOUT-2, LAYOUT-3).
    fn structure(&mut self) {
        for (n, _) in self.graph.nodes.iter().enumerate() {
            let s = self.node_parent[n].map_or(0, |c| c + 1);
            self.scopes[s].items.push(Item::Node(n));
        }
        for c in 0..self.graph.clusters.len() {
            if self.is_lane(Item::Cluster(c)) {
                continue;
            }
            let s = self.cluster_parent[c].map_or(0, |p| p + 1);
            self.scopes[s].items.push(Item::Cluster(c));
        }
        let mut crossed = vec![false; self.graph.clusters.len()];
        for (e, spec) in self.graph.edges.iter().enumerate() {
            let class = if self.is_lane(spec.from) || self.is_lane(spec.to) {
                Class::Unroutable
            } else if spec.from == spec.to {
                let scope = self.parent(spec.from).map_or(0, |c| c + 1);
                self.scopes[scope].loops.push((e, spec.from));
                Class::Loop
            } else {
                let a = self.path(spec.from);
                let b = self.path(spec.to);
                let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
                let at =
                    |path: &[usize], end: Item| path.get(common).map_or(end, |&c| Item::Cluster(c));
                let (from, to) = (at(&a, spec.from), at(&b, spec.to));
                if from == to {
                    Class::Unroutable
                } else {
                    let scope = if common == 0 { 0 } else { a[common - 1] + 1 };
                    self.scopes[scope].edges.push((e, from, to));
                    // A cluster that is itself an endpoint keeps its direction; only the
                    // clusters an edge enters or leaves from inside lose it.
                    for c in a[common..].iter().chain(&b[common..]).copied() {
                        crossed[c] = true;
                    }
                    for end in [spec.from, spec.to] {
                        if let Item::Cluster(c) = end
                            && let Some(slot) = self.edge_end.get_mut(c)
                        {
                            *slot = true;
                        }
                    }
                    Class::Normal {
                        from_chain: a[common..].to_vec(),
                        to_chain: b[common..].to_vec(),
                    }
                }
            };
            self.classes.push(class);
        }
        for (k, note) in self.graph.notes.iter().enumerate() {
            let known = match note.target {
                Item::Node(i) => i < self.graph.nodes.len(),
                Item::Cluster(c) => c < self.graph.clusters.len(),
            };
            if known {
                let s = self.parent(note.target).map_or(0, |c| c + 1);
                self.scope_notes[s].push(k);
            }
        }
        // Parents before children.
        let mut clusters: Vec<usize> = (0..self.graph.clusters.len()).collect();
        clusters.sort_by_key(|&c| self.path(Item::Cluster(c)).len());
        for c in clusters {
            let parent = self.cluster_parent[c].map_or(0, |p| p + 1);
            let own = self.graph.clusters[c].direction.filter(|_| !crossed[c]);
            self.directions[c + 1] = own.unwrap_or(self.directions[parent]);
        }
        for s in 0..self.scopes.len() {
            let sp = self.spacing(s);
            for k in 0..self.scopes[s].loops.len() {
                let (e, item) = self.scopes[s].loops[k];
                let span = self.loop_span(s, e);
                let ends = self.graph.edges[e].ends != [Size::default(); 2];
                let of = self.item_loops.entry(item).or_insert(Loops {
                    count: 0,
                    main: 2 * sp.loop_inset - sp.loop_gap,
                    ends: false,
                });
                of.count += 1;
                of.main += span + sp.loop_gap;
                of.ends |= ends;
            }
        }
    }

    /// The spacing of scope `s`, in its canonical frame.
    fn spacing(&self, s: usize) -> Spacing {
        if horizontal(self.directions[s]) {
            self.config.horizontal
        } else {
            self.config.vertical
        }
    }

    /// How far self-loop `e` in scope `s` extends from its item, and the least distance between
    /// its ends: enough for the labels at its ends, which are inside it (LAYOUT-9).
    fn loop_size(&self, s: usize, e: usize) -> (i32, i32) {
        let least = self.spacing(s).loop_size;
        let [a, b] = (self.graph.edges[e].ends).map(|end| swap_if(self.directions[s], end));
        (least.max(a.w).max(b.w), least.max(a.h + b.h))
    }

    /// The main-axis room of self-loop `e` in scope `s` among several on one item (LAYOUT-9): its
    /// own, or its label's when that is longer.
    fn loop_span(&self, s: usize, e: usize) -> i32 {
        let label = self.graph.edges[e].label.unwrap_or_default();
        let main = swap_if(self.directions[s], label).h;
        main.max(self.loop_size(s, e).1 + 1)
    }

    /// The main-axis size `item` needs for its self-loops; 0 when one of any length does.
    fn loops_main(&self, item: Item) -> i32 {
        (self.item_loops.get(&item))
            .filter(|l| l.count > 1 || l.ends)
            .map_or(0, |l| l.main)
    }

    /// The first node in each cluster or its descendants; `usize::MAX` for a cluster without one.
    fn first_nodes(&self) -> Vec<usize> {
        let mut first = vec![usize::MAX; self.graph.clusters.len()];
        for n in 0..self.graph.nodes.len() {
            let mut current = self.node_parent[n];
            // A cluster already set has its ancestors set to an earlier node.
            while let Some(c) = current.filter(|&c| first[c] == usize::MAX) {
                first[c] = n;
                current = self.cluster_parent[c];
            }
        }
        first
    }

    /// Each group's nodes per scope they are directly in, in group order: for scope `s`, the
    /// groups with a node there, as `(group, nodes)`.
    fn groups_by_scope<'g>(
        &self,
        groups: impl Iterator<Item = &'g [usize]>,
    ) -> Vec<Vec<(usize, Vec<usize>)>> {
        let mut out: Vec<Vec<(usize, Vec<usize>)>> = vec![Vec::new(); self.scopes.len()];
        for (g, group) in groups.enumerate() {
            for &n in group {
                let Some(parent) = self.node_parent.get(n) else {
                    continue;
                };
                let list = &mut out[parent.map_or(0, |c| c + 1)];
                match list.last_mut() {
                    Some((last, nodes)) if *last == g => nodes.push(n),
                    _ => list.push((g, vec![n])),
                }
            }
        }
        out
    }

    fn rank_scopes(&mut self) {
        let first = self.first_nodes();
        let mut same_by_scope =
            self.groups_by_scope(self.graph.same_rank.iter().map(Vec::as_slice));
        let mut ends_by_scope =
            self.groups_by_scope(self.graph.end_ranks.iter().map(|(_, g)| g.as_slice()));
        for s in 0..self.scopes.len() {
            let scope = &self.scopes[s];
            let index: HashMap<Item, usize> = scope
                .items
                .iter()
                .enumerate()
                .map(|(i, &it)| (it, i))
                .collect();
            let edges: Vec<RankEdge> = scope
                .edges
                .iter()
                .filter(|&&(e, _, _)| self.graph.edges[e].constraint)
                .map(|&(e, from, to)| RankEdge {
                    from: index[&from],
                    to: index[&to],
                    len: 2 * self.graph.edges[e].min_len.min(MAX_MIN_LEN) as i32,
                })
                .collect();
            // Each group's nodes directly in this scope; groups without one are left out, which
            // ranks the same.
            let local = |group: Vec<usize>| -> Vec<usize> {
                group
                    .into_iter()
                    .filter_map(|n| index.get(&Item::Node(n)).copied())
                    .collect()
            };
            let same: Vec<Vec<usize>> = std::mem::take(&mut same_by_scope[s])
                .into_iter()
                .map(|(_, g)| local(g))
                .collect();
            let ends: Vec<(RankEnd, Vec<usize>)> = std::mem::take(&mut ends_by_scope[s])
                .into_iter()
                .filter_map(|(g, nodes)| Some((self.graph.end_ranks.get(g)?.0, local(nodes))))
                .collect();
            // Cycles are searched from the items in source order: a cluster comes where its
            // first node does.
            let mut visit: Vec<usize> = (0..scope.items.len()).collect();
            visit.sort_by_key(|&i| match scope.items[i] {
                Item::Node(n) => n,
                Item::Cluster(c) => first[c],
            });
            let ranks = rank::rank(scope.items.len(), &edges, &same, &ends, &visit);
            for &(e, from, to) in &scope.edges {
                let (a, b) = (ranks[index[&from]], ranks[index[&to]]);
                self.reversed[e] = b < a;
                self.flat[e] = a == b;
            }
            self.scopes[s].ranks = scope.items.iter().copied().zip(ranks).collect();
        }
    }

    fn labeled_flat(&self, e: usize) -> bool {
        self.flat[e] && self.graph.edges[e].label.is_some()
    }

    /// Adds a proxy to every cluster an edge crosses (LAYOUT-7).
    fn add_proxies(&mut self) {
        for e in 0..self.graph.edges.len() {
            let Class::Normal {
                from_chain,
                to_chain,
                ..
            } = &self.classes[e]
            else {
                continue;
            };
            let spec = &self.graph.edges[e];
            let (upper, lower, upper_chain, lower_chain) = if self.reversed[e] {
                (spec.to, spec.from, to_chain.clone(), from_chain.clone())
            } else {
                (spec.from, spec.to, from_chain.clone(), to_chain.clone())
            };
            // A flat edge leaves and enters the clusters around its ends through their tops
            // when it goes up to its label, and through their bottoms otherwise.
            let (upper_side, lower_side) = match (self.flat[e], spec.label.is_some()) {
                (false, _) => (Side::Bottom, Side::Top),
                (true, true) => (Side::Top, Side::Top),
                (true, false) => (Side::Bottom, Side::Bottom),
            };
            for (sign, side, end, chain) in [
                (-1, upper_side, upper, upper_chain),
                (1, lower_side, lower, lower_chain),
            ] {
                for (i, &c) in chain.iter().enumerate() {
                    let inner = chain.get(i + 1).map_or(end, |&d| Item::Cluster(d));
                    self.scopes[c + 1].proxies.push(Proxy {
                        edge: e,
                        side,
                        inner: Some(inner),
                        key: sign * (i as i32 + 1),
                    });
                }
                // A cluster laid out in another direction than its parent has no port for the
                // edge: the parent ends it in the middle of the side, clear of the title.
                if let Item::Cluster(c) = end
                    && self.directions[c + 1]
                        == self.directions[self.cluster_parent[c].map_or(0, |p| p + 1)]
                {
                    self.scopes[c + 1].proxies.push(Proxy {
                        edge: e,
                        side,
                        inner: None,
                        key: 0,
                    });
                }
            }
        }
    }

    /// Scopes with children before parents; the diagram last.
    fn bottom_up(&self) -> Vec<usize> {
        let mut clusters: Vec<usize> = (0..self.graph.clusters.len()).collect();
        clusters.sort_by_key(|&c| std::cmp::Reverse(self.path(Item::Cluster(c)).len()));
        let mut order: Vec<usize> = clusters.into_iter().map(|c| c + 1).collect();
        order.push(0);
        order
    }

    /// Translates every scope into diagram coordinates and joins route pieces.
    fn compose(&self, order: &[usize], placed: &[Placed]) -> Layout {
        let mut offset = vec![(0, 0); self.scopes.len()];
        let mut nodes = vec![Rect::default(); self.graph.nodes.len()];
        let mut clusters = vec![Rect::default(); self.graph.clusters.len()];
        let mut titles = vec![None; self.graph.clusters.len()];
        let mut pieces: Vec<Vec<(i32, Vec<Point>)>> = vec![Vec::new(); self.graph.edges.len()];
        let mut labels = vec![None; self.graph.edges.len()];
        let mut loops = vec![None; self.graph.edges.len()];
        let mut notes = vec![Rect::default(); self.graph.notes.len()];
        for &s in order.iter().rev() {
            let (dx, dy) = offset[s];
            let p = &placed[s];
            if let Some(c) = s.checked_sub(1)
                && !self.is_lane(Item::Cluster(c))
            {
                titles[c] = p.title.map(|r| r.translate(dx, dy));
            }
            for &(c, r) in &p.lane_titles {
                titles[c] = Some(r.translate(dx, dy));
            }
            for &(n, r) in &p.nodes {
                nodes[n] = r.translate(dx, dy);
            }
            for &(n, r) in &p.notes {
                notes[n] = r.translate(dx, dy);
            }
            for &(c, r) in &p.clusters {
                clusters[c] = r.translate(dx, dy);
                offset[c + 1] = (dx + r.x, dy + r.y);
            }
            let shift = |pts: &[Point]| -> Vec<Point> {
                pts.iter().map(|q| Point::new(q.x + dx, q.y + dy)).collect()
            };
            for (e, key, pts) in &p.pieces {
                pieces[*e].push((*key, shift(pts)));
            }
            for &(e, r) in &p.labels {
                labels[e] = Some(r.translate(dx, dy));
            }
            for (e, pts, label) in &p.loops {
                loops[*e] = Some(Route {
                    points: shift(pts),
                    label: label.map(|r| r.translate(dx, dy)),
                });
            }
        }
        let edges = (0..self.graph.edges.len())
            .map(|e| match self.classes[e] {
                Class::Unroutable => None,
                Class::Loop => loops[e].take(),
                Class::Normal { .. } => {
                    let mut list = std::mem::take(&mut pieces[e]);
                    list.sort_by_key(|(key, _)| *key);
                    let mut points: Vec<Point> = Vec::new();
                    for (_, piece) in list {
                        points.extend(piece);
                    }
                    if self.reversed[e] {
                        points.reverse();
                    }
                    Some(Route {
                        points: simplify(points),
                        label: labels[e],
                    })
                }
            })
            .collect();
        Layout {
            size: placed[0].size,
            nodes,
            clusters,
            titles,
            edges,
            notes,
        }
    }
}

/// Moves a port at `off` from the center of a `width`-wide side off the columns of `title`
/// (relative to the side's start), to the nearest free cell inside the corners; it stays when
/// there is none.
fn clear_of_title(off: i32, width: i32, title: Rect) -> i32 {
    let cell = width / 2 + off;
    if cell < title.x || cell > title.right() {
        return off;
    }
    [title.x - 1, title.right() + 1]
        .into_iter()
        .filter(|c| (1..width - 1).contains(c))
        .min_by_key(|c| (c - cell).abs())
        .map_or(off, |c| c - width / 2)
}

/// Offset from the anchor of port `k` of `n` spread across a side `width` wide, inset from the
/// corners by up to `inset`. The product is taken in i64: a side holds tens of thousands of
/// ports when the node grows to fit them.
fn spread(inset: i32, width: i32, k: i32, n: i32) -> i32 {
    let inset = inset.min((width - n).max(0) / 2);
    let usable = i64::from(width - 2 * inset);
    let at = ((2 * i64::from(k) + 1) * usable) / (2 * i64::from(n.max(1)));
    // Within `usable`, so it fits.
    inset + i32::try_from(at).unwrap_or(i32::MAX) - width / 2
}

/// What an edge's end on a side of a node needs room for along that side (LAYOUT-7): the widths
/// of its label and its arrowhead, 0 for none.
#[derive(Debug, Clone, Copy)]
struct PortEnd {
    label: i32,
    head: i32,
}

impl PortEnd {
    /// The end without its label.
    fn bare(self) -> Self {
        Self { label: 0, ..self }
    }
}

/// The parts of a gap that the cross-axis runs of its routes cover.
struct Crossed {
    /// Each run's start, in order, with the furthest end of the runs up to it.
    runs: Vec<(i32, i32)>,
}

impl Crossed {
    fn new(jogs: &[Jog]) -> Self {
        let mut runs: Vec<(i32, i32)> = jogs
            .iter()
            .filter(|j| j.flat || j.top != j.bottom)
            .map(|j| (j.top.min(j.bottom), j.top.max(j.bottom)))
            .collect();
        runs.sort_unstable();
        let mut end = i32::MIN;
        for r in &mut runs {
            end = end.max(r.1);
            r.1 = end;
        }
        Crossed { runs }
    }

    /// Whether a run goes into the span, more than touching its ends.
    fn by(&self, (from, to): (i32, i32)) -> bool {
        let n = self.runs.partition_point(|r| r.0 < to);
        n > 0 && self.runs[n - 1].1 > from
    }
}

/// For each edge, whether it joins two nodes of one group (LAYOUT-6); empty without groups.
fn grouped_edges(graph: &Graph) -> Vec<bool> {
    if graph.groups.is_empty() {
        return Vec::new();
    }
    let mut group = vec![None; graph.nodes.len()];
    for (g, nodes) in graph.groups.iter().enumerate() {
        for &n in nodes {
            if let Some(slot) = group.get_mut(n) {
                *slot = Some(g);
            }
        }
    }
    let of = |n: usize| group.get(n).copied().flatten();
    graph
        .edges
        .iter()
        .map(|e| match (e.from, e.to) {
            (Item::Node(a), Item::Node(b)) => a != b && of(a).is_some() && of(a) == of(b),
            _ => false,
        })
        .collect()
}

/// Drops repeated points and the middle of straight runs. A run that turns back, as a flat
/// edge's does at a narrow label, keeps its turn.
fn simplify(points: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        if out.last() == Some(&p) {
            continue;
        }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let between = |a: i32, b: i32, c: i32| a.min(c) <= b && b <= a.max(c);
            if (a.x == b.x && b.x == p.x && between(a.y, b.y, p.y))
                || (a.y == b.y && b.y == p.y && between(a.x, b.x, p.x))
            {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Item(Item),
    Dummy,
    Label,
    Proxy(Side),
    /// A cluster's title, in the border layer at the real top.
    Title,
}

#[derive(Debug, Clone, Copy)]
struct Elem {
    kind: Kind,
    layer: usize,
    /// Canonical cross and main sizes.
    cross: i32,
    main: i32,
    /// Extra cross-axis room on the far side, for self-loops.
    extra: i32,
    /// Main-axis size of the tallest self-loop label or note.
    loop_main: i32,
    /// Cross-axis room on the near side, for notes.
    before: i32,
    /// Cross-axis room on the far side beyond `extra`, for notes.
    after: i32,
}

/// One edge's route through this scope: elements from the upper end to the lower end.
#[derive(Debug)]
struct Chain {
    edge: usize,
    key: i32,
    elems: Vec<usize>,
    /// The route runs from the lower end up: a flat edge's way to its label, or its way out
    /// of a cluster through the top or in through the bottom.
    flip: bool,
}

/// The segments `(upper, lower, chain)`, and each element's lane when there are lanes.
type Arranged = (Vec<(usize, usize, usize)>, Vec<usize>);

/// Port offsets from the anchors of a route's two ends.
type PortPair = (i32, i32);

/// An edge between two elements of one layer.
#[derive(Debug, Clone, Copy)]
struct Flat {
    edge: usize,
    /// The elements of its source and target ends.
    u: usize,
    v: usize,
    /// Drawn as a straight line between neighbors, with its label on it; otherwise it runs from
    /// the bottom of one end through the gap below to the bottom of the other.
    straight: bool,
}

/// Lays out one scope in its canonical frame.
struct Placer<'a, 'b> {
    b: &'b Builder<'a>,
    s: usize,
    placed: &'b [Option<Placed>],
    dir: Direction,
    sp: Spacing,
    elems: Vec<Elem>,
    chains: Vec<Chain>,
    flats: Vec<Flat>,
    /// The labeled flat edges that go up to their label in the layer above their ends and down
    /// again. The label of any other is on its line.
    raised: HashSet<usize>,
    item_elem: HashMap<Item, usize>,
    /// Edge of each label element.
    label_edge: HashMap<usize, usize>,
    /// Proxy of each proxy element.
    proxy_of: HashMap<usize, Proxy>,
    layers: Vec<Vec<usize>>,
    /// Dummies this scope may still place (see `MAX_DUMMIES`), and those it placed.
    budget: usize,
    dummies: usize,
}

impl<'a, 'b> Placer<'a, 'b> {
    fn new(b: &'b Builder<'a>, s: usize, placed: &'b [Option<Placed>], budget: usize) -> Self {
        let dir = b.directions[s];
        let sp = b.spacing(s);
        // Only a line between two nodes can be straight, and a lane does not grow for a label on
        // its border.
        let lanes = s == 0 && !b.lanes.is_empty();
        let nodes = |from, to| matches!((from, to), (Item::Node(_), Item::Node(_)));
        let raised = (b.scopes[s].edges.iter())
            .filter(|&&(e, from, to)| b.labeled_flat(e) && (lanes || !nodes(from, to)))
            .map(|&(e, _, _)| e)
            .collect();
        Placer {
            b,
            s,
            placed,
            dir,
            sp,
            elems: Vec::new(),
            chains: Vec::new(),
            flats: Vec::new(),
            raised,
            item_elem: HashMap::new(),
            label_edge: HashMap::new(),
            proxy_of: HashMap::new(),
            layers: Vec::new(),
            budget,
            dummies: 0,
        }
    }

    /// Counts `n` more dummies against the budget, before they are made.
    fn reserve(&mut self, n: usize) -> crate::Result<()> {
        self.dummies = self.dummies.saturating_add(n);
        if self.dummies > self.budget {
            return Err(crate::Error::new(format!(
                "edges pass through more than {MAX_DUMMIES} ranks in total; too large to lay out"
            )));
        }
        Ok(())
    }

    fn is_cluster(&self) -> bool {
        self.s != 0
    }

    /// The diagram scope of a graph with lanes.
    fn has_lanes(&self) -> bool {
        self.s == 0 && !self.b.lanes.is_empty()
    }

    /// Whether the first and last layers are border rows.
    fn bordered(&self) -> bool {
        self.is_cluster() || self.has_lanes()
    }

    fn elem(&mut self, kind: Kind, layer: usize, size: Size) -> usize {
        self.elems.push(Elem {
            kind,
            layer,
            cross: size.w,
            main: size.h,
            extra: 0,
            loop_main: 0,
            before: 0,
            after: 0,
        });
        self.elems.len() - 1
    }

    fn child(&self, c: usize) -> crate::Result<&Placed> {
        self.placed
            .get(c + 1)
            .and_then(Option::as_ref)
            .ok_or_else(|| crate::Error::new(format!("child layout scope {c} was not placed")))
    }

    /// Canonical size of an item.
    fn item_size(&self, item: Item) -> crate::Result<Size> {
        let real = match item {
            Item::Node(n) => self.b.graph.nodes[n].size,
            Item::Cluster(c) => self.child(c)?.size,
        };
        Ok(swap_if(self.dir, real))
    }

    fn label_size(&self, e: usize) -> Option<Size> {
        self.b.graph.edges[e].label.map(|l| swap_if(self.dir, l))
    }

    fn build(&mut self) -> crate::Result<usize> {
        let b = self.b;
        let scope = &b.scopes[self.s];
        // Ranks are even, so the layer above a flat edge holds no items and takes its label;
        // a label above the first rank needs a layer of its own.
        let lifted = (scope.edges.iter())
            .any(|(e, from, _)| self.raised.contains(e) && scope.ranks[from] == 0);
        let base = usize::from(self.bordered()) + usize::from(lifted);
        let max_rank = scope.ranks.values().copied().max().unwrap_or(-1);
        let item_layers = (max_rank + 1) as usize;
        let last = base + item_layers;
        for &item in &scope.items {
            let layer = base + scope.ranks[&item] as usize;
            let mut size = self.item_size(item)?;
            // A cluster has grown for its loops already.
            size.h = size.h.max(b.loops_main(item));
            let el = self.elem(Kind::Item(item), layer, size);
            self.item_elem.insert(item, el);
        }
        for &(e, from, to) in &scope.edges {
            let (eu, ev) = (self.item_elem[&from], self.item_elem[&to]);
            if let Some(size) = self.label_size(e).filter(|_| self.raised.contains(&e)) {
                // Up from the source to the label, then down to the target.
                let layer = self.elems[eu].layer - 1;
                let el = self.elem(Kind::Label, layer, size);
                self.label_edge.insert(el, e);
                for (end, flip) in [(eu, true), (ev, false)] {
                    self.chains.push(Chain {
                        edge: e,
                        key: 0,
                        elems: vec![el, end],
                        flip,
                    });
                }
                continue;
            }
            if b.flat[e] {
                self.flats.push(Flat {
                    edge: e,
                    u: eu,
                    v: ev,
                    straight: false,
                });
                continue;
            }
            let (u, v) = if self.b.reversed[e] {
                (to, from)
            } else {
                (from, to)
            };
            let (eu, ev) = (self.item_elem[&u], self.item_elem[&v]);
            let (lu, lv) = (self.elems[eu].layer, self.elems[ev].layer);
            let mid = lu + (lv - lu) / 2;
            self.reserve(lv.saturating_sub(lu + 1))?;
            let mut elems = vec![eu];
            for layer in lu + 1..lv {
                let el = match self.label_size(e).filter(|_| layer == mid) {
                    Some(size) => {
                        let el = self.elem(Kind::Label, layer, size);
                        self.label_edge.insert(el, e);
                        el
                    }
                    None => self.elem(Kind::Dummy, layer, Size::new(1, 0)),
                };
                elems.push(el);
            }
            elems.push(ev);
            self.chains.push(Chain {
                edge: e,
                key: 0,
                elems,
                flip: false,
            });
        }
        for &p in &scope.proxies {
            let layer = if p.side == Side::Top { 0 } else { last };
            let proxy = self.elem(Kind::Proxy(p.side), layer, Size::new(1, 1));
            self.proxy_of.insert(proxy, p);
            let Some(inner) = p.inner else {
                continue;
            };
            let ei = self.item_elem[&inner];
            let li = self.elems[ei].layer;
            let (first, range, end) = if p.side == Side::Top {
                (proxy, 1..li, ei)
            } else {
                (ei, li + 1..last, proxy)
            };
            self.reserve(range.len())?;
            let mut elems = vec![first];
            for layer in range {
                elems.push(self.elem(Kind::Dummy, layer, Size::new(1, 0)));
            }
            elems.push(end);
            // The source's pieces run out of its clusters and the target's in.
            let outward = p.side == Side::Bottom;
            self.chains.push(Chain {
                edge: p.edge,
                key: p.key,
                elems,
                flip: (p.key < 0) != outward,
            });
        }
        for &(e, item) in &scope.loops {
            let label = self.label_size(e).unwrap_or_default();
            let el = &mut self.elems[self.item_elem[&item]];
            let room = if label.w > 0 { 1 + label.w } else { 0 };
            el.extra = el.extra.max(b.loop_size(self.s, e).0 + room);
            el.loop_main = el.loop_main.max(label.h);
        }
        for (_, note) in self.notes() {
            let size = swap_if(self.dir, note.size);
            let gap = self.sp.loop_size;
            let Some(&el) = self.item_elem.get(&note.target) else {
                continue;
            };
            let el = &mut self.elems[el];
            if note.after {
                el.after += gap + size.w;
            } else {
                el.before += gap + size.w;
            }
            el.loop_main = el.loop_main.max(size.h);
        }
        if let Some(c) = self.cluster_spec() {
            let title = c.title;
            if title.w > 0 && !horizontal(self.dir) {
                let layer = if self.dir == Direction::TopBottom {
                    0
                } else {
                    last
                };
                self.elem(Kind::Title, layer, title);
            }
        }
        Ok(if self.bordered() { last + 1 } else { last })
    }

    /// The lane of each element, by position in `lanes`, or `lanes.len()` for items outside
    /// every lane. Edge dummies take the upper end's lane above the edge's middle layer and the
    /// lower end's from it on.
    fn lane_keys(&self) -> Vec<usize> {
        let outside = self.b.lanes.len();
        let mut keys = vec![outside; self.elems.len()];
        for (e, el) in self.elems.iter().enumerate() {
            if let Kind::Item(item) = el.kind {
                keys[e] = self.b.item_lane.get(&item).copied().unwrap_or(outside);
            }
        }
        for chain in &self.chains {
            let (Some(&u), Some(&v)) = (chain.elems.first(), chain.elems.last()) else {
                continue;
            };
            let (lu, lv) = (self.elems[u].layer, self.elems[v].layer);
            let mid = lu + (lv - lu) / 2;
            for &d in &chain.elems[1..chain.elems.len() - 1] {
                keys[d] = if self.elems[d].layer < mid {
                    keys[u]
                } else {
                    keys[v]
                };
            }
        }
        keys
    }

    /// The real title size of lane `k`, or empty past the last lane.
    fn lane_title(&self, k: usize) -> Size {
        self.b
            .lanes
            .get(k)
            .map_or_else(Size::default, |&c| self.b.graph.clusters[c].title)
    }

    /// Cross positions with each lane in a band of its own, the bands side by side and sharing
    /// their borders (LAYOUT-12). Returns the positions, the total width, and each lane's
    /// band as `(start, width)`.
    fn lane_positions(
        &self,
        keys: &[usize],
        spans: &[Span],
        links: &[Link],
    ) -> (Vec<i32>, i32, Vec<(i32, i32)>) {
        let pad = self.sp.cluster_cross_pad;
        let vertical = !horizontal(self.dir);
        let mut x = vec![0; self.elems.len()];
        let mut bands = Vec::new();
        let mut at = 0;
        let lanes = self.b.lanes.len() + 1;
        // Each lane's elements, layers, and links, by index into its elements. A run of layers
        // without its elements becomes one empty layer: positioning skips empty layers, and no
        // link crosses one, so it places the lane as it would with all the layers.
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); lanes];
        let mut layers: Vec<Vec<Vec<usize>>> = vec![Vec::new(); lanes];
        let mut last_layer: Vec<Option<usize>> = vec![None; lanes];
        let mut local = vec![0; self.elems.len()];
        for (l, layer) in self.layers.iter().enumerate() {
            for &e in layer {
                let k = keys[e];
                if last_layer[k] != Some(l) {
                    let skipped = last_layer[k].map_or(l > 0, |p| p + 1 < l);
                    if skipped {
                        layers[k].push(Vec::new());
                    }
                    layers[k].push(Vec::new());
                    last_layer[k] = Some(l);
                }
                local[e] = members[k].len();
                members[k].push(e);
                if let Some(current) = layers[k].last_mut() {
                    current.push(local[e]);
                }
            }
        }
        for (k, last) in last_layer.iter().enumerate() {
            if last.is_some_and(|p| p + 1 < self.layers.len()) {
                layers[k].push(Vec::new());
            }
        }
        let mut inside: Vec<Vec<Link>> = vec![Vec::new(); lanes];
        for l in links {
            let k = keys[l.upper];
            if keys[l.lower] == k {
                inside[k].push(Link {
                    upper: local[l.upper],
                    lower: local[l.lower],
                    ..*l
                });
            }
        }
        for k in 0..lanes {
            let members = &members[k];
            if k + 1 == lanes && members.is_empty() {
                break;
            }
            let lane_spans: Vec<Span> = members.iter().map(|&e| spans[e]).collect();
            let px = position::position(
                &layers[k],
                &lane_spans,
                &inside[k],
                self.sp.node_gap,
                self.sp.edge_gap,
                self.near(),
            );
            let lo = (0..members.len()).map(|i| px[i] - lane_spans[i].left).min();
            let hi = (0..members.len())
                .map(|i| px[i] + lane_spans[i].right)
                .max();
            let (lo, content) = match (lo, hi) {
                (Some(lo), Some(hi)) => (lo, hi - lo + 1),
                _ => (0, 0),
            };
            let title = self.lane_title(k);
            // In a horizontal diagram the title sits on the lane's real top border.
            let title_room = if vertical { 0 } else { (title.h - 1).max(0) };
            let mut width = (content + 2 * pad + title_room).max(2 * pad + 1);
            if vertical && title.w > 0 {
                width = width.max(title.w + 2 * pad);
            }
            let room = width - 2 * pad - title_room;
            let shift = at + pad + title_room + (room - content) / 2 - lo;
            for (&e, p) in members.iter().zip(px) {
                x[e] = p + shift;
            }
            bands.push((at, width));
            at += width - 1;
        }
        let total = bands.last().map_or(0, |&(start, w)| start + w);
        (x, total, bands)
    }

    /// `(upper, lower, chain)` for each consecutive pair in every chain.
    fn segments(&self) -> Vec<(usize, usize, usize)> {
        self.chains
            .iter()
            .enumerate()
            .flat_map(|(c, ch)| ch.elems.windows(2).map(move |w| (w[0], w[1], c)))
            .collect()
    }

    /// For each node with an `ordering`, the elements next to it on its edges of that direction,
    /// in edge input order (LAYOUT-5).
    fn ordered(&self, segments: &[(usize, usize, usize)]) -> Vec<Vec<usize>> {
        let graph = &self.b.graph;
        let order = &self.b.edge_order;
        if order.is_empty() {
            return Vec::new();
        }
        let mut groups: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for &(u, v, c) in segments {
            let edge = self.chains[c].edge;
            let spec = &graph.edges[edge];
            for (at, next, end, dir) in [
                (u, v, spec.from, EdgeOrder::Out),
                (v, u, spec.to, EdgeOrder::In),
            ] {
                if let Kind::Item(item @ Item::Node(n)) = self.elems[at].kind
                    && item == end
                    && spec.from != spec.to
                    && order[n] == Some(dir)
                {
                    groups.entry(at).or_default().push((edge, next));
                }
            }
        }
        let mut keys: Vec<usize> = groups.keys().copied().collect();
        keys.sort_unstable();
        keys.into_iter()
            .map(|at| {
                let mut g = groups.remove(&at).unwrap_or_default();
                g.sort_unstable();
                let mut out: Vec<usize> = Vec::new();
                let mut seen = HashSet::new();
                for (_, e) in g {
                    if seen.insert(e) {
                        out.push(e);
                    }
                }
                out
            })
            .collect()
    }

    /// Initial order: a depth-first search from each element by layer.
    fn init_layers(&mut self, count: usize, segments: &[(usize, usize, usize)]) {
        let mut down = vec![Vec::new(); self.elems.len()];
        for &(u, v, _) in segments {
            down[u].push(v);
        }
        let mut roots: Vec<usize> = (0..self.elems.len()).collect();
        roots.sort_by_key(|&e| self.elems[e].layer);
        let mut seen = vec![false; self.elems.len()];
        self.layers = vec![Vec::new(); count];
        for root in roots {
            let mut stack = vec![root];
            while let Some(e) = stack.pop() {
                if std::mem::replace(&mut seen[e], true) {
                    continue;
                }
                self.layers[self.elems[e].layer].push(e);
                stack.extend(down[e].iter().rev());
            }
        }
    }

    /// For each element, the segments leaving it downward and those reaching it from above.
    fn incident(&self, segments: &[(usize, usize, usize)]) -> Incident {
        let mut down = vec![Vec::new(); self.elems.len()];
        let mut up = vec![Vec::new(); self.elems.len()];
        for (i, &(u, v, _)) in segments.iter().enumerate() {
            down[u].push(i);
            up[v].push(i);
        }
        Incident { down, up }
    }

    /// Each element's position in its layer.
    fn positions(&self) -> Vec<usize> {
        let mut pos = vec![0usize; self.elems.len()];
        for layer in &self.layers {
            for (i, &e) in layer.iter().enumerate() {
                pos[e] = i;
            }
        }
        pos
    }

    /// The ends of each flat edge, source first, without those that close a cycle. Puts the
    /// items that flat edges join side by side, each after the sources of the edges that reach
    /// it (LAYOUT-5).
    fn order_flats(&mut self) -> Vec<(usize, usize)> {
        let pairs: Vec<(usize, usize)> = (self.b.scopes[self.s].edges.iter())
            .filter(|&&(e, _, _)| self.b.flat[e])
            .map(|(_, from, to)| (self.item_elem[from], self.item_elem[to]))
            .collect();
        if pairs.is_empty() {
            return pairs;
        }
        let mut next = vec![Vec::new(); self.elems.len()];
        let mut prev = vec![Vec::new(); self.elems.len()];
        for &(u, v) in &pairs {
            next[u].push(v);
            prev[v].push(u);
        }
        let mut waits: Vec<usize> = prev.iter().map(Vec::len).collect();
        let pos = self.positions();
        let mut seen = vec![false; self.elems.len()];
        let mut place = vec![usize::MAX; self.elems.len()];
        let mut placed = 0;
        for layer in &mut self.layers {
            let mut out = Vec::with_capacity(layer.len());
            for &first in layer.iter() {
                if std::mem::replace(&mut seen[first], true) {
                    continue;
                }
                // What `first` is joined to, in the layer's order.
                let mut joined = vec![first];
                let mut at = 0;
                while let Some(&e) = joined.get(at) {
                    at += 1;
                    for &other in next[e].iter().chain(&prev[e]) {
                        if !std::mem::replace(&mut seen[other], true) {
                            joined.push(other);
                        }
                    }
                }
                joined.sort_unstable_by_key(|&e| pos[e]);
                // Follow each edge from the last one placed; in a cycle, start with its first.
                let mut ready: Vec<usize> =
                    (joined.iter().rev().copied().filter(|&e| waits[e] == 0)).collect();
                let mut rest = joined.iter().copied();
                while let Some(e) = (ready.pop()).or_else(|| rest.find(|&e| place[e] == usize::MAX))
                {
                    if place[e] != usize::MAX {
                        continue;
                    }
                    place[e] = placed;
                    placed += 1;
                    out.push(e);
                    for &v in next[e].iter().rev() {
                        waits[v] -= 1;
                        if waits[v] == 0 {
                            ready.push(v);
                        }
                    }
                }
            }
            *layer = out;
        }
        pairs
            .into_iter()
            .filter(|&(u, v)| place[u] < place[v])
            .collect()
    }

    /// Draws a flat edge straight when it joins two nodes side by side with nothing on the
    /// sides between them, at most one per pair.
    fn mark_straight(&mut self) {
        let pos = self.positions();
        let mut pairs = HashSet::new();
        for f in &mut self.flats {
            let (a, b) = if pos[f.u] < pos[f.v] {
                (f.u, f.v)
            } else {
                (f.v, f.u)
            };
            let node = |e: usize| matches!(self.elems[e].kind, Kind::Item(Item::Node(_)));
            let (left, right) = (self.elems[a], self.elems[b]);
            f.straight = node(a)
                && node(b)
                && pos[b] == pos[a] + 1
                && left.extra == 0
                && left.after == 0
                && right.before == 0
                && pairs.insert((a, b));
        }
    }

    /// For each element, the flat edges leaving its bottom: `(flat, whether it is the source)`.
    fn flat_ends(&self) -> Vec<Vec<(usize, bool)>> {
        let mut ends = vec![Vec::new(); self.elems.len()];
        for (i, f) in self.flats.iter().enumerate() {
            if !f.straight {
                ends[f.u].push((i, true));
                ends[f.v].push((i, false));
            }
        }
        ends
    }

    /// Which end of `edge` the node `e` is.
    fn end_of(&self, e: usize, edge: usize) -> Option<usize> {
        let Kind::Item(item @ Item::Node(_)) = self.elems[e].kind else {
            return None;
        };
        let spec = &self.b.graph.edges[edge];
        [spec.from, spec.to].iter().position(|&end| end == item)
    }

    /// The room the label beside the end of `edge` at `e` takes: along the rank and along the
    /// flow. Empty when the edge only passes through `e`.
    fn end_label(&self, e: usize, edge: usize) -> Size {
        let Kind::Item(item) = self.elems[e].kind else {
            return Size::default();
        };
        let spec = &self.b.graph.edges[edge];
        let end = [spec.from, spec.to].iter().position(|&end| end == item);
        end.map_or(Size::default(), |end| swap_if(self.dir, spec.ends[end]))
    }

    /// The first segment of each raised flat edge, up to its source, and its label; the next
    /// segment is the one down to its target.
    fn raised_segments(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut first = 0;
        for (chain, next) in self.chains.iter().zip(self.chains.iter().skip(1)) {
            let label = chain.elems[0];
            if self.elems[label].kind == Kind::Label && label == next.elems[0] {
                out.push((first, label));
            }
            first += chain.elems.len() - 1;
        }
        out
    }

    /// The raised flat edges that run at the height of their label to both ends: those with no
    /// other label or line of that kind between their ends. `x` has the positions and `port`
    /// where a segment ends. Returns, for each of their segments, where the line meets the label.
    fn level(
        &self,
        segments: usize,
        x: &[i32],
        port: impl Fn(usize, bool) -> i32,
    ) -> Vec<Option<i32>> {
        let mut level = vec![None; segments];
        let first_of: HashMap<usize, usize> = (self.raised_segments().into_iter())
            .map(|(first, label)| (label, first))
            .collect();
        if first_of.is_empty() {
            return level;
        }
        let span = |e: usize| {
            let start = x[e] - self.elems[e].cross / 2;
            (start, start + self.elems[e].cross - 1)
        };
        for layer in &self.layers {
            let solid: Vec<usize> = (layer.iter().copied())
                .filter(|&e| self.elems[e].kind != Kind::Dummy)
                .collect();
            // A line down from the layer too near `at` to be told from one there.
            let shared = |at: i32| {
                let from = layer.partition_point(|&e| x[e] < at - self.near());
                (layer[from..].iter())
                    .take_while(|&&e| x[e] <= at + self.near())
                    .any(|&e| self.elems[e].kind == Kind::Dummy)
            };
            // Where the last such line ends.
            let mut taken = i32::MIN;
            for (k, label) in solid.iter().enumerate() {
                let Some(&first) = first_of.get(label) else {
                    continue;
                };
                let (a, b) = (port(first, false), port(first + 1, false));
                let (lo, hi) = (a.min(b), a.max(b));
                let (start, end) = span(*label);
                let clear = (k.checked_sub(1)).is_none_or(|k| span(solid[k]).1 < lo)
                    && solid.get(k + 1).is_none_or(|&e| hi < span(e).0);
                if clear && start <= hi && lo <= end && taken < lo && !shared(a) && !shared(b) {
                    let at = Some(x[*label].clamp(lo, hi));
                    (level[first], level[first + 1]) = (at, at);
                    taken = hi;
                }
            }
        }
        level
    }

    /// How much of the route of `edge` is to be straight at `e`, 0 when it only passes through.
    fn lead(&self, e: usize, edge: usize) -> i32 {
        let Kind::Item(item) = self.elems[e].kind else {
            return 0;
        };
        let spec = &self.b.graph.edges[edge];
        let end = [spec.from, spec.to].iter().position(|&end| end == item);
        end.map_or(0, |end| spec.leads[end])
    }

    /// Whether labels beside ends on the bottom of an element (or else its top) are after their
    /// line along the rank. They are on the left of a line that goes down from its node.
    fn label_after(&self, bottom: bool) -> bool {
        matches!(self.dir, Direction::BottomTop | Direction::LeftRight) == bottom
    }

    /// The part along the rank of the compass port of `edge` on `e`: 0 first, 1 none, 2 last.
    fn bias(&self, e: usize, edge: usize) -> u8 {
        let port = (self.end_of(e, edge)).and_then(|end| self.b.graph.edges[edge].ports[end]);
        port.map_or(1, |p| {
            let (west_east, north_south) = p.parts();
            let part = if horizontal(self.dir) {
                north_south
            } else {
                west_east
            };
            (part + 1) as u8
        })
    }

    /// The fixed port of `edge` on `e`, in cells from the start of the side, kept on the side.
    fn anchor(&self, e: usize, edge: usize) -> Option<i32> {
        let end = self.end_of(e, edge)?;
        let at = self.b.graph.edges[edge].anchors[end]?;
        Some(at.clamp(0, (self.elems[e].cross - 1).max(0)))
    }

    /// Where the edge `edge` crosses the border of the cluster `e`, in cells from the start of
    /// its side; `None` for another element, or when the edge ends at the cluster.
    fn crossing(&self, e: usize, edge: usize, side: Side) -> Option<i32> {
        let Kind::Item(Item::Cluster(c)) = self.elems[e].kind else {
            return None;
        };
        let cross = self.elems[e].cross;
        let off = self.child(c).ok()?.ports.get(&(edge, side))?;
        Some((off + cross / 2).clamp(0, (cross - 1).max(0)))
    }

    /// Where each segment's ends sit on their elements, as [`order::order`] takes them: none
    /// when no edge has a port or crosses a cluster's border.
    fn port_places(&self, segments: &[(usize, usize, usize)]) -> Vec<(usize, usize)> {
        let edges = &self.b.graph.edges;
        let fixed = |edge: usize| {
            let e = &edges[edge];
            e.ports.iter().any(Option::is_some) || e.anchors.iter().any(Option::is_some)
        };
        let cluster = |e: usize| matches!(self.elems[e].kind, Kind::Item(Item::Cluster(_)));
        if !segments
            .iter()
            .any(|&(u, v, c)| fixed(self.chains[c].edge) || cluster(u) || cluster(v))
        {
            return Vec::new();
        }
        let last = order::PORTS - 1;
        let place = |e: usize, edge: usize, side: Side| {
            let at = self.anchor(e, edge);
            match at.or_else(|| self.crossing(e, edge, side)) {
                Some(at) => (at as usize * last) / (self.elems[e].cross - 1).max(1) as usize,
                None => usize::from(self.bias(e, edge)) * last / 2,
            }
        };
        segments
            .iter()
            .map(|&(u, v, c)| {
                let edge = self.chains[c].edge;
                (place(u, edge, Side::Bottom), place(v, edge, Side::Top))
            })
            .collect()
    }

    /// Port offsets from the anchor for each segment's upper and lower end, and for each flat
    /// edge's source and target end. A flat edge leaves a bottom on the side toward its other
    /// end.
    fn ports(
        &self,
        segments: &[(usize, usize, usize)],
        inc: &Incident,
        flat_ends: &[Vec<(usize, bool)>],
    ) -> crate::Result<(Vec<PortPair>, Vec<PortPair>)> {
        #[derive(Clone, Copy)]
        enum End {
            Segment(usize),
            Flat(usize, bool),
        }
        let pos = self.positions();
        let mut offsets = vec![(0, 0); segments.len()];
        let mut flat_offsets = vec![(0, 0); self.flats.len()];
        for (e, el) in self.elems.iter().enumerate() {
            let ports = match el.kind {
                Kind::Item(Item::Node(_)) => None,
                Kind::Item(Item::Cluster(c)) => Some(&self.child(c)?.ports),
                _ => continue,
            };
            // The title of a cluster sits on its real top border, and a port there must clear
            // it (an edge ending at a cluster laid out in another direction has no proxy).
            let title = match el.kind {
                Kind::Item(Item::Cluster(c)) => self.child(c)?.title,
                _ => None,
            };
            let top_side = match self.dir {
                Direction::TopBottom => Some(Side::Top),
                Direction::BottomTop => Some(Side::Bottom),
                _ => None,
            };
            let bias = |edge: usize| self.bias(e, edge);
            let anchor = |edge: usize| self.anchor(e, edge).map(|at| at - el.cross / 2);
            for (downward, side) in [(true, Side::Bottom), (false, Side::Top)] {
                let segs = if downward { &inc.down[e] } else { &inc.up[e] };
                let mut list: Vec<((u8, u8, usize, usize), End)> = segs
                    .iter()
                    .map(|&i| {
                        let (u, v, c) = segments[i];
                        let other = if downward { v } else { u };
                        let edge = self.chains[c].edge;
                        ((bias(edge), 1, pos[other], edge), End::Segment(i))
                    })
                    .collect();
                if downward {
                    list.extend(flat_ends[e].iter().map(|&(i, source)| {
                        let f = self.flats[i];
                        let other = if source { f.v } else { f.u };
                        let group = if pos[other] < pos[e] { 0 } else { 2 };
                        (
                            (bias(f.edge), group, pos[other], f.edge),
                            End::Flat(i, source),
                        )
                    }));
                }
                list.sort_by_key(|&(key, _)| key);
                let n = list.len() as i32;
                let edge_of = |end: End| match end {
                    End::Segment(i) => self.chains[segments[i].2].edge,
                    End::Flat(i, _) => self.flats[i].edge,
                };
                let ends: Vec<PortEnd> = list
                    .iter()
                    .map(|&(_, end)| self.port_end(e, edge_of(end)))
                    .collect();
                let apart = self.spread_labels(el.cross, &ends, self.label_after(downward));
                for (k, &(_, end)) in list.iter().enumerate() {
                    let edge = edge_of(end);
                    let off = ports
                        .and_then(|p| p.get(&(edge, side)).copied())
                        .or_else(|| anchor(edge))
                        .unwrap_or_else(|| {
                            let off = match &apart {
                                Some(offs) => offs[k],
                                None => self.spread(el.cross, k as i32, n),
                            };
                            match title.filter(|_| Some(side) == top_side) {
                                Some(t) => clear_of_title(off, el.cross, t),
                                None => off,
                            }
                        });
                    match end {
                        End::Segment(i) if downward => offsets[i].0 = off,
                        End::Segment(i) => offsets[i].1 = off,
                        End::Flat(i, true) => flat_offsets[i].0 = off,
                        End::Flat(i, false) => flat_offsets[i].1 = off,
                    }
                }
            }
        }
        Ok((offsets, flat_offsets))
    }

    /// Grows nodes along the cross axis until the ports on each side, their arrowheads, and the
    /// end labels between them fit inside the corners (LAYOUT-7).
    fn fit_ports(
        &mut self,
        segments: &[(usize, usize, usize)],
        inc: &Incident,
        flat_ends: &[Vec<(usize, bool)>],
    ) {
        for (e, flats) in flat_ends.iter().enumerate() {
            if let Kind::Item(Item::Node(_)) = self.elems[e].kind {
                let segs = |i: &usize| self.port_end(e, self.chains[segments[*i].2].edge);
                let flats = (flats.iter()).map(|&(i, _)| self.port_end(e, self.flats[i].edge));
                let down: Vec<PortEnd> = inc.down[e].iter().map(segs).chain(flats).collect();
                let up: Vec<PortEnd> = inc.up[e].iter().map(segs).collect();
                let need = [down, up].iter().map(|ends| self.port_room(ends)).max();
                let el = &mut self.elems[e];
                el.cross = el.cross.max(need.unwrap_or(0));
            }
        }
    }

    /// How far apart two routes along the main axis still look like one (LAYOUT-8).
    fn near(&self) -> i32 {
        self.sp.track_gap / 2
    }

    /// What the end of `edge` at `e` needs room for along the rank.
    fn port_end(&self, e: usize, edge: usize) -> PortEnd {
        let end = self.end_of(e, edge);
        // An anchored end stays at its place however wide the node is.
        let free = end.filter(|&end| self.b.graph.edges[edge].anchors[end].is_none());
        PortEnd {
            label: self.end_label(e, edge).w,
            head: free.map_or(0, |end| self.b.graph.edges[edge].heads[end]),
        }
    }

    /// The width a port takes among others with end labels, the port's own cell included.
    fn slot(&self, end: PortEnd) -> i32 {
        end.label.max(end.head).max(self.sp.edge_gap) + 1
    }

    /// The least width of a side with the ports `ends`.
    fn port_room(&self, ends: &[PortEnd]) -> i32 {
        let n = ends.len() as i32;
        let labels = if ends.iter().any(|end| end.label > 0) {
            // The outermost label may reach past the corner.
            let over = |end: &PortEnd| self.slot(*end) - self.slot(end.bare());
            let outer = ends.iter().map(over).min().unwrap_or(0);
            ends.iter().map(|&end| self.slot(end)).sum::<i32>() - outer
        } else {
            0
        };
        // Without labels the ports are spread evenly, so each has the room of the widest head.
        // A single one fits anywhere.
        let head = ends.iter().map(|end| end.head).max().unwrap_or(0);
        let heads = if n > 1 { n.saturating_mul(head) } else { 0 };
        let room = labels.max(heads).max(n).max(1);
        room.saturating_add(2 * self.sp.port_inset)
    }

    /// Offsets from the anchor of the ports `ends` of a side `width` wide, each with its label
    /// before it or `after` it; `None` when an even spread leaves room for them.
    fn spread_labels(&self, width: i32, ends: &[PortEnd], after: bool) -> Option<Vec<i32>> {
        let n = ends.len() as i32;
        if n < 2 || ends.iter().all(|end| end.label == 0) {
            return None;
        }
        // The outermost label may reach past the corner.
        let outer = if after { ends.len() - 1 } else { 0 };
        let slots: Vec<i32> = (ends.iter().enumerate())
            .map(|(k, &end)| self.slot(if k == outer { end.bare() } else { end }))
            .collect();
        let widest = slots.iter().copied().max().unwrap_or(0);
        let inset = self.sp.port_inset.min((width - n).max(0) / 2);
        let usable = width - 2 * inset;
        let slack = usable - slots.iter().sum::<i32>();
        // A cluster is not grown for its ports, so its labels may not fit.
        if widest <= usable / n || slack < 0 {
            return None;
        }
        let mut at = inset - width / 2;
        Some(
            (slots.iter().zip(0..))
                .map(|(&slot, k)| {
                    let port = if after { 0 } else { slot - 1 };
                    let slack = (i64::from(2 * k + 1) * i64::from(slack)) / i64::from(2 * n);
                    let off = at + port + i32::try_from(slack).unwrap_or(0);
                    at += slot;
                    off
                })
                .collect(),
        )
    }

    /// Makes room beside each element for the end labels that reach past it.
    fn fit_end_labels(
        &mut self,
        segments: &[(usize, usize, usize)],
        offsets: &[PortPair],
        flat_offsets: &[PortPair],
    ) {
        let mut ends = Vec::new();
        for (&(u, v, c), &(uo, vo)) in segments.iter().zip(offsets) {
            let edge = self.chains[c].edge;
            ends.extend([(u, edge, uo, true), (v, edge, vo, false)]);
        }
        for (f, &(uo, vo)) in self.flats.iter().zip(flat_offsets) {
            if !f.straight {
                ends.extend([(f.u, f.edge, uo, true), (f.v, f.edge, vo, true)]);
            }
        }
        for (e, edge, off, bottom) in ends {
            let w = self.end_label(e, edge).w;
            if w == 0 {
                continue;
            }
            let after = self.label_after(bottom);
            let el = &mut self.elems[e];
            let at = off + el.cross / 2;
            if after {
                el.after = el.after.max(w - (el.cross - 1 - at) - el.extra);
            } else {
                el.before = el.before.max(w - at);
            }
        }
    }

    /// Offset from the anchor of port `k` of `n` spread across a side `width` wide.
    fn spread(&self, width: i32, k: i32, n: i32) -> i32 {
        spread(self.sp.port_inset, width, k, n)
    }

    /// The least length of a straight flat edge at `e`, beside its label: what its arrowhead and
    /// its end label there need.
    fn flat_side(&self, e: usize, f: Flat) -> i32 {
        let side = self.lead(e, f.edge).max(self.end_label(e, f.edge).w);
        if self.label_size(f.edge).is_none() {
            return side;
        }
        // The line runs across the direction of the ranks.
        let across = if horizontal(self.dir) {
            self.b.config.vertical
        } else {
            self.b.config.horizontal
        };
        side.max(across.rank_gap)
    }

    /// Builds the elements and orders them. Returns the segments, and each element's lane when
    /// there are lanes.
    fn arrange(&mut self) -> crate::Result<Arranged> {
        let phase = Phase::start("layout.build");
        let count = self.build()?;
        let segments = self.segments();
        self.init_layers(count, &segments);
        drop(phase);
        let phase = Phase::start("layout.order");
        let pairs: Vec<(usize, usize)> = segments.iter().map(|&(u, v, _)| (u, v)).collect();
        let fixed = self.ordered(&segments);
        let ports = self.port_places(&segments);
        let flats = self.order_flats();
        let elements = self.elems.len();
        order::order(&mut self.layers, &pairs, &ports, elements, &fixed, &flats);
        drop(phase);
        let keys = if self.has_lanes() {
            let keys = self.lane_keys();
            for layer in &mut self.layers {
                layer.sort_by_key(|&e| keys[e]);
            }
            keys
        } else {
            Vec::new()
        };
        self.mark_straight();
        Ok((segments, keys))
    }

    /// Arranges the elements with the label of each labeled flat edge that can be straight on its
    /// line, and of the others above them.
    fn arrange_flats(&mut self) -> crate::Result<Arranged> {
        /// How often the edges that came out straight are tried again without the others.
        const TRIES: usize = 3;
        let mut tries = 0;
        loop {
            tries += 1;
            let arranged = self.arrange()?;
            let labeled = |f: &&Flat| self.b.labeled_flat(f.edge);
            if self.flats.iter().filter(labeled).all(|f| f.straight) {
                return Ok(arranged);
            }
            let raised: Vec<usize> = (self.flats.iter().filter(labeled))
                .filter(|f| !f.straight || tries >= TRIES)
                .map(|f| f.edge)
                .collect();
            self.raised.extend(raised);
            self.elems.clear();
            self.chains.clear();
            self.flats.clear();
            self.item_elem.clear();
            self.label_edge.clear();
            self.proxy_of.clear();
            self.dummies = 0;
        }
    }

    fn run(mut self) -> crate::Result<Placed> {
        let (segments, keys) = self.arrange_flats()?;
        let phase = Phase::start("layout.ports");
        // A straight flat edge is as long as an edge between ranks.
        let pos = self.positions();
        for f in self.flats.clone() {
            if f.straight {
                let left = if pos[f.u] < pos[f.v] { f.u } else { f.v };
                let label = self.label_size(f.edge).unwrap_or_default();
                let ends = self.flat_side(f.u, f) + self.flat_side(f.v, f);
                let room = (2 * self.sp.rank_gap).max(ends + label.w) - self.sp.node_gap;
                let left = &mut self.elems[left];
                left.after = left.after.max(room);
                left.loop_main = left.loop_main.max(label.h);
            }
        }
        let inc = self.incident(&segments);
        let flat_ends = self.flat_ends();
        self.fit_ports(&segments, &inc, &flat_ends);
        let (offsets, flat_offsets) = self.ports(&segments, &inc, &flat_ends)?;
        self.fit_end_labels(&segments, &offsets, &flat_offsets);
        drop(phase);
        let spans: Vec<Span> = (0..self.elems.len())
            .map(|e| {
                let el = self.elems[e];
                Span {
                    left: el.cross / 2 + el.before,
                    right: el.cross - 1 - el.cross / 2 + el.extra + el.after,
                    line: matches!(el.kind, Kind::Dummy | Kind::Proxy(_)),
                    floating: el.kind == Kind::Title
                        || matches!(el.kind, Kind::Proxy(_))
                            && inc.down[e].is_empty()
                            && inc.up[e].is_empty(),
                    passing: matches!(el.kind, Kind::Dummy | Kind::Label | Kind::Proxy(_)),
                }
            })
            .collect();
        let heavy = &self.b.heavy;
        let links: Vec<Link> = segments
            .iter()
            .zip(&offsets)
            .map(|(&(u, v, c), &(uo, vo))| Link {
                upper: u,
                lower: v,
                upper_off: uo,
                lower_off: vo,
                upper_lead: self.lead(u, self.chains[c].edge),
                lower_lead: self.lead(v, self.chains[c].edge),
                heavy: heavy.get(self.chains[c].edge).copied().unwrap_or(false),
            })
            .collect();
        let cluster = self.cluster_spec();
        // In a horizontal cluster the title runs along the main axis at the cross-axis start.
        let side_title = cluster
            .map(|c| c.title)
            .filter(|t| t.w > 0 && horizontal(self.dir));
        let (x, width, bands, min_main) = if self.has_lanes() {
            // The border layer holds the lane titles (see below).
            let (x, width, bands) = self.lane_positions(&keys, &spans, &links);
            (x, width, bands, 0)
        } else {
            let phase = Phase::start("layout.position");
            let mut x = position::position(
                &self.layers,
                &spans,
                &links,
                self.sp.node_gap,
                self.sp.edge_gap,
                self.near(),
            );
            drop(phase);

            // Cross-axis extent and padding.
            let lo = (0..x.len())
                .map(|e| x[e] - spans[e].left)
                .min()
                .unwrap_or(0);
            let hi = (0..x.len())
                .map(|e| x[e] + spans[e].right)
                .max()
                .unwrap_or(-1);
            let content = hi - lo + 1;
            // An edge ending on the title's side of such a cluster needs a free cell beside the
            // title (see `clear_of_title`).
            let room = if self.endpoint_under_title() { 2 } else { 0 };
            let (min_main, cross_start) = side_title.map_or((0, 0), |t| {
                (t.w + 2 * self.sp.cluster_main_pad + room, (t.h - 1).max(0))
            });
            let pad = if cluster.is_some() {
                self.sp.cluster_cross_pad
            } else {
                0
            };
            // The cluster's own loops, along the main axis of the scope it is in.
            let (loops_main, loops_cross) = self.own_loops();
            let min_main = min_main.max(loops_main);
            let width = content + 2 * pad + cross_start;
            let spare = (loops_cross - width).max(0);
            let width = width + spare;
            let shift = pad + cross_start + spare / 2 - lo;
            for a in &mut x {
                *a += shift;
            }
            (x, width, Vec::new(), min_main)
        };

        // Main axis: layer heights, gaps sized by their tracks.
        let layers = self.layers.len();
        let mut heights: Vec<i32> = self
            .layers
            .iter()
            .map(|l| {
                l.iter()
                    .map(|&e| self.elems[e].main.max(self.elems[e].loop_main))
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        if self.bordered() {
            // The border rows.
            heights[0] = heights[0].max(1);
            heights[layers - 1] = heights[layers - 1].max(1);
        }
        if self.has_lanes() {
            // Lane titles sit on the real top border. In a horizontal diagram that border runs
            // along the flow and edges between lanes cross it, so the border layer at the real
            // left is as long as the titles, as Mermaid's title band is, and no rank is under
            // a title.
            let title = (0..self.b.lanes.len())
                .map(|k| self.lane_title(k))
                .map(|t| match horizontal(self.dir) {
                    true if t.w > 0 => self.sp.cluster_main_pad + t.w,
                    true => 0,
                    false => t.h,
                })
                .max()
                .unwrap_or(0);
            let top = if matches!(self.dir, Direction::TopBottom | Direction::LeftRight) {
                0
            } else {
                layers - 1
            };
            heights[top] = heights[top].max(title);
        }
        let port = |i: usize, upper: bool| {
            let (u, v, _) = segments[i];
            if upper {
                x[u] + offsets[i].0
            } else {
                x[v] + offsets[i].1
            }
        };
        let flat_port = |i: usize, source: bool| {
            let f = self.flats[i];
            if source {
                x[f.u] + flat_offsets[i].0
            } else {
                x[f.v] + flat_offsets[i].1
            }
        };
        let routed: Vec<usize> = (0..self.flats.len())
            .filter(|&i| !self.flats[i].straight)
            .collect();
        let mut track_of = vec![None; segments.len()];
        let mut flat_track = vec![0; self.flats.len()];
        // A flat edge in the last layer runs through a gap below it.
        let below_last = routed
            .iter()
            .any(|&i| self.elems[self.flats[i].u].layer + 1 == layers);
        let mut gaps = vec![0; layers.saturating_sub(1) + usize::from(below_last)];
        // How far below its layer each gap's tracks start, past the end labels they would cross.
        let mut track_start = vec![0; gaps.len()];
        let mut by_gap = vec![(Vec::new(), Vec::new()); gaps.len()];
        for (i, &(u, _, _)) in segments.iter().enumerate() {
            if let Some(g) = by_gap.get_mut(self.elems[u].layer) {
                g.0.push(i);
            }
        }
        for &i in &routed {
            let g = self.elems[self.flats[i].u].layer;
            by_gap[g].1.push(i);
        }
        // Where the segments that turn beside their label, not in the gap, meet it.
        let level = self.level(segments.len(), &x, port);
        // A short item in a tall layer adds its distance from the layer's side to a straight run.
        let short = |e: usize| (heights[self.elems[e].layer] - self.elems[e].main) / 2;
        let turn_room = |e: usize, edge: usize| match self.lead(e, edge) {
            0 => 0,
            lead => lead + self.sp.turn - short(e),
        };
        // How far a turn of each segment is to be from the layers above and below it: what the
        // straight run at that end of its edge needs past the layers between them.
        let mut runs = vec![[0, 0]; segments.len()];
        let mut first = 0;
        for chain in &self.chains {
            let n = chain.elems.len() - 1;
            for (side, end) in [(0, chain.elems[0]), (1, chain.elems[n])] {
                let mut room = turn_room(end, chain.edge);
                for k in 0..n {
                    let i = first + if side == 0 { k } else { n - 1 - k };
                    if room <= 0 {
                        break;
                    }
                    runs[i][side] = room;
                    if port(i, true) != port(i, false) {
                        break;
                    }
                    let next = [segments[i].1, segments[i].0][side];
                    room -= self.sp.rank_gap + heights[self.elems[next].layer];
                }
            }
            first += n;
        }
        // The two routes of a raised flat edge leave its label by one column. When the label is
        // straight above one end, the other route turns out of the run to that end, so it keeps
        // that end's distance too.
        for (first, _) in self.raised_segments() {
            for (i, turning) in [(first, first + 1), (first + 1, first)] {
                if port(i, true) == port(i, false) {
                    let (_, end, c) = segments[i];
                    let room = turn_room(end, self.chains[c].edge);
                    runs[turning][1] = runs[turning][1].max(room);
                }
            }
        }
        for ((g, gap), (segs, flats)) in gaps.iter_mut().enumerate().zip(by_gap) {
            let jogs: Vec<Jog> = segs
                .iter()
                .map(|&i| Jog {
                    top: match level[i] {
                        Some(_) => port(i, false),
                        None => port(i, true),
                    },
                    bottom: port(i, false),
                    flat: false,
                })
                .chain(flats.iter().map(|&i| Jog {
                    top: flat_port(i, true),
                    bottom: flat_port(i, false),
                    flat: true,
                }))
                .collect();
            let phase = Phase::start("layout.tracks");
            let (tracks, k) = route::tracks(&jogs, self.near());
            drop(phase);
            for (&i, t) in segs.iter().zip(&tracks) {
                track_of[i] = *t;
            }
            for (&i, t) in flats.iter().zip(&tracks[segs.len()..]) {
                flat_track[i] =
                    t.ok_or_else(|| crate::Error::new("a routed flat edge has no track"))?;
            }
            let mut min = if g + 1 < layers { self.sp.rank_gap } else { 0 };
            if self.bordered() && (g == 0 || g + 2 == layers) {
                min = min.max(self.sp.cluster_main_pad);
            }
            let needed = if k > 0 {
                self.sp.track_gap * (k as i32 + 1) + 1
            } else {
                0
            };
            // The end labels under the layer above and over the layer below.
            let ends = segs.iter().flat_map(|&i| {
                let (u, v, c) = segments[i];
                let edge = self.chains[c].edge;
                [
                    (u, edge, port(i, true), true),
                    (v, edge, port(i, false), false),
                ]
            });
            let flat_ends = flats.iter().flat_map(|&i| {
                let f = self.flats[i];
                let (u, v) = (flat_port(i, true), flat_port(i, false));
                [(f.u, f.edge, u, true), (f.v, f.edge, v, true)]
            });
            let labels = ends.chain(flat_ends).filter_map(|(e, edge, at, bottom)| {
                let size = self.end_label(e, edge);
                let span = if self.label_after(bottom) {
                    (at, at + size.w)
                } else {
                    (at - size.w, at)
                };
                (size.h > 0).then_some((bottom, size.h, span))
            });
            let crossed = Crossed::new(&jogs);
            // Without and with the tracks kept clear of the labels.
            let (mut room, mut clear) = ([0, 0], [0, 0]);
            for (bottom, h, span) in labels {
                let side = usize::from(!bottom);
                room[side] = room[side].max(h);
                if crossed.by(span) {
                    clear[side] = clear[side].max(h);
                }
            }
            // Each turning route's track, with how far it is to be from the layer above and the
            // one below.
            let turns = (segs.iter()).filter_map(|&i| track_of[i].map(|t| (t, runs[i])));
            let flat_turns = flats.iter().map(|&i| {
                let f = self.flats[i];
                let run = turn_room(f.u, f.edge).max(turn_room(f.v, f.edge));
                (flat_track[i], [run, 0])
            });
            let turns: Vec<(i32, [i32; 2])> = turns
                .chain(flat_turns)
                .map(|(t, leads)| (self.sp.track_gap * (t as i32 + 1), leads))
                .collect();
            let start = (turns.iter())
                .map(|&(at, [upper, _])| upper - at)
                .fold(clear[0], i32::max);
            let end = (turns.iter())
                .map(|&(at, [_, lower])| start + at + lower)
                .fold(start + needed + clear[1], i32::max);
            // An arrowhead beside the edge's label, with no turn between them.
            let beside = (segs.iter())
                .filter(|&&i| track_of[i].is_none())
                .map(|&i| {
                    let (u, v, c) = segments[i];
                    let edge = self.chains[c].edge;
                    let label = |e: usize| self.elems[e].kind == Kind::Label;
                    match (label(u), label(v)) {
                        (true, _) if level[i].is_some() => turn_room(v, edge),
                        (true, _) => self.lead(v, edge) - short(v),
                        (_, true) => self.lead(u, edge) - short(u),
                        _ => 0,
                    }
                })
                .fold(0, i32::max);
            track_start[g] = start;
            *gap = min.max(room[0] + room[1]).max(end).max(beside);
        }
        let total = heights.iter().sum::<i32>() + gaps.iter().sum::<i32>();
        if total < min_main && !gaps.is_empty() {
            let grow = min_main - total;
            let last = gaps.len() - 1;
            gaps[0] += grow / 2;
            gaps[last] += grow - grow / 2;
        }
        let mut tops = Vec::with_capacity(layers);
        let mut at = 0;
        for (l, h) in heights.iter().enumerate() {
            tops.push(at);
            at += h + gaps.get(l).copied().unwrap_or(0);
        }
        let height = at;

        // Element rows: (first, last) the route uses at the upstream and downstream sides.
        let rows: Vec<(i32, i32)> = self
            .elems
            .iter()
            .map(|el| {
                let (top, h) = (tops[el.layer], heights[el.layer]);
                let bottom = top + h.max(1) - 1;
                match el.kind {
                    Kind::Dummy => (top, bottom),
                    // Proxies and titles keep to the border row.
                    Kind::Proxy(Side::Top) => (top, top),
                    Kind::Proxy(Side::Bottom) => (bottom, bottom),
                    Kind::Title if el.layer == 0 => (top, top + el.main - 1),
                    Kind::Title => (bottom + 1 - el.main, bottom),
                    _ => {
                        let first = top + (h - el.main) / 2;
                        (first, first + el.main - 1)
                    }
                }
            })
            .collect();
        let rect = |e: usize| {
            let el = self.elems[e];
            Rect::new(x[e] - el.cross / 2, rows[e].0, el.cross, el.main)
        };

        let mut placed = Placed {
            size: swap_if(self.dir, Size::new(width, height)),
            dummies: self.dummies,
            ..Placed::default()
        };
        let real = |p: Point| to_real(self.dir, height, p);
        let real_rect = |r: Rect| rect_to_real(self.dir, height, r);

        for (e, el) in self.elems.iter().enumerate() {
            match el.kind {
                Kind::Item(Item::Node(n)) => placed.nodes.push((n, real_rect(rect(e)))),
                Kind::Item(Item::Cluster(c)) => placed.clusters.push((c, real_rect(rect(e)))),
                Kind::Label => placed
                    .labels
                    .push((self.label_edge[&e], real_rect(rect(e)))),
                Kind::Proxy(side) => {
                    let p = self.proxy_of[&e];
                    placed.ports.insert((p.edge, side), x[e] - width / 2);
                }
                Kind::Title => placed.title = Some(real_rect(rect(e))),
                Kind::Dummy => {}
            }
        }
        if let Some(t) = side_title {
            placed.title = Some(Rect::new(self.sp.cluster_main_pad, 0, t.w, t.h));
        }
        // Empty unless this is the diagram scope of a graph with lanes.
        for (k, (&c, &(start, w))) in self.b.lanes.iter().zip(&bands).enumerate() {
            let r = real_rect(Rect::new(start, 0, w, height));
            placed.clusters.push((c, r));
            let t = self.lane_title(k);
            if t.w > 0 {
                let inset = if horizontal(self.dir) {
                    self.sp.cluster_main_pad
                } else {
                    self.sp.cluster_cross_pad
                };
                placed
                    .lane_titles
                    .push((c, Rect::new(r.x + inset, r.y, t.w, t.h)));
            }
        }

        let mut points_of = vec![Vec::new(); self.chains.len()];
        for (i, &(u, v, c)) in segments.iter().enumerate() {
            let points: &mut Vec<Point> = &mut points_of[c];
            let (xu, xv) = (port(i, true), port(i, false));
            if let Some(at) = level[i] {
                let row = rows[u].0 + (self.elems[u].main - 1) / 2;
                points.push(real(Point::new(at, row)));
                points.push(real(Point::new(xv, row)));
                points.push(real(Point::new(xv, rows[v].0)));
                continue;
            }
            points.push(real(Point::new(xu, rows[u].1)));
            if let Some(t) = track_of[i] {
                let l = self.elems[u].layer;
                let row =
                    tops[l] + heights[l] + track_start[l] + self.sp.track_gap * (t as i32 + 1);
                points.push(real(Point::new(xu, row)));
                points.push(real(Point::new(xv, row)));
            }
            points.push(real(Point::new(xv, rows[v].0)));
        }
        for (chain, mut points) in self.chains.iter().zip(points_of) {
            if chain.flip {
                points.reverse();
            }
            placed.pieces.push((chain.edge, chain.key, points));
        }
        for (i, f) in self.flats.iter().enumerate() {
            let l = self.elems[f.u].layer;
            let (ru, rv) = (rect(f.u), rect(f.v));
            let points = if f.straight {
                let row = tops[l] + (heights[l] - 1) / 2;
                if let Some(size) = self.label_size(f.edge) {
                    let (left, right, ends) = if ru.x < rv.x {
                        (ru, rv, [f.u, f.v])
                    } else {
                        (rv, ru, [f.v, f.u])
                    };
                    let [before, after] = ends.map(|e| self.flat_side(e, *f));
                    let start = left.right() + 1 + before;
                    let slack = right.x - after - start - size.w;
                    let y = tops[l] + (heights[l] - size.h) / 2;
                    let label = Rect::new(start + slack / 2, y, size.w, size.h);
                    placed.labels.push((f.edge, real_rect(label)));
                }
                if ru.x < rv.x {
                    vec![Point::new(ru.right(), row), Point::new(rv.x, row)]
                } else {
                    vec![Point::new(ru.x, row), Point::new(rv.right(), row)]
                }
            } else {
                let (xu, xv) = (flat_port(i, true), flat_port(i, false));
                let row = tops[l]
                    + heights[l]
                    + track_start[l]
                    + self.sp.track_gap * (flat_track[i] as i32 + 1);
                vec![
                    Point::new(xu, rows[f.u].1),
                    Point::new(xu, row),
                    Point::new(xv, row),
                    Point::new(xv, rows[f.v].1),
                ]
            };
            placed
                .pieces
                .push((f.edge, 0, points.into_iter().map(real).collect()));
        }

        // Where the next loop starts on each item that has several.
        let mut next: HashMap<Item, i32> = HashMap::new();
        for &(e, item) in &self.b.scopes[self.s].loops {
            let el = self.item_elem[&item];
            let r = rect(el);
            let right = r.right();
            let (depth, len) = self.b.loop_size(self.s, e);
            // The loop's ends, and the rows its label is centered in.
            let (t, bot, band) = match self.b.item_loops.get(&item).filter(|l| l.count > 1) {
                Some(l) => {
                    let at = next
                        .entry(item)
                        .or_insert(r.y + (r.h - l.main) / 2 + self.sp.loop_inset);
                    let (start, span) = (*at, self.b.loop_span(self.s, e));
                    *at += span + self.sp.loop_gap;
                    let t = start + (span - len - 1) / 2;
                    (t, t + len, (start, span))
                }
                None => {
                    let inset = self.sp.loop_inset.min((r.h - 1) / 2);
                    let layer = self.elems[el].layer;
                    let band = (tops[layer], heights[layer]);
                    (r.y + inset, r.bottom() - inset, band)
                }
            };
            let out = right + depth;
            let points = [
                Point::new(right, t),
                Point::new(out, t),
                Point::new(out, bot),
                Point::new(right, bot),
            ]
            .map(real)
            .to_vec();
            let label = self.label_size(e).map(|l| {
                let y = band.0 + (band.1 - l.h) / 2;
                real_rect(Rect::new(out + 2, y, l.w, l.h))
            });
            placed.loops.push((e, points, label));
        }

        // Notes, outward from their node in input order, centered on its layer.
        let mut reach: HashMap<(usize, bool), i32> = HashMap::new();
        for (k, note) in self.notes() {
            let Some(&el) = self.item_elem.get(&note.target) else {
                continue;
            };
            let r = rect(el);
            let size = swap_if(self.dir, note.size);
            let gap = self.sp.loop_size;
            let layer = self.elems[el].layer;
            let y = tops[layer] + (heights[layer] - size.h) / 2;
            let edge = reach.entry((el, note.after)).or_insert(if note.after {
                r.right() + self.elems[el].extra
            } else {
                r.x
            });
            let x = if note.after {
                let x = *edge + gap + 1;
                *edge = x + size.w - 1;
                x
            } else {
                let x = *edge - gap - size.w;
                *edge = x;
                x
            };
            placed
                .notes
                .push((k, real_rect(Rect::new(x, y, size.w, size.h))));
        }
        Ok(placed)
    }

    /// Whether this is a horizontal cluster in a vertical container that an edge ends at: the
    /// edge meets its real top border, where the title runs.
    fn endpoint_under_title(&self) -> bool {
        let Some(c) = self.s.checked_sub(1) else {
            return false;
        };
        let parent = self.b.cluster_parent[c].map_or(0, |p| p + 1);
        horizontal(self.dir)
            && !horizontal(self.b.directions[parent])
            && self.b.edge_end.get(c).copied().unwrap_or(false)
    }

    /// The least main-axis and cross-axis size this cluster needs for the loops on itself
    /// (LAYOUT-9).
    fn own_loops(&self) -> (i32, i32) {
        let Some(c) = self.s.checked_sub(1) else {
            return (0, 0);
        };
        let main = self.b.loops_main(Item::Cluster(c));
        let parent = self.b.cluster_parent[c].map_or(0, |p| p + 1);
        if horizontal(self.dir) == horizontal(self.b.directions[parent]) {
            (main, 0)
        } else {
            (0, main)
        }
    }

    fn cluster_spec(&self) -> Option<&'a ClusterSpec> {
        self.s.checked_sub(1).map(|c| &self.b.graph.clusters[c])
    }

    /// Notes on nodes and clusters of this scope, with their index, in input order.
    fn notes(&self) -> Vec<(usize, &'a NoteSpec)> {
        let notes: &'a [NoteSpec] = &self.b.graph.notes;
        self.b
            .scope_notes
            .get(self.s)
            .into_iter()
            .flatten()
            .filter_map(|&k| Some((k, notes.get(k)?)))
            .collect()
    }
}

#[cfg(test)]
mod tests;
