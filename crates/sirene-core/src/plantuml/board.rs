//! `@startboard` (PWIRE-1): columns of cards, drawn as a grid of cells.

use rowan::{TextRange, TextSize};

use crate::Diagnostic;
use crate::salt::{Grid, Lines, Widget, Wireframe};

use super::{decor, lines};
use crate::syntax::SyntaxNode;

/// The most `+` a card may have, so the grid's rows stay few.
const MAX_DEPTH: usize = 32;

/// One column: its title and the cards under it, in source order.
struct Column {
    /// Per node: its depth (0 for the title), its text, and its parent.
    nodes: Vec<(usize, String, usize)>,
}

impl Column {
    /// The node a card of `depth` goes under: the latest earlier node of a smaller depth.
    fn parent_of(&self, depth: usize) -> usize {
        let mut at = self.nodes.len() - 1;
        while depth <= self.nodes[at].0 {
            at = self.nodes[at].2;
        }
        at
    }

    /// The sub-column of each node: a first child shares its parent's, every later sibling
    /// opens a new one to the right of all so far.
    fn xs(&self) -> Vec<usize> {
        let mut xs = vec![0; self.nodes.len()];
        let mut has_child = vec![false; self.nodes.len()];
        let mut max = 0;
        for (i, node) in self.nodes.iter().enumerate().skip(1) {
            let parent = node.2;
            if has_child[parent] {
                max += 1;
                xs[i] = max;
            } else {
                has_child[parent] = true;
                xs[i] = xs[parent];
            }
        }
        xs
    }
}

pub(super) fn lower(root: &SyntaxNode) -> (Wireframe, Vec<Diagnostic>) {
    let mut d = Vec::new();
    let claimed = decor::claim(root, decor::Raw::Board, &mut d);
    let body = lines::body(root, |line| !claimed.contains(&line.range.start()));
    let mut columns: Vec<Column> = Vec::new();
    let mut at = 0;
    for line in body.split('\n') {
        let start = at;
        at += line.len() + 1;
        let text = line.trim_end();
        let trimmed = text.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let depth = trimmed.bytes().take_while(|&b| b == b'+').count();
        let label = trimmed[depth..].trim();
        let from = start + (text.len() - trimmed.len());
        let range = TextRange::new(
            TextSize::new(from as u32),
            TextSize::new((start + text.len()) as u32),
        );
        if label.is_empty() {
            d.push(Diagnostic::new(
                range,
                "expected a column title or a `+` card with text",
            ));
        } else if depth > MAX_DEPTH {
            d.push(Diagnostic::new(
                range,
                format!("cards nest at most {MAX_DEPTH} levels deep"),
            ));
        } else if depth == 0 {
            columns.push(Column {
                nodes: vec![(0, label.to_string(), 0)],
            });
        } else if let Some(column) = columns.last_mut() {
            let parent = column.parent_of(depth);
            column.nodes.push((depth, label.to_string(), parent));
        } else {
            d.push(Diagnostic::new(
                range,
                "a `+` card needs a column title before it",
            ));
        }
    }
    let rows = columns
        .iter()
        .flat_map(|c| c.nodes.iter().map(|n| n.0))
        .max()
        .map_or(0, |m| m + 1);
    let mut grid = Grid {
        lines: Lines::All,
        rows: vec![Vec::new(); rows],
        ..Grid::default()
    };
    for column in &columns {
        let xs = column.xs();
        let width = xs.iter().max().map_or(0, |m| m + 1);
        let mut cells = vec![vec![Widget::Empty; width]; rows];
        for (i, (depth, label, _)) in column.nodes.iter().enumerate() {
            cells[*depth][xs[i]] = Widget::Text(label.clone());
        }
        for (row, cells) in grid.rows.iter_mut().zip(cells) {
            row.extend(cells);
        }
    }
    (Wireframe { root: grid }, d)
}
