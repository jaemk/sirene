//! The builder every parser makes its tree with (LANGS-2).
//!
//! rowan's own `GreenNodeBuilder` interns each token and small node in a table hashed with a
//! function whose low bits depend on a text's first bytes only, so tokens such as `n1`, `n2`, ...
//! pile up in a few buckets and a source with 100,000 of them parses in quadratic time. This one
//! shares tokens through a table of fixed size instead: a repeated token (whitespace, punctuation,
//! a keyword, an id used again soon) is one allocation, and a table slot holding another token is
//! overwritten, so each token costs constant time whatever its text.

use rowan::{GreenNode, GreenToken, NodeOrToken, SyntaxKind};

use crate::syntax::SyntaxKind::ROOT;

/// How many recent tokens are shared; a power of two.
const SLOTS: usize = 1 << 10;

/// The longest token shared. Longer ones seldom repeat.
const MAX_SHARED: usize = 32;

/// Where [`Builder::start_node_at`] may later start a node.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Checkpoint(usize);

/// Builds a green tree from its tokens in order.
pub(crate) struct Builder {
    recent: Vec<Option<GreenToken>>,
    /// The open nodes: each one's kind and where its children start in `children`.
    open: Vec<(SyntaxKind, usize)>,
    children: Vec<NodeOrToken<GreenNode, GreenToken>>,
}

impl Builder {
    pub fn new() -> Builder {
        Builder {
            recent: vec![None; SLOTS],
            open: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Adds a token to the open node.
    pub fn token(&mut self, kind: SyntaxKind, text: &str) {
        let token = self.shared(kind, text);
        self.children.push(NodeOrToken::Token(token));
    }

    fn shared(&mut self, kind: SyntaxKind, text: &str) -> GreenToken {
        if text.len() > MAX_SHARED {
            return GreenToken::new(kind, text);
        }
        // FNV-1a, folded so that every byte reaches the low bits.
        let hash = text
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325 ^ u64::from(kind.0), |h: u64, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
        let slot = (hash ^ (hash >> 32)) as usize % SLOTS;
        let Some(slot) = self.recent.get_mut(slot) else {
            return GreenToken::new(kind, text);
        };
        if let Some(t) = slot
            && t.kind() == kind
            && t.text() == text
        {
            return t.clone();
        }
        slot.insert(GreenToken::new(kind, text)).clone()
    }

    /// Opens a node inside the open one.
    pub fn start_node(&mut self, kind: SyntaxKind) {
        self.open.push((kind, self.children.len()));
    }

    /// Closes the innermost open node.
    pub fn finish_node(&mut self) {
        if let Some((kind, first)) = self.open.pop() {
            let node = GreenNode::new(kind, self.children.drain(first..));
            self.children.push(NodeOrToken::Node(node));
        }
    }

    /// The current position, for a node that may turn out to start here.
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint(self.children.len())
    }

    /// Opens a node that starts at `at` and holds what was added since. A position before the
    /// open node's start counts as its start.
    pub fn start_node_at(&mut self, at: Checkpoint, kind: SyntaxKind) {
        let first = self.open.last().map_or(0, |&(_, first)| first);
        let at = at.0.clamp(first, self.children.len());
        self.open.push((kind, at));
    }

    /// The tree. Its root is the one node built; anything else is put in a `ROOT`.
    pub fn finish(mut self) -> GreenNode {
        while !self.open.is_empty() {
            self.finish_node();
        }
        match (self.children.pop(), self.children.is_empty()) {
            (Some(NodeOrToken::Node(root)), true) => root,
            (last, _) => GreenNode::new(
                ROOT.into(),
                self.children.into_iter().chain(last).collect::<Vec<_>>(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::SyntaxKind::*;
    use crate::syntax::SyntaxNode;

    #[test]
    fn builds_nested_nodes_and_checkpoints() {
        let mut b = Builder::new();
        b.start_node(ROOT.into());
        b.token(WHITESPACE.into(), " ");
        let at = b.checkpoint();
        b.token(IDENT.into(), "a");
        b.start_node_at(at, NODE.into());
        b.token(IDENT.into(), "b");
        b.finish_node();
        b.finish_node();
        let root = SyntaxNode::new_root(b.finish());
        assert_eq!(root.to_string(), " ab");
        assert_eq!(
            format!("{root:#?}"),
            "ROOT@0..3\n  WHITESPACE@0..1 \" \"\n  NODE@1..3\n    IDENT@1..2 \"a\"\n    IDENT@2..3 \"b\"\n"
        );
    }

    /// The tree is rowan's own builder's, for random tokens and nesting.
    #[test]
    fn matches_rowans_builder() {
        let mut seed = 11u64;
        let mut next = |n: u64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % n
        };
        let kinds = [WHITESPACE, IDENT, TEXT, STRING];
        for _ in 0..200 {
            let (mut ours, mut rowans) = (Builder::new(), rowan::GreenNodeBuilder::new());
            ours.start_node(ROOT.into());
            rowans.start_node(ROOT.into());
            let mut depth = 0;
            let mut at = (ours.checkpoint(), rowans.checkpoint());
            for _ in 0..next(60) {
                match next(6) {
                    0 => {
                        ours.start_node(NODE.into());
                        rowans.start_node(NODE.into());
                        depth += 1;
                        at = (ours.checkpoint(), rowans.checkpoint());
                    }
                    1 if depth > 0 => {
                        ours.finish_node();
                        rowans.finish_node();
                        depth -= 1;
                        at = (ours.checkpoint(), rowans.checkpoint());
                    }
                    2 => {
                        ours.start_node_at(at.0, SHAPE.into());
                        rowans.start_node_at(at.1, SHAPE.into());
                        depth += 1;
                    }
                    _ => {
                        let kind = kinds[next(4) as usize];
                        let text = "x".repeat(next(3) as usize * 20) + &next(9).to_string();
                        ours.token(kind.into(), &text);
                        rowans.token(kind.into(), &text);
                    }
                }
            }
            for _ in 0..=depth {
                ours.finish_node();
                rowans.finish_node();
            }
            assert_eq!(ours.finish(), rowans.finish());
        }
    }

    /// Tokens that differ only after their first bytes cost the same as any others.
    #[test]
    fn distinct_tokens_take_linear_time() {
        let start = cpu_time::ThreadTime::now();
        let mut b = Builder::new();
        b.start_node(ROOT.into());
        for i in 0..1_000_000 {
            b.token(IDENT.into(), &format!("node{i}"));
        }
        b.finish_node();
        assert_eq!(b.finish().children().len(), 1_000_000);
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    }
}
