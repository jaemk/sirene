//! Conversion of a flowchart into a layout graph.

use std::collections::HashMap;

use super::model::{Direction, Edge, Flowchart, Label, Node, Note, NoteSide, Shape, Subgraph};
use crate::layout::{ClusterSpec, EdgeSpec, Graph, Item, NodeSpec, NoteSpec, Size};

/// Sizes of flowchart elements in layout cells.
pub trait Measure {
    fn node(&self, node: &Node) -> Size;
    /// The size of an edge label, or `None` when it takes no room.
    fn edge_label(&self, label: &Label) -> Option<Size>;
    /// The room a label beside an edge's end takes, with its distance from the line and the end;
    /// empty when it takes none.
    fn end_label(&self, label: &Label) -> Size {
        let _ = label;
        Size::default()
    }
    /// As [`Measure::end_label`], for an edge from an item to itself, whose end labels are inside
    /// the loop.
    fn loop_end_label(&self, label: &Label) -> Size {
        self.end_label(label)
    }
    /// How much of an edge's route is to be straight at each end, for its arrowheads.
    fn leads(&self, edge: &Edge) -> [i32; 2] {
        let _ = edge;
        [0, 0]
    }
    /// How wide the arrowheads at an edge's ends on `node` may make it: the width across the line
    /// of the one at the edge's source (`end` 0) or target (1), with a gap, or 0 for none.
    fn head(&self, edge: &Edge, end: usize, node: &Node) -> i32 {
        let _ = (edge, end, node);
        0
    }
    /// The size of a subgraph's title, starting on its top border; empty for no title.
    fn subgraph_title(&self, subgraph: &Subgraph) -> Size;
    /// The size of a note's box.
    fn note(&self, label: &Label) -> Size;
    /// The middle of line `row` of a node (its label's lines, then each section's rows), in
    /// cells from the node's top; `None` when there is no such line.
    fn row(&self, node: &Node, row: usize) -> Option<i32> {
        let _ = (node, row);
        None
    }
    /// Every line's middle as [`Measure::row`] gives it, for a measure that finds them together
    /// faster than one by one; `None` asks for them by `row`.
    fn rows(&self, node: &Node) -> Option<Vec<i32>> {
        let _ = node;
        None
    }
    /// The middle of each text field of a record, in cells from the node's top left corner.
    fn fields(&self, node: &Node) -> Vec<(i32, i32)> {
        let _ = node;
        Vec::new()
    }
}

impl Flowchart {
    /// Check original endpoints before a collapsed subgraph can hide them.
    pub(crate) fn validate_edge_endpoints(&self) -> crate::Result<()> {
        let ids: std::collections::HashSet<&str> = self
            .nodes
            .iter()
            .map(|n| n.id.as_str())
            .chain(self.subgraphs.iter().map(|s| s.id.as_str()))
            .collect();
        for edge in &self.edges {
            for endpoint in [&edge.from, &edge.to] {
                if !ids.contains(endpoint.as_str()) {
                    return Err(crate::Error::new(format!(
                        "unknown edge endpoint `{endpoint}`"
                    )));
                }
            }
        }
        Ok(())
    }
    /// Each note whose target is a node or a subgraph, with that item, in the order of the
    /// layout graph's notes.
    #[doc(hidden)]
    pub fn placed_notes(&self) -> impl Iterator<Item = (Item, &Note)> {
        // Indexed only when there are notes; the first node or subgraph with an id wins.
        let mut nodes = HashMap::new();
        let mut clusters = HashMap::new();
        if !self.notes.is_empty() {
            for (i, node) in self.nodes.iter().enumerate().rev() {
                nodes.insert(node.id.as_str(), i);
            }
            for (i, s) in self.subgraphs.iter().enumerate().rev() {
                clusters.insert(s.id.as_str(), i);
            }
        }
        self.notes.iter().filter_map(move |n| {
            let item = match nodes.get(n.target.as_str()) {
                Some(&i) => Item::Node(i),
                None => Item::Cluster(*clusters.get(n.target.as_str())?),
            };
            Some((item, n))
        })
    }

    /// The layout graph of this chart: node `i` is `nodes[i]`, cluster `i` is `subgraphs[i]`,
    /// edge `i` is `edges[i]`, and note `i` is the `i`th note whose target is a node.
    ///
    /// Returns an error if an edge endpoint is neither a node nor a subgraph.
    #[doc(hidden)]
    pub fn layout_graph(&self, measure: &impl Measure) -> crate::Result<Graph> {
        let nodes: HashMap<&str, usize> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let clusters: HashMap<&str, usize> = self
            .subgraphs
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id.as_str(), i))
            .collect();
        let mut node_parent = vec![None; self.nodes.len()];
        let mut cluster_parent = vec![None; self.subgraphs.len()];
        for (i, s) in self.subgraphs.iter().enumerate() {
            for m in &s.members {
                if let Some(&c) = clusters.get(m.as_str()) {
                    cluster_parent[c] = Some(i);
                } else if let Some(&n) = nodes.get(m.as_str()) {
                    node_parent[n] = Some(i);
                }
            }
        }
        // The direction a node is laid out in: its nearest subgraph's, or the chart's.
        let direction_of = |mut parent: Option<usize>| -> Direction {
            let mut steps = 0;
            while let Some(c) = parent {
                if let Some(d) = self.subgraphs[c].direction {
                    return d;
                }
                parent = cluster_parent[c];
                steps += 1;
                if steps > self.subgraphs.len() {
                    break;
                }
            }
            self.direction
        };
        let item = |id: &str| -> crate::Result<Item> {
            match clusters.get(id) {
                Some(&c) => Ok(Item::Cluster(c)),
                None => nodes
                    .get(id)
                    .copied()
                    .map(Item::Node)
                    .ok_or_else(|| crate::Error::new(format!("unknown edge endpoint `{id}`"))),
            }
        };
        // Each anchored node's row middles, found on its first anchor (a table can anchor an
        // edge on each of its rows).
        let mut middles: HashMap<usize, Option<Vec<i32>>> = HashMap::new();
        let mut fields: HashMap<usize, Vec<(i32, i32)>> = HashMap::new();
        let mut anchor = |end: Item, row: Option<usize>| match end {
            Item::Node(n) => {
                let row = row?;
                let node = self.nodes.get(n)?;
                let level = matches!(
                    direction_of(node_parent[n]),
                    Direction::LeftRight | Direction::RightLeft
                );
                if node.record.is_some() {
                    let all = fields.entry(n).or_insert_with(|| measure.fields(node));
                    return all.get(row).map(|&(x, y)| if level { y } else { x });
                }
                // Rows are stacked, so they have no place of their own along a top or bottom.
                if !level {
                    return None;
                }
                match middles.entry(n).or_insert_with(|| measure.rows(node)) {
                    Some(all) => all.get(row).copied(),
                    None => measure.row(node, row),
                }
            }
            Item::Cluster(_) => None,
        };
        Ok(Graph {
            direction: self.direction,
            nodes: self
                .nodes
                .iter()
                .zip(&node_parent)
                .map(|(n, &parent)| {
                    let mut size = measure.node(n);
                    // A fork bar lies across the direction of flow.
                    if n.shape == Shape::Fork
                        && matches!(
                            direction_of(parent),
                            Direction::LeftRight | Direction::RightLeft
                        )
                    {
                        size = Size::new(size.h, size.w);
                    }
                    NodeSpec { size, parent }
                })
                .collect(),
            clusters: self
                .subgraphs
                .iter()
                .zip(cluster_parent.iter().copied())
                .map(|(s, parent)| ClusterSpec {
                    parent,
                    direction: s.direction,
                    title: measure.subgraph_title(s),
                    lane: self.lanes && parent.is_none(),
                })
                .collect(),
            edges: self
                .edges
                .iter()
                .map(|e| {
                    let (from, to) = (item(&e.from)?, item(&e.to)?);
                    let head = |end: usize, at: Item| match at {
                        Item::Node(n) => measure.head(e, end, &self.nodes[n]),
                        Item::Cluster(_) => 0,
                    };
                    Ok(EdgeSpec {
                        from,
                        to,
                        min_len: u32::from(e.length),
                        label: e.label.as_ref().and_then(|l| measure.edge_label(l)),
                        ends: [&e.start_label, &e.end_label].map(|l| match l {
                            Some(l) if from == to => measure.loop_end_label(l),
                            Some(l) => measure.end_label(l),
                            None => Size::default(),
                        }),
                        leads: measure.leads(e),
                        heads: [head(0, from), head(1, to)],
                        constraint: e.constraint,
                        ports: e.ports,
                        anchors: [anchor(from, e.rows[0]), anchor(to, e.rows[1])],
                    })
                })
                .collect::<crate::Result<_>>()?,
            notes: self
                .placed_notes()
                .map(|(target, n)| NoteSpec {
                    target,
                    size: if n.bare {
                        measure.edge_label(&n.label).unwrap_or_default()
                    } else {
                        measure.note(&n.label)
                    },
                    after: n.side == NoteSide::After,
                })
                .collect(),
            same_rank: self
                .same_rank
                .iter()
                .map(|group| {
                    group
                        .iter()
                        .filter_map(|id| nodes.get(id.as_str()).copied())
                        .collect()
                })
                .collect(),
            end_ranks: self
                .end_ranks
                .iter()
                .map(|(end, group)| {
                    let group = group
                        .iter()
                        .filter_map(|id| nodes.get(id.as_str()).copied())
                        .collect();
                    (*end, group)
                })
                .collect(),
            ordering: self
                .ordering
                .iter()
                .filter_map(|(id, order)| Some((nodes.get(id.as_str()).copied()?, *order)))
                .collect(),
            groups: self
                .groups
                .iter()
                .map(|group| {
                    group
                        .iter()
                        .filter_map(|id| nodes.get(id.as_str()).copied())
                        .collect()
                })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// Counts the row lookups; every line's middle is its index.
    #[derive(Default)]
    struct Count {
        row: Cell<usize>,
        rows: Cell<usize>,
    }

    impl Measure for Count {
        fn node(&self, _: &Node) -> Size {
            Size::new(10, 10)
        }
        fn edge_label(&self, _: &Label) -> Option<Size> {
            None
        }
        fn subgraph_title(&self, _: &Subgraph) -> Size {
            Size::default()
        }
        fn note(&self, _: &Label) -> Size {
            Size::default()
        }
        fn row(&self, _: &Node, row: usize) -> Option<i32> {
            self.row.set(self.row.get() + 1);
            i32::try_from(row).ok()
        }
        fn rows(&self, node: &Node) -> Option<Vec<i32>> {
            self.rows.set(self.rows.get() + 1);
            let n = node.sections.iter().map(Vec::len).sum::<usize>() + 1;
            Some((0..n).filter_map(|r| i32::try_from(r).ok()).collect())
        }
    }

    fn json_fan(items: usize) -> String {
        let items: Vec<String> = (0..items).map(|i| format!("{{\"k{i}\": {i}}}")).collect();
        format!("@startjson\n[{}]\n@endjson\n", items.join(", "))
    }

    /// A table with a nested value on each row anchors an edge on each row; its rows are
    /// measured once, not once per edge.
    #[test]
    fn row_anchors_measure_each_node_once() {
        let lowered = crate::diagram::lower(&json_fan(50));
        let crate::diagram::Diagram::Graph(chart) = &lowered.diagram else {
            panic!("not a graph");
        };
        let count = Count::default();
        let graph = chart.layout_graph(&count).expect("layout graph");
        let anchored = graph
            .edges
            .iter()
            .filter(|e| e.anchors[0].is_some())
            .count();
        assert!(anchored >= 50, "{anchored}");
        assert_eq!((count.rows.get(), count.row.get()), (1, 0));
    }

    #[test]
    fn many_row_anchors_draw_quickly() {
        let lowered = crate::diagram::lower(&json_fan(8_000));
        let start = cpu_time::ThreadTime::now();
        let svg = lowered.svg(&crate::Theme::default()).expect("svg");
        assert!(svg.contains("k7999"));
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
    }
}
