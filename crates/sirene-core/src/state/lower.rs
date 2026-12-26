//! Lowers a state diagram syntax tree to the graph model (MSTATE-2).

use std::collections::{HashMap, HashSet};

use rowan::TextRange;

use super::shown;
use crate::diagnostic::Diagnostic;
use crate::flowchart::{
    Arrow, ClassDef, Click, Direction, Edge, Flowchart, Label, Node, Note, NoteSide, Shape, Stroke,
    Style, Subgraph,
};
use crate::flowchart::{formula, text};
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
    for c in root.descendants().filter(|n| n.kind() == COMPOSITE) {
        if let Some(id) = token(&c, IDENT) {
            l.composites.insert(id.text().to_owned());
        }
    }
    l.block(root, ROOT_SCOPE);
    l.finish()
}

/// The container id of the diagram itself.
const ROOT_SCOPE: &str = "";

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

/// A label from description text: `<br>` and `\n` sequences break lines.
fn label(raw: &str) -> Label {
    text::label(&raw.trim().replace("\\n", "\n"), false)
}

#[derive(Default)]
struct Lowerer {
    chart: Flowchart,
    diagnostics: Vec<Diagnostic>,
    node_index: HashMap<String, usize>,
    /// Ids declared with `state X {`.
    composites: HashSet<String>,
    /// Lowered composite states and regions, in the order they open.
    subgraphs: Vec<Subgraph>,
    /// The index in `subgraphs` of the first with each id.
    subgraph_index: HashMap<String, usize>,
    /// Members of each container, by container id.
    members: HashMap<String, Vec<String>>,
    /// `(container, member)` pairs in `members`.
    listed: HashSet<(String, String)>,
    /// The container of each node and subgraph.
    parent: HashMap<String, String>,
    /// Container ids that are regions.
    regions: HashSet<String>,
    /// States given a description, whose later descriptions add lines.
    described: HashSet<String>,
    /// `class`, `style`, and `:::` statements, applied once every state exists.
    styling: Vec<(String, Styling, TextRange)>,
    /// The text after each `click`, applied once every state exists.
    clicks: Vec<(String, TextRange)>,
    /// The source range of each edge, for the region check.
    edge_ranges: Vec<TextRange>,
    /// The index in `chart.classes` of each `classDef` name.
    class_index: HashMap<String, usize>,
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

    fn push_subgraph(&mut self, s: Subgraph) {
        self.subgraph_index
            .entry(s.id.clone())
            .or_insert(self.subgraphs.len());
        self.subgraphs.push(s);
    }

    /// The first subgraph with `id`.
    fn subgraph_mut(&mut self, id: &str) -> Option<&mut Subgraph> {
        let &i = self.subgraph_index.get(id)?;
        Some(&mut self.subgraphs[i])
    }

    fn add_member(&mut self, container: &str, id: &str) {
        if self.listed.insert((container.to_owned(), id.to_owned())) {
            let list = self.members.entry(container.to_owned()).or_default();
            list.push(id.to_owned());
        }
        self.parent
            .entry(id.to_owned())
            .or_insert_with(|| container.to_owned());
    }

    /// The node `id`, created in `container` with `shape` and `label` if new.
    fn node(&mut self, id: &str, container: &str, shape: Shape, label: Label) -> usize {
        if let Some(&i) = self.node_index.get(id) {
            return i;
        }
        let i = self.chart.nodes.len();
        self.chart.nodes.push(Node {
            id: id.to_owned(),
            label,
            shape,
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
        self.node_index.insert(id.to_owned(), i);
        self.add_member(container, id);
        i
    }

    /// The id a `STATE_REF` names, creating its state. `[*]` is the start state of `container`
    /// as a source and its end state as a target.
    fn reference(&mut self, r: &SyntaxNode, container: &str, target: bool) -> Option<String> {
        let id = if token(r, STAR).is_some() {
            let (suffix, shape) = if target {
                ("end", Shape::FramedCircle)
            } else {
                ("start", Shape::SmallCircle)
            };
            let id = format!("{container}:[*]{suffix}");
            self.node(&id, container, shape, Label::default());
            id
        } else {
            let name = token(r, IDENT)?.text().to_owned();
            if !self.composites.contains(&name) {
                let label = Label::plain(&name);
                self.node(&name, container, Shape::Rounded, label);
            }
            name
        };
        let class = tokens(r)
            .skip_while(|t| t.kind() != TRIPLE_COLON)
            .find(|t| t.kind() == IDENT);
        if let Some(class) = class {
            self.styling.push((
                id.clone(),
                Styling::Class(class.text().to_owned()),
                r.text_range(),
            ));
        }
        if let Some(i) = self.node_index.get(&id) {
            self.chart.nodes[*i].mentions.push(r.text_range());
        }
        Some(id)
    }

    /// Lowers the statements of `parent` into `container`, splitting them into concurrent
    /// regions at `--`. Returns the last `direction`.
    fn block(&mut self, parent: &SyntaxNode, container: &str) -> Option<Direction> {
        let stmts: Vec<SyntaxNode> = parent.children().collect();
        let splits = stmts.iter().filter(|s| s.kind() == REGION_STMT).count();
        if splits > 0 && container == ROOT_SCOPE {
            for s in stmts.iter().filter(|s| s.kind() == REGION_STMT) {
                self.warning(
                    s.text_range(),
                    "`--` separates regions only inside a composite state",
                );
            }
        }
        let regions = splits > 0 && container != ROOT_SCOPE;
        let mut region = 0;
        let mut scope = container.to_owned();
        if regions {
            let first = stmts
                .first()
                .map_or_else(TextRange::default, |s| s.text_range());
            scope = self.open_region(container, region, first);
        }
        let mut direction = None;
        for stmt in &stmts {
            match stmt.kind() {
                REGION_STMT if regions => {
                    region += 1;
                    scope = self.open_region(container, region, stmt.text_range());
                }
                DIRECTION_STMT => {
                    let dir = text_of(stmt, DIR).and_then(|d| Direction::from_text(&d));
                    if container == ROOT_SCOPE {
                        if let Some(d) = dir {
                            self.chart.direction = d;
                        }
                    } else {
                        direction = dir.or(direction);
                    }
                }
                TRANSITION_STMT => self.transition(stmt, &scope),
                STATE_STMT => self.state(stmt, &scope),
                DESCRIPTION_STMT => self.description(stmt, &scope),
                COMPOSITE => self.composite(stmt, &scope),
                NOTE_STMT => self.note(stmt, &scope),
                CLASSDEF_STMT => self.class_def(stmt),
                CLASS_STMT => self.class(stmt),
                STYLE_STMT => self.style(stmt),
                ACC_TITLE_STMT => self.chart.acc_title = text_of(stmt, ACC_TEXT),
                ACC_DESCR_STMT => self.chart.acc_descr = text_of(stmt, ACC_TEXT),
                CLICK_STMT => {
                    let text = text_of(stmt, TEXT).unwrap_or_default();
                    self.clicks.push((text, stmt.text_range()));
                }
                _ => {}
            }
        }
        direction
    }

    /// Starts region `k` of `container`, opened at `range`, and returns its id. A composite
    /// state declared again adds to the regions it already has.
    fn open_region(&mut self, container: &str, k: usize, range: TextRange) -> String {
        let id = format!("{container}:{k}");
        if self.subgraph_index.contains_key(&id) {
            return id;
        }
        self.push_subgraph(Subgraph {
            id: id.clone(),
            title: Label::default(),
            direction: None,
            members: Vec::new(),
            classes: Vec::new(),
            styles: Vec::new(),
            click: None,
            tooltip: None,
            metadata: Vec::new(),
            range,
            region: true,
        });
        self.regions.insert(id.clone());
        self.add_member(container, &id);
        id
    }

    fn transition(&mut self, stmt: &SyntaxNode, scope: &str) {
        let refs: Vec<SyntaxNode> = stmt.children().filter(|n| n.kind() == STATE_REF).collect();
        let [from, to] = refs.as_slice() else {
            return;
        };
        let (Some(from), Some(to)) = (
            self.reference(from, scope, false),
            self.reference(to, scope, true),
        ) else {
            return;
        };
        let label = token(stmt, TEXT).and_then(|tok| {
            let text = tok.text().trim();
            let label = (!text.is_empty()).then(|| label(text))?;
            self.check(&tok, &label);
            Some(label)
        });
        self.edge_ranges.push(stmt.text_range());
        self.chart.edges.push(Edge {
            id: None,
            from,
            to,
            stroke: Stroke::Normal,
            start: None,
            end: Some(Arrow::Point),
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

    /// `state "Desc" as s`, `state s <<fork>>`, `state s : Desc`, or a bare state.
    fn state(&mut self, stmt: &SyntaxNode, scope: &str) {
        if let Some(r) = child(stmt, STATE_REF) {
            self.reference(&r, scope, false);
            return;
        }
        let Some(id) = token(stmt, IDENT).map(|t| t.text().to_owned()) else {
            return;
        };
        if self.composites.contains(&id) {
            return;
        }
        self.stmt_class(stmt, &id);
        let stereotype = text_of(stmt, STEREOTYPE);
        let kind = stereotype.as_deref().map(|s| {
            s.trim_matches(['<', '>', '[', ']'])
                .trim()
                .to_ascii_lowercase()
        });
        let shape = match (kind.as_deref(), stereotype.as_deref()) {
            (None, _) | (_, None) => Shape::Rounded,
            (Some("fork" | "join"), _) => Shape::Fork,
            (Some("choice"), _) => Shape::Diamond,
            (_, Some(other)) => {
                self.warning(
                    stmt.text_range(),
                    format!("`{other}` states are not supported; drawing a plain state"),
                );
                Shape::Rounded
            }
        };
        let plain = shape == Shape::Rounded;
        let i = self.node(&id, scope, shape, Label::plain(&id));
        let node = &mut self.chart.nodes[i];
        node.mentions.push(stmt.text_range());
        if !plain {
            node.shape = shape;
            node.label = Label::default();
        }
        if let Some(s) = token(stmt, STRING) {
            let l = label(text::unquote(s.text()));
            self.check(&s, &l);
            self.chart.nodes[i].label = l;
            self.described.insert(id.clone());
        }
        if let Some(t) = token(stmt, TEXT) {
            self.describe(&id, &t);
        }
    }

    /// The class of `state id:::class`.
    fn stmt_class(&mut self, stmt: &SyntaxNode, id: &str) {
        let class = tokens(stmt)
            .skip_while(|t| t.kind() != TRIPLE_COLON)
            .find(|t| t.kind() == IDENT);
        if let Some(class) = class {
            self.styling.push((
                id.to_owned(),
                Styling::Class(class.text().to_owned()),
                stmt.text_range(),
            ));
        }
    }

    fn description(&mut self, stmt: &SyntaxNode, scope: &str) {
        let Some(r) = child(stmt, STATE_REF) else {
            return;
        };
        let Some(id) = self.reference(&r, scope, false) else {
            return;
        };
        match token(stmt, TEXT) {
            Some(t) => self.describe(&id, &t),
            None => self.describe_text(&id, ""),
        }
    }

    /// Sets the description of `id` from the text token `t`, or adds a line to it.
    fn describe(&mut self, id: &str, t: &SyntaxToken) {
        let new = label(t.text());
        self.check(t, &new);
        self.describe_label(id, new);
    }

    fn describe_text(&mut self, id: &str, t: &str) {
        self.describe_label(id, label(t));
    }

    /// Sets the description of `id` to `new`, or adds its lines to it.
    fn describe_label(&mut self, id: &str, new: Label) {
        let first = self.described.insert(id.to_owned());
        let target = match self.node_index.get(id) {
            Some(&i) => &mut self.chart.nodes[i].label,
            None => match self.subgraph_mut(id) {
                Some(s) => &mut s.title,
                None => return,
            },
        };
        if first {
            *target = new;
        } else {
            target.text.push('\n');
            target.text.push_str(&new.text);
        }
    }

    fn composite(&mut self, stmt: &SyntaxNode, scope: &str) {
        let Some(id) = token(stmt, IDENT).map(|t| t.text().to_owned()) else {
            return;
        };
        self.stmt_class(stmt, &id);
        if self.subgraph_index.contains_key(&id) {
            self.warning(
                stmt.text_range(),
                format!("composite state `{id}` is already defined; adding to it"),
            );
        } else {
            let title = token(stmt, STRING).map_or_else(
                || Label::plain(&id),
                |s| {
                    let l = label(text::unquote(s.text()));
                    self.check(&s, &l);
                    l
                },
            );
            if token(stmt, STRING).is_some() {
                self.described.insert(id.clone());
            }
            self.push_subgraph(Subgraph {
                id: id.clone(),
                title,
                direction: None,
                members: Vec::new(),
                classes: Vec::new(),
                styles: Vec::new(),
                click: None,
                tooltip: None,
                metadata: Vec::new(),
                range: stmt.text_range(),
                region: false,
            });
            self.add_member(scope, &id);
        }
        let direction = self.block(stmt, &id);
        if let Some(d) = direction
            && let Some(s) = self.subgraph_mut(&id)
        {
            s.direction = Some(d);
        }
    }

    fn note(&mut self, stmt: &SyntaxNode, scope: &str) {
        // The parser has reported it.
        if child(stmt, ERROR).is_some() {
            return;
        }
        let Some(side) = text_of(stmt, SIDE) else {
            self.warning(
                stmt.text_range(),
                "floating notes are not supported; ignoring it",
            );
            return;
        };
        let Some(target) = text_of(stmt, IDENT) else {
            return;
        };
        // A note on a composite state sits beside its box.
        if !self.composites.contains(&target) {
            let label = Label::plain(target.clone());
            self.node(&target, scope, Shape::Rounded, label);
        }
        let body: Vec<String> = token(stmt, TEXT)
            .map(|t| {
                t.text()
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let note = text::label(&body.join("\n"), false);
        if let Some(t) = token(stmt, TEXT) {
            self.check(&t, &note);
        }
        self.chart.notes.push(Note {
            bare: false,
            target,
            side: if side == "left" {
                NoteSide::Before
            } else {
                NoteSide::After
            },
            label: note,
            styles: Vec::new(),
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
        for name in tokens(&names).filter(|t| t.kind() == IDENT) {
            let name = name.text();
            match self.class_index.get(name) {
                Some(&i) => self.chart.classes[i].styles.extend(styles.iter().cloned()),
                None => {
                    self.class_index
                        .insert(name.to_owned(), self.chart.classes.len());
                    self.chart.classes.push(ClassDef {
                        name: name.to_owned(),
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

    /// The containers holding `id`, outermost first.
    fn chain(&self, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = self.parent.get(id);
        while let Some(c) = at {
            if c == ROOT_SCOPE || out.contains(c) {
                break;
            }
            out.push(c.clone());
            at = self.parent.get(c);
        }
        out.reverse();
        out
    }

    /// `click s "url" "tooltip"` or `click s href "url"` (MSTATE-5).
    fn click(&mut self, text: &str, range: TextRange) {
        let Some((id, click, tooltip)) = text::click("click", text) else {
            self.warning(
                range,
                "expected a state and a link after `click`; ignoring it",
            );
            return;
        };
        let message = if matches!(click, Click::Callback { .. }) {
            Some("callbacks are not supported in state diagrams; ignoring it".to_owned())
        } else if let Some(&i) = self.node_index.get(&id) {
            let problem = click.problem();
            let node = &mut self.chart.nodes[i];
            node.click = Some(click);
            node.tooltip = tooltip;
            problem
        } else if self.subgraph_index.contains_key(&id) {
            Some(format!(
                "`{id}` is a composite state, which takes no link; ignoring it"
            ))
        } else {
            Some(format!("`click` refers to unknown state `{id}`"))
        };
        if let Some(message) = message {
            self.warning(range, message);
        }
    }

    fn finish(mut self) -> (Flowchart, Vec<Diagnostic>) {
        for (text, range) in std::mem::take(&mut self.clicks) {
            self.click(&text, range);
        }
        for (id, styling, range) in std::mem::take(&mut self.styling) {
            let (classes, styles) = if let Some(&i) = self.node_index.get(&id) {
                let n = &mut self.chart.nodes[i];
                (&mut n.classes, &mut n.styles)
            } else if let Some(&s) = self.subgraph_index.get(&id) {
                let s = &mut self.subgraphs[s];
                (&mut s.classes, &mut s.styles)
            } else {
                self.warning(range, format!("unknown state `{id}`"));
                continue;
            };
            match styling {
                Styling::Class(c) => classes.push(c),
                Styling::Styles(s) => styles.extend(s),
            }
        }

        // MSTATE-4: a transition between two regions of one composite state.
        let mut keep = Vec::new();
        for (e, range) in self.chart.edges.iter().zip(&self.edge_ranges) {
            let (a, b) = (self.chain(&e.from), self.chain(&e.to));
            let split = a
                .iter()
                .zip(&b)
                .find(|(x, y)| x != y)
                .is_some_and(|(x, y)| self.regions.contains(x) && self.regions.contains(y));
            let nested = e.from != e.to && (a.contains(&e.to) || b.contains(&e.from));
            keep.push(!split && !nested);
            if split {
                self.diagnostics.push(Diagnostic::warning(
                    *range,
                    format!(
                        "transitions between concurrent regions are not supported; ignoring `{} --> {}`",
                        shown(&e.from),
                        shown(&e.to)
                    ),
                ));
            } else if nested {
                self.diagnostics.push(Diagnostic::warning(
                    *range,
                    format!(
                        "transitions between a composite state and a state inside it are not supported; ignoring `{} --> {}`",
                        shown(&e.from),
                        shown(&e.to)
                    ),
                ));
            }
        }
        let mut k = keep.into_iter();
        self.chart.edges.retain(|_| k.next().unwrap_or(true));

        for s in &mut self.subgraphs {
            s.members = self.members.remove(&s.id).unwrap_or_default();
        }
        self.chart.subgraphs = self.subgraphs;
        (self.chart, self.diagnostics)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn composite_declared_twice_keeps_its_regions() {
        let src = "stateDiagram-v2\n  state A {\n    a --> b\n    --\n    c --> d\n  }\n  state A {\n    e --> f\n    --\n    g --> h\n  }\n";
        let lowered = crate::state::parse(src).lower();
        let chart = lowered.flowchart;
        let members = |id: &str| -> Vec<&str> {
            let s = chart
                .subgraphs
                .iter()
                .filter(|s| s.id == id)
                .collect::<Vec<_>>();
            assert_eq!(s.len(), 1, "one subgraph `{id}`");
            s[0].members.iter().map(String::as_str).collect()
        };
        assert_eq!(members("A"), ["A:0", "A:1"]);
        assert_eq!(members("A:0"), ["a", "b", "e", "f"]);
        assert_eq!(members("A:1"), ["c", "d", "g", "h"]);
        assert_eq!(chart.subgraphs.len(), 3);
    }
}
