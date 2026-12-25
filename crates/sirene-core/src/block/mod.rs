//! Mermaid block diagrams (MBLOCK-*): blocks placed in a grid of columns, nested groups, and
//! edges between blocks.

pub mod layout;
mod lower;
mod parser;

use rowan::GreenNode;

pub(crate) use parser::HEADERS;

use crate::diagnostic::Diagnostic;
use crate::flowchart::Flowchart;
use crate::syntax::SyntaxNode;

/// A way a block arrow points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heading {
    Right,
    Left,
    Up,
    Down,
    /// Both left and right.
    X,
    /// Both up and down.
    Y,
}

impl Heading {
    pub fn from_text(s: &str) -> Option<Heading> {
        Some(match s {
            "right" => Heading::Right,
            "left" => Heading::Left,
            "up" => Heading::Up,
            "down" => Heading::Down,
            "x" => Heading::X,
            "y" => Heading::Y,
            _ => return None,
        })
    }
}

/// What fills one place in a group's grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    /// `chart.nodes[i]`.
    Node(usize),
    /// An empty column, from `space`.
    Space,
    /// `groups[i]`.
    Group(usize),
}

/// A place in a group's grid, `width` columns wide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub kind: CellKind,
    pub width: usize,
}

/// The diagram, or a `block` ... `end` inside it: cells in rows of `columns`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Group {
    /// `chart.subgraphs[i]`; `None` for the diagram itself.
    pub subgraph: Option<usize>,
    /// `columns N`; `None` (or `columns auto`) puts every cell in one row.
    pub columns: Option<usize>,
    pub cells: Vec<Cell>,
}

/// A block diagram (MBLOCK-2). The blocks, edges, groups, and styles are a flowchart's, so they
/// draw as flowchart nodes do; the grid places them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    pub chart: Flowchart,
    /// `groups[0]` is the diagram; group `i + 1` is `chart.subgraphs[i]`.
    pub groups: Vec<Group>,
    /// For each node, the directions it points when it is a block arrow.
    pub arrows: Vec<Option<Vec<Heading>>>,
    /// `config.block.padding`: space between blocks and inside groups; 8 unless set.
    pub padding: f32,
}

/// The largest `padding` drawn; lowering warns past it.
pub(crate) const MAX_PADDING: f32 = 10_000.0;

impl Block {
    /// `padding` as drawn: within `0..=MAX_PADDING`, and 8 when it is not a number.
    pub(crate) fn drawn_padding(&self) -> f32 {
        if self.padding.is_nan() {
            8.0
        } else {
            self.padding.clamp(0.0, MAX_PADDING)
        }
    }

    /// The group drawn for `chart.subgraphs[i]`. Lowering keeps group `i + 1` for it, so this
    /// takes constant time; a model built otherwise is searched.
    pub fn group_of(&self, subgraph: usize) -> Option<usize> {
        let g = subgraph.checked_add(1)?;
        if self
            .groups
            .get(g)
            .is_some_and(|x| x.subgraph == Some(subgraph))
        {
            return Some(g);
        }
        self.groups
            .iter()
            .position(|g| g.subgraph == Some(subgraph))
    }
}

/// The result of parsing block diagram source: a lossless syntax tree plus diagnostics.
#[derive(Debug, Clone)]
pub struct Parse {
    green: GreenNode,
    diagnostics: Vec<Diagnostic>,
}

impl Parse {
    /// Root of the syntax tree. Its text is always identical to the parsed source.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Lowers the tree to a [`Block`]. The returned diagnostics include the parser's, ordered by
    /// position.
    pub fn lower(&self) -> (Block, Vec<Diagnostic>) {
        let (block, lowering) = lower::lower(&self.syntax());
        let diagnostics = crate::diagnostic::merge(&self.diagnostics, lowering);
        log::debug!(
            "lowered a block diagram: {} blocks, {} groups, {} edges; {} diagnostics",
            block.chart.nodes.len(),
            block.chart.subgraphs.len(),
            block.chart.edges.len(),
            diagnostics.len()
        );
        (block, diagnostics)
    }
}

/// Parses block diagram source. Never fails; problems are reported as diagnostics.
pub fn parse(src: &str) -> Parse {
    let (green, diagnostics) = parser::parse(src);
    Parse { green, diagnostics }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lowering keeps groups in step with subgraphs, so finding each group is constant time;
    /// the scene asks for every group, which was quadratic in sibling groups.
    #[test]
    fn group_of_is_constant_time_for_lowered_groups() {
        let n = 20_000;
        let src = format!("block-beta\n{}", "block\nend\n".repeat(n));
        let (b, _) = parse(&src).lower();
        assert_eq!(b.chart.subgraphs.len(), n);
        let start = cpu_time::ThreadTime::now();
        for s in 0..n {
            assert_eq!(b.group_of(s), Some(s + 1));
        }
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
        assert_eq!(b.group_of(n), None);
        assert_eq!(b.group_of(usize::MAX), None);
    }

    #[test]
    fn group_of_searches_a_model_built_otherwise() {
        let group = |s| Group {
            subgraph: Some(s),
            ..Group::default()
        };
        let b = Block {
            groups: vec![Group::default(), group(1), group(0)],
            ..Block::default()
        };
        assert_eq!(b.group_of(0), Some(2));
        assert_eq!(b.group_of(1), Some(1));
        assert_eq!(b.group_of(2), None);
    }

    /// A padding past `MAX_PADDING` is a warning and the default is kept; a model built with
    /// one is drawn with it clamped.
    #[test]
    fn padding_is_bounded() {
        let src =
            |p: &str| format!("---\nconfig:\n  block:\n    padding: {p}\n---\nblock-beta\na b\n");
        let (b, d) = parse(&src("1e30")).lower();
        assert_eq!(b.padding, 8.0);
        assert!(
            d.iter().any(|d| d.message.contains("padding: 1e30")),
            "{d:?}"
        );
        let (b, d) = parse(&src("10000")).lower();
        assert_eq!((b.padding, d.len()), (10_000.0, 0), "{d:?}");
        for (p, drawn) in [
            (1e30, MAX_PADDING),
            (-5.0, 0.0),
            (f32::NAN, 8.0),
            (3.0, 3.0),
        ] {
            let b = Block {
                padding: p,
                ..Block::default()
            };
            assert_eq!(b.drawn_padding(), drawn);
        }
    }
}
