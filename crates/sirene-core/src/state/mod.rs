//! Mermaid state diagrams (MSTATE-*), lowered to the flowchart model.

pub mod edit;
mod lower;
mod parser;

use rowan::GreenNode;

pub(crate) use parser::HEADERS;

/// A state's id as it was written, for messages: `[*]` and PlantUML's history states have made-up
/// ids with their container's name.
pub(crate) fn shown(id: &str) -> &str {
    ["[*]", "[H*]", "[H]"]
        .into_iter()
        .find(|s| id.contains(s))
        .unwrap_or(id)
}

use crate::diagnostic::Diagnostic;
use crate::flowchart::Lowered;
use crate::syntax::SyntaxNode;

/// The result of parsing state diagram source: a lossless syntax tree plus diagnostics.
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

    /// Indented dump of the tree with kinds, ranges, and token text.
    pub fn debug_tree(&self) -> String {
        format!("{:#?}", self.syntax())
    }

    /// Lowers the tree to the graph model. The returned diagnostics include the parser's,
    /// ordered by position.
    pub fn lower(&self) -> Lowered {
        let (flowchart, lowering) = lower::lower(&self.syntax());
        let diagnostics = crate::diagnostic::merge(&self.diagnostics, lowering);
        log::debug!(
            "lowered a state diagram: {} states, {} transitions, {} composites and regions; {} diagnostics",
            flowchart.nodes.len(),
            flowchart.edges.len(),
            flowchart.subgraphs.len(),
            diagnostics.len()
        );
        Lowered {
            flowchart,
            diagnostics,
        }
    }
}

/// Parses state diagram source. Never fails; problems are reported as diagnostics.
pub fn parse(src: &str) -> Parse {
    let (green, diagnostics) = parser::parse(src);
    Parse { green, diagnostics }
}
