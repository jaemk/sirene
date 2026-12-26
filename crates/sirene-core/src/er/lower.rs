//! Lowers an ER diagram syntax tree to the graph model (MER-2).

use std::collections::{HashMap, HashSet};

use rowan::TextRange;

use super::parser::{Relation, WORDS, relation};
use crate::diagnostic::Diagnostic;
use crate::flowchart::{
    Arrow, ClassDef, Direction, Edge, Flowchart, Label, Node, Row, Shape, Stroke, Style, Subgraph,
};
use crate::flowchart::{formula, text};
use crate::lines::{MAX_DEPTH, too_deep};
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{SyntaxNode, SyntaxToken};

pub(crate) fn lower(root: &SyntaxNode) -> (Flowchart, Vec<Diagnostic>) {
    let mut l = Lowerer::default();
    for el in root.children_with_tokens() {
        if el.kind() == FRONTMATTER
            && let Some(t) = el.as_token()
        {
            l.chart.title = text::frontmatter_title(t.text());
        }
    }
    for stmt in root.children() {
        match stmt.kind() {
            DIRECTION_STMT => {
                if let Some(d) = text_of(&stmt, DIR).and_then(|d| Direction::from_text(&d)) {
                    match l.open.last() {
                        // Inside a subgraph it is that subgraph's own.
                        Some(&(g, _)) => {
                            if let Some(g) = g.and_then(|g| l.chart.subgraphs.get_mut(g)) {
                                g.direction = Some(d);
                            }
                        }
                        None => l.chart.direction = d,
                    }
                }
            }
            SUBGRAPH_HEADER => l.subgraph(&stmt),
            SUBGRAPH_END => l.end(&stmt),
            ENTITY => l.entity(&stmt),
            RELATION_STMT => l.relation(&stmt),
            CLASSDEF_STMT => l.class_def(&stmt),
            CLASS_STMT => l.class(&stmt),
            STYLE_STMT => l.style(&stmt),
            ACC_TITLE_STMT => l.chart.acc_title = text_of(&stmt, ACC_TEXT),
            ACC_DESCR_STMT => l.chart.acc_descr = text_of(&stmt, ACC_TEXT),
            _ => {}
        }
    }
    l.finish()
}

fn child(node: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxNode> {
    node.children().find(|n| n.kind() == kind)
}

fn tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.children_with_tokens().filter_map(|e| e.into_token())
}

fn token(node: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxToken> {
    tokens(node).find(|t| t.kind() == kind)
}

fn text_of(node: &SyntaxNode, kind: SyntaxKind) -> Option<String> {
    token(node, kind).map(|t| t.text().trim().to_owned())
}

/// A name token's text: quotes removed from a quoted one.
fn name(t: &SyntaxToken) -> String {
    match t.kind() {
        STRING => text::unquote(t.text()).to_owned(),
        _ => t.text().to_owned(),
    }
}

/// A name token's text as it is drawn: without its icons.
fn shown(t: &SyntaxToken) -> String {
    text::drop_icons(&name(t)).into_owned()
}

/// The marker of a cardinality symbol, read the same from either side (`|o` and `o|`).
fn marker(symbol: &str) -> Arrow {
    match symbol {
        "|o" | "o|" => Arrow::ZeroOne,
        "}o" | "o{" => Arrow::ZeroMany,
        "}|" | "|{" => Arrow::OneMany,
        _ => Arrow::One,
    }
}

/// The two ends and line of a relationship token, symbols or words (MER-1).
pub(crate) fn relationship(rel: &str) -> (Arrow, Stroke, Arrow) {
    let Some((Relation { start, dotted, end }, _)) = relation(rel) else {
        return (Arrow::One, Stroke::Normal, Arrow::One);
    };
    // Mermaid's lexer ignores case.
    let card = |s: &str| -> Arrow {
        if s.eq_ignore_ascii_case("u") {
            return Arrow::Diamond;
        }
        WORDS
            .iter()
            .find(|(w, _)| s.eq_ignore_ascii_case(w))
            .map_or_else(|| marker(s), |(_, sym)| marker(sym))
    };
    let stroke = if dotted {
        Stroke::Dotted
    } else {
        Stroke::Normal
    };
    (card(start), stroke, card(end))
}

#[derive(Default)]
struct Lowerer {
    chart: Flowchart,
    diagnostics: Vec<Diagnostic>,
    node_index: HashMap<String, usize>,
    /// Class names to indexes in the chart's classes.
    class_index: HashMap<String, usize>,
    /// `:::`, `class`, and `style`, applied once every entity exists.
    styling: Vec<(String, Styling, TextRange)>,
    /// The subgraphs waiting for their `end`, with the range of each header: an index in the
    /// chart's, or `None` for one that is not drawn (nested too deep, or in itself).
    open: Vec<(Option<usize>, TextRange)>,
    /// Subgraph ids to indexes in the chart's subgraphs.
    subgraph_index: HashMap<String, usize>,
    /// The subgraph each entity and subgraph is in.
    owners: HashMap<String, usize>,
    /// Members already reported as belonging to another subgraph, by member and subgraph.
    told: HashSet<(String, usize)>,
    /// Whether the nesting limit was reported.
    deep: bool,
}

enum Styling {
    Class(String),
    Styles(Vec<Style>),
}

impl Lowerer {
    fn warning(&mut self, range: TextRange, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::warning(range, message));
    }

    /// Reports each formula of `label`, read from `tok`, that does not typeset (LEMB-5).
    fn check(&mut self, tok: &SyntaxToken, label: &Label) {
        self.diagnostics
            .extend(formula::check_label(Some(tok), label, tok.text_range()));
    }

    /// Opens a subgraph: a new one, or one with the same id again, inside the one open.
    fn subgraph(&mut self, stmt: &SyntaxNode) {
        let range = stmt.text_range();
        let names: Vec<SyntaxToken> = tokens(stmt)
            .filter(|t| matches!(t.kind(), IDENT | STRING | TEXT))
            .collect();
        let Some(id) = names.first().map(name) else {
            return;
        };
        let index = self.subgraph_index.get(&id).copied();
        let in_itself = index.is_some_and(|i| self.open.iter().any(|(g, _)| *g == Some(i)));
        if self.open.len() >= MAX_DEPTH {
            if !std::mem::replace(&mut self.deep, true) {
                self.diagnostics
                    .push(Diagnostic::new(range, too_deep("subgraphs", MAX_DEPTH)));
            }
            self.open.push((None, range));
            return;
        }
        if in_itself {
            self.warning(range, format!("subgraph `{id}` cannot be nested in itself"));
            self.open.push((None, range));
            return;
        }
        // The title is the text in brackets, else the name.
        let title = names.get(1).or(names.first());
        let label = Label::plain(
            title
                .map(|t| shown(t).trim().to_owned())
                .unwrap_or_default(),
        );
        if let Some(t) = title {
            self.check(t, &label);
        }
        self.place(&id, range);
        let i = index.unwrap_or_else(|| {
            let i = self.chart.subgraphs.len();
            (self.chart.subgraphs).push(Subgraph::new(id.clone(), label, range));
            self.subgraph_index.insert(id, i);
            i
        });
        self.open.push((Some(i), range));
    }

    /// Closes the innermost subgraph.
    fn end(&mut self, stmt: &SyntaxNode) {
        if let Some((Some(g), header)) = self.open.pop()
            && let Some(g) = self.chart.subgraphs.get_mut(g)
            && g.range == header
        {
            g.range = header.cover(stmt.text_range());
        }
    }

    /// Whether `inner` is in subgraph `outer`, at any depth.
    fn inside(&self, inner: &str, outer: &str) -> bool {
        // Each step goes one subgraph out, and no subgraph is placed in its own descendant.
        let mut at = inner;
        while let Some(owner) = self
            .owners
            .get(at)
            .and_then(|&g| self.chart.subgraphs.get(g))
        {
            if owner.id == outer {
                return true;
            }
            at = &owner.id;
        }
        false
    }

    /// Puts the entity or subgraph `id`, named at `range`, in the innermost open subgraph. The
    /// first subgraph to name it keeps it, except that one inside that takes it over, as in
    /// Mermaid, where inner subgraphs close first.
    fn place(&mut self, id: &str, range: TextRange) {
        let Some(g) = self.open.iter().rev().find_map(|&(g, _)| g) else {
            return;
        };
        let Some(group) = self.chart.subgraphs.get(g).map(|s| s.id.clone()) else {
            return;
        };
        if id == group {
            return;
        }
        if self.inside(&group, id) {
            // A relationship to a subgraph around this one is not a member of it.
            return;
        }
        if let Some(&old) = self.owners.get(id) {
            if old == g {
                return;
            }
            let Some(owner) = self.chart.subgraphs.get(old).map(|s| s.id.clone()) else {
                return;
            };
            if !self.inside(&group, &owner) {
                if self.told.insert((id.to_owned(), g)) {
                    self.warning(
                        range,
                        format!("`{id}` already belongs to subgraph `{owner}`"),
                    );
                }
                return;
            }
        }
        self.owners.insert(id.to_owned(), g);
    }

    /// The entity an `ENTITY_REF` names, created if new, with its alias and `:::` classes.
    fn reference(&mut self, r: &SyntaxNode) -> Option<usize> {
        let names: Vec<SyntaxToken> = tokens(r)
            .filter(|t| matches!(t.kind(), IDENT | STRING))
            .collect();
        let first = names.first()?;
        let id = name(first);
        let colons = token(r, TRIPLE_COLON).map(|t| t.text_range().start());
        for t in names.iter().filter(|t| t.kind() == STRING) {
            if colons.is_none_or(|at| t.text_range().start() < at) {
                self.check(t, &Label::plain(name(t)));
            }
        }
        let i = match self.node_index.get(&id) {
            Some(&i) => i,
            None => {
                let i = self.chart.nodes.len();
                self.chart.nodes.push(Node {
                    id: id.clone(),
                    label: Label::plain(shown(first)),
                    shape: Shape::Rect,
                    sections: Vec::new(),
                    record: None,
                    classes: Vec::new(),
                    styles: Vec::new(),
                    click: None,
                    tooltip: None,
                    peripheries: 1,
                    metadata: Vec::new(),
                    mentions: Vec::new(),
                });
                self.node_index.insert(id.clone(), i);
                i
            }
        };
        self.chart.nodes[i].mentions.push(r.text_range());
        self.place(&id, r.text_range());
        for t in names.iter().skip(1) {
            match colons {
                Some(at) if t.text_range().start() > at => self.styling.push((
                    id.clone(),
                    Styling::Class(t.text().to_owned()),
                    r.text_range(),
                )),
                _ => self.chart.nodes[i].label = Label::plain(shown(t)),
            }
        }
        Some(i)
    }

    /// MER-2: an entity's attributes are one compartment of rows: type, name, keys, comment.
    fn entity(&mut self, stmt: &SyntaxNode) {
        let Some(i) = child(stmt, ENTITY_REF).and_then(|r| self.reference(&r)) else {
            return;
        };
        for a in stmt.children().filter(|n| n.kind() == ATTRIBUTE) {
            let words: Vec<String> = tokens(&a)
                .filter(|t| t.kind() == IDENT)
                .map(|t| t.text().to_owned())
                .collect();
            let [ty, field] = words.as_slice() else {
                continue;
            };
            let ty = generic(ty);
            let keys = text_of(&a, KEYS)
                .map(|k| {
                    let keys: Vec<String> = k
                        .split(',')
                        .map(|k| k.trim().to_ascii_uppercase())
                        .collect();
                    keys.join(", ")
                })
                .unwrap_or_default();
            let comment = token(&a, STRING)
                .map(|s| {
                    let c = shown(&s);
                    self.check(&s, &Label::plain(&c));
                    c
                })
                .unwrap_or_default();
            let node = &mut self.chart.nodes[i];
            if node.sections.is_empty() {
                node.sections.push(Vec::new());
            }
            node.sections[0].push(Row {
                cells: vec![ty, field.clone(), keys, comment],
                ..Row::default()
            });
        }
    }

    fn relation(&mut self, stmt: &SyntaxNode) {
        let refs: Vec<SyntaxNode> = stmt.children().filter(|n| n.kind() == ENTITY_REF).collect();
        // Every entity named is drawn, even when the statement is incomplete.
        let ends: Vec<Option<usize>> = refs.iter().map(|r| self.reference(r)).collect();
        let (Some(rel), &[Some(a), Some(b)]) = (token(stmt, RELATION), ends.as_slice()) else {
            return;
        };
        let (start, stroke, end) = relationship(rel.text());
        let label = token(stmt, TEXT).and_then(|tok| {
            let t = tok.text().trim();
            let t = if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
                &t[1..t.len() - 1]
            } else {
                t
            };
            let label = (!t.is_empty()).then(|| text::label(t, false))?;
            self.check(&tok, &label);
            Some(label)
        });
        self.chart.edges.push(Edge {
            id: None,
            from: self.chart.nodes[a].id.clone(),
            to: self.chart.nodes[b].id.clone(),
            stroke,
            start: Some(start),
            end: Some(end),
            length: 1,
            constraint: true,
            ports: [None; 2],
            rows: [None; 2],
            label,
            start_label: None,
            end_label: None,
            classes: Vec::new(),
            styles: Vec::new(),
            curve: None,
            animate: false,
            animation: None,
            click: None,
            tooltip: None,
            metadata: Vec::new(),
            range: stmt.text_range(),
        });
    }

    fn styles(&mut self, t: &SyntaxToken) -> Vec<Style> {
        let (styles, invalid) = text::styles(t.text());
        for bad in invalid {
            self.warning(
                t.text_range(),
                format!("ignoring style declaration `{bad}` without `:`"),
            );
        }
        styles
    }

    fn class_def(&mut self, stmt: &SyntaxNode) {
        let (Some(names), Some(style)) = (child(stmt, ID_LIST), token(stmt, STYLE_TEXT)) else {
            return;
        };
        let styles = self.styles(&style);
        for n in tokens(&names).filter(|t| t.kind() == IDENT) {
            let n = n.text();
            match self.class_index.get(n) {
                Some(&i) => self.chart.classes[i].styles.extend(styles.iter().cloned()),
                None => {
                    self.class_index
                        .insert(n.to_owned(), self.chart.classes.len());
                    self.chart.classes.push(ClassDef {
                        name: n.to_owned(),
                        styles: styles.clone(),
                    });
                }
            }
        }
    }

    fn class(&mut self, stmt: &SyntaxNode) {
        let Some(ids) = child(stmt, ID_LIST) else {
            return;
        };
        let classes: Vec<SyntaxToken> = tokens(stmt).filter(|t| t.kind() == IDENT).collect();
        for t in tokens(&ids).filter(|t| t.kind() == IDENT) {
            for class in &classes {
                self.styling.push((
                    t.text().to_owned(),
                    Styling::Class(class.text().to_owned()),
                    t.text_range(),
                ));
            }
        }
    }

    fn style(&mut self, stmt: &SyntaxNode) {
        let (Some(ids), Some(style)) = (child(stmt, ID_LIST), token(stmt, STYLE_TEXT)) else {
            return;
        };
        let styles = self.styles(&style);
        for t in tokens(&ids).filter(|t| t.kind() == IDENT) {
            self.styling.push((
                t.text().to_owned(),
                Styling::Styles(styles.clone()),
                t.text_range(),
            ));
        }
    }

    fn finish(mut self) -> (Flowchart, Vec<Diagnostic>) {
        if let Some(&(_, range)) = self.open.last() {
            self.diagnostics.push(Diagnostic::new(
                range,
                "unclosed `subgraph`: expected `end`",
            ));
        }
        for (id, styling, range) in std::mem::take(&mut self.styling) {
            let target = if let Some(&g) = self.subgraph_index.get(&id) {
                (self.chart.subgraphs.get_mut(g)).map(|g| (&mut g.classes, &mut g.styles))
            } else {
                (self.node_index.get(&id))
                    .and_then(|&i| self.chart.nodes.get_mut(i))
                    .map(|n| (&mut n.classes, &mut n.styles))
            };
            match (target, styling) {
                (Some((classes, _)), Styling::Class(c)) => classes.push(c),
                (Some((_, styles)), Styling::Styles(s)) => styles.extend(s),
                (None, _) => self.warning(range, format!("unknown entity `{id}`")),
            }
        }
        self.group();
        (self.chart, self.diagnostics)
    }

    /// Fills in the subgraphs' members, in the order they were first named. An entity named like
    /// a subgraph is that subgraph.
    fn group(&mut self) {
        if self.chart.subgraphs.is_empty() {
            return;
        }
        let index = &self.subgraph_index;
        self.chart.nodes.retain(|n| !index.contains_key(&n.id));
        let ids: Vec<(u32, String)> = (self.chart.nodes.iter())
            .map(|n| (n.mentions.first().map_or(0, |r| r.start().into()), &n.id))
            .chain((self.chart.subgraphs.iter()).map(|s| (s.range.start().into(), &s.id)))
            .map(|(at, id)| (at, id.clone()))
            .collect();
        let mut ids = ids;
        ids.sort_by_key(|(at, _)| *at);
        for (_, id) in ids {
            if let Some(g) = (self.owners.get(&id)).and_then(|&g| self.chart.subgraphs.get_mut(g)) {
                g.members.push(id);
            }
        }
        // As in flowcharts, an edge between a subgraph and something in it has no route
        // (LAYOUT-2).
        let nested: Vec<(TextRange, String)> = (self.chart.edges.iter())
            .filter(|e| self.inside(&e.to, &e.from) || self.inside(&e.from, &e.to))
            .map(|e| {
                let message = format!(
                    "a relationship between a subgraph and an entity inside it is not drawn; \
                     ignoring `{}` to `{}`",
                    e.from, e.to
                );
                (e.range, message)
            })
            .collect();
        for (range, message) in nested {
            self.warning(range, message);
        }
    }
}

/// `~T~` generics in a type as `<T>`, and a type in backticks as written in them.
fn generic(s: &str) -> String {
    if let Some(quoted) = s.strip_prefix('`').and_then(|s| s.strip_suffix('`')) {
        return quoted.to_owned();
    }
    let mut out = String::new();
    let mut open = false;
    for c in s.chars() {
        if c == '~' {
            out.push(if open { '>' } else { '<' });
            open = !open;
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relationships() {
        use Arrow::*;
        assert_eq!(relationship("||--o{"), (One, Stroke::Normal, ZeroMany));
        assert_eq!(relationship("}|..|{"), (OneMany, Stroke::Dotted, OneMany));
        assert_eq!(relationship("|o.-o|"), (ZeroOne, Stroke::Dotted, ZeroOne));
        assert_eq!(
            relationship("one or more to zero or many"),
            (OneMany, Stroke::Normal, ZeroMany)
        );
        assert_eq!(
            relationship("1 optionally to many(1)"),
            (One, Stroke::Dotted, OneMany)
        );
        assert_eq!(
            relationship("one or more\tto  zero or many"),
            (OneMany, Stroke::Normal, ZeroMany)
        );
        assert_eq!(
            relationship("1\toptionally to\tmany(1)"),
            (One, Stroke::Dotted, OneMany)
        );
    }

    #[test]
    fn mixed_symbols_and_words() {
        use Arrow::*;
        assert_eq!(relationship("1--1"), (One, Stroke::Normal, One));
        assert_eq!(relationship("1.-o{"), (One, Stroke::Dotted, ZeroMany));
        assert_eq!(relationship("0+ .. ONE"), (ZeroMany, Stroke::Dotted, One));
        assert_eq!(relationship("u--o{"), (Diamond, Stroke::Normal, ZeroMany));
    }

    #[test]
    fn six_byte_word_relationship_with_tabs() {
        use Arrow::*;
        assert_eq!(relationship("1\tto\t1"), (One, Stroke::Normal, One));
        assert_eq!(relationship("1 to 1"), (One, Stroke::Normal, One));
    }

    #[test]
    fn generics() {
        assert_eq!(generic("List~int~"), "List<int>");
        assert_eq!(generic("string"), "string");
    }
}
