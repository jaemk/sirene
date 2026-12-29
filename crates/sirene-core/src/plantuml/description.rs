//! PlantUML use case, component, and deployment diagrams (PDSC-*), lowered to the graph model:
//! each element is a node of its keyword's shape, each container a subgraph, and each link an
//! edge.

use std::collections::{HashMap, HashSet};

use rowan::TextRange;

use super::hide::Elements;
use super::inline;
use super::lines::{self, Common, Cursor, Line, NoteStmt, keyword, name, stereotype};
use super::link::{self, Link};
use crate::diagnostic::Diagnostic;
use crate::flowchart::{Click, Edge, Flowchart, Label, Node, Note, Shape, Style, Subgraph};
use crate::lines::MAX_DEPTH;
use crate::syntax::SyntaxNode;

pub(crate) const STATEMENT: &str = "expected a use case, component, or deployment statement \
     such as `actor A`, `(Use)`, `[Component]`, or `A --> B`";

/// Element keywords and their shapes (PDSC-2).
pub(crate) const ELEMENTS: &[(&str, Shape)] = &[
    ("actor", Shape::Actor),
    ("usecase", Shape::UseCase),
    ("component", Shape::Rect),
    ("interface", Shape::Circle),
    ("node", Shape::Rect),
    ("database", Shape::Cylinder),
    ("storage", Shape::Rounded),
    ("cloud", Shape::Cloud),
    ("folder", Shape::Folder),
    ("package", Shape::Folder),
    ("frame", Shape::FramedRect),
    ("file", Shape::Document),
    ("artifact", Shape::Document),
    ("card", Shape::Rect),
    ("agent", Shape::Rect),
    ("rectangle", Shape::Rect),
    ("archimate", Shape::Rect),
    ("process", Shape::Rect),
    ("action", Shape::Rect),
    ("label", Shape::Text),
    ("stack", Shape::StackedRect),
    ("collections", Shape::StackedRect),
    ("queue", Shape::HorizontalCylinder),
    ("hexagon", Shape::Hexagon),
    ("person", Shape::Person),
    ("boundary", Shape::Circle),
    ("control", Shape::Circle),
    ("entity", Shape::Circle),
    ("circle", Shape::Circle),
    ("port", Shape::Circle),
    ("portin", Shape::Circle),
    ("portout", Shape::Circle),
];

/// The keyword a declaration is styled by: the one written, else the first that gives `shape`
/// (`:x:` is an `actor`, `(x)` a `usecase`, `[x]` a `component`).
fn styled_as(written: &str, shape: Shape) -> String {
    if !written.is_empty() {
        return written.to_owned();
    }
    let short = match shape {
        Shape::Actor => "actor",
        Shape::UseCase => "usecase",
        Shape::Circle => "interface",
        _ => "component",
    };
    short.to_owned()
}

/// An element's name at the start of `s` (PDSC-3): `:x:` (an actor), `(x)` (a use case),
/// `[x]` (a component), `() x` (an interface), `"x"`, or `x`, each with an optional `as alias`.
/// Returns the shape its brackets give, the id, the label, and the rest of the line.
pub(crate) fn element(s: &str) -> Option<(Option<Shape>, String, String, &str)> {
    let s = s.trim_start();
    if let Some(r) = s.strip_prefix("()") {
        let (id, label, rest) = name(r)?;
        return Some((Some(Shape::Circle), id, label, rest));
    }
    let (shape, close) = match s.as_bytes().first()? {
        b':' => (Shape::Actor, ':'),
        b'(' => (Shape::UseCase, ')'),
        b'[' => (Shape::Rect, ']'),
        _ => {
            let (id, label, rest) = name(s)?;
            return Some((None, id, label, rest));
        }
    };
    let end = s[1..].find(close)? + 1;
    let inner = s[1..end].trim();
    if inner.is_empty() {
        return None;
    }
    // A `/` after the bracket is PlantUML's business variant, drawn alike.
    let rest = s[end + 1..].trim_start();
    let rest = rest.strip_prefix('/').unwrap_or(rest).trim_start();
    let label = lines::text(inner);
    if let Some(after) = keyword(rest, "as") {
        let (alias, rest) = alias(after)?;
        return Some((Some(shape), alias, label, rest));
    }
    Some((Some(shape), inner.to_owned(), label, rest))
}

/// The alias after `as`: a bracketed element's inner text, or a name. Does not recurse, so a
/// chain of `as` stays flat (the rest is left for the caller).
fn alias(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    let close = match s.as_bytes().first()? {
        b':' => ':',
        b'(' if !s.starts_with("()") => ')',
        b'[' => ']',
        _ => {
            let r = s.strip_prefix("()").unwrap_or(s);
            let (id, _, rest) = name(r)?;
            return Some((id, rest));
        }
    };
    let end = s[1..].find(close)? + 1;
    let inner = s[1..end].trim();
    if inner.is_empty() {
        return None;
    }
    let rest = s[end + 1..].trim_start();
    let rest = rest.strip_prefix('/').unwrap_or(rest).trim_start();
    Some((inner.to_owned(), rest))
}

/// What follows an element's name: stereotypes, a color, a link, a `[description]`, and a `{`.
#[derive(Default)]
struct Decor {
    stereotypes: Vec<String>,
    /// The `$tag`s that `hide` and `remove` lines name.
    tags: Vec<String>,
    styles: Vec<Style>,
    description: Option<String>,
    click: Option<Click>,
    tooltip: Option<String>,
    open: bool,
}

/// An open `{` block: a container, or `together` (no subgraph).
struct Open {
    subgraph: Option<usize>,
    range: TextRange,
}

struct Lower {
    chart: Flowchart,
    d: Vec<Diagnostic>,
    index: HashMap<String, usize>,
    /// Per node: whether only a link or note named it, so the diagram picks its shape.
    implicit: Vec<bool>,
    containers: HashMap<String, usize>,
    stack: Vec<Open>,
    /// The element or container declared last, which `note left : text` attaches to.
    last: Option<String>,
    /// The actor shape `skinparam actorStyle` picks.
    actor: Shape,
    /// Whether stereotypes are drawn above the names.
    stereotypes: bool,
    /// The elements that `hide` and `remove` leave out (PCLS-10).
    elements: Elements,
    /// The container each node was created in.
    placed: HashMap<String, usize>,
    /// How many `{` deep the skipped text of a block past `MAX_DEPTH` is; 0 outside one.
    skip: usize,
    /// Whether the `MAX_DEPTH` error was reported.
    deep: bool,
}

pub(crate) fn lower(root: &SyntaxNode) -> (Flowchart, Vec<Diagnostic>) {
    let lines = lines::read(root);
    let use_cases = lines.iter().any(has_use_case);
    let mut l = Lower {
        chart: Flowchart::default(),
        d: Vec::new(),
        index: HashMap::new(),
        implicit: Vec::new(),
        containers: HashMap::new(),
        stack: Vec::new(),
        last: None,
        actor: Shape::Actor,
        stereotypes: (lines.iter().rev()).find_map(stereotypes_shown) != Some(false),
        elements: Elements::default(),
        placed: HashMap::new(),
        skip: 0,
        deep: false,
    };
    let mut cursor = Cursor::new(lines);
    while let Some(line) = cursor.next() {
        // A block past `MAX_DEPTH` is not read, through its matching `}`.
        if l.skip > 0 {
            l.skip = super::class::skipped_depth(l.skip, &line, &mut cursor);
            continue;
        }
        l.statement(&line, &mut cursor);
    }
    for open in std::mem::take(&mut l.stack) {
        l.error(open.range, "unclosed `{`: expected `}`");
    }
    // A name only links mention is an actor in a diagram with use cases, and an interface
    // otherwise, as PlantUML draws them (PDSC-5).
    let bare = if use_cases {
        Shape::Actor
    } else {
        Shape::Circle
    };
    // A name only links mention that a container later takes is the container, not a node.
    let implicit = std::mem::take(&mut l.implicit);
    let nodes = std::mem::take(&mut l.chart.nodes);
    // Its membership came before any entry for the container of the same id, so drop the
    // first one in the container it was made in.
    let mut drop: HashMap<usize, HashSet<String>> = HashMap::new();
    for (node, &implicit) in nodes.iter().zip(&implicit) {
        if implicit
            && l.containers.contains_key(&node.id)
            && let Some(&c) = l.placed.get(&node.id)
        {
            drop.entry(c).or_default().insert(node.id.clone());
        }
    }
    for (c, mut ids) in drop {
        l.chart.subgraphs[c].members.retain(|m| !ids.remove(m));
    }
    for (mut node, implicit) in nodes.into_iter().zip(implicit) {
        if implicit && l.containers.contains_key(&node.id) {
            continue;
        }
        if implicit {
            node.shape = bare;
        }
        if node.shape == Shape::Actor {
            node.shape = l.actor;
        }
        l.chart.nodes.push(node);
    }
    l.elements.apply(&mut l.chart, &mut l.d);
    (l.chart, l.d)
}

/// What `hide stereotype` or `show stereotype` says about all stereotypes, those before it too.
fn stereotypes_shown(line: &Line) -> Option<bool> {
    let what = lines::squeeze(line.after_word());
    match line.word().as_str() {
        w @ ("hide" | "show") if matches!(what.as_str(), "stereotype" | "stereotypes") => {
            Some(w == "show")
        }
        _ => None,
    }
}

/// Whether a line declares or links a use case.
fn has_use_case(line: &Line) -> bool {
    let t = line.text.as_str();
    let use_case = |s: &str| s.starts_with('(') && !s.starts_with("()");
    line.word() == "usecase"
        || use_case(t)
        || link::link(t).is_some_and(|l| use_case(l.from) || use_case(l.to))
}

impl Lower {
    fn error(&mut self, range: TextRange, message: impl Into<String>) {
        self.d.push(Diagnostic::new(range, message));
    }

    fn warn(&mut self, range: TextRange, message: impl Into<String>) {
        self.d.push(Diagnostic::warning(range, message));
    }

    /// The innermost open container.
    fn container(&self) -> Option<usize> {
        self.stack.iter().rev().find_map(|o| o.subgraph)
    }

    /// The node `id`, created in the current container if new.
    fn node(&mut self, id: &str, label: String, shape: Shape, range: TextRange) -> usize {
        if let Some(&i) = self.index.get(id) {
            self.chart.nodes[i].mentions.push(range);
            return i;
        }
        let i = self.chart.nodes.len();
        let mut node = Node::new(id, Label::plain(label), shape);
        node.mentions.push(range);
        self.chart.nodes.push(node);
        self.implicit.push(false);
        self.index.insert(id.to_owned(), i);
        if let Some(c) = self.container() {
            self.chart.subgraphs[c].members.push(id.to_owned());
            self.placed.insert(id.to_owned(), c);
        }
        i
    }

    /// The node or container that `raw`, an end of the link on `line`, names, creating a node for
    /// a new name.
    fn end(&mut self, raw: &str, line: &Line) -> Option<String> {
        let (.., rest) = element(raw)?;
        lines::leftover(line, rest, &mut self.d);
        self.named(raw, line.range_of(raw))
    }

    /// The node or container that a link end or note target names, creating a node for a new name.
    fn named(&mut self, raw: &str, range: TextRange) -> Option<String> {
        let (shape, id, label, _) = element(raw)?;
        if !self.index.contains_key(&id) && self.containers.contains_key(&id) {
            return Some(id);
        }
        let new = !self.index.contains_key(&id);
        let i = self.node(&id, label, shape.unwrap_or(Shape::Rect), range);
        if new {
            self.implicit[i] = shape.is_none();
        }
        Some(id)
    }

    fn statement(&mut self, line: &Line, cursor: &mut Cursor) {
        let t = line.text.as_str();
        let w = line.word();
        if t == "}" {
            if self.stack.pop().is_none() {
                self.error(line.range, "`}` without a `{` to close");
            }
            return;
        }
        if w == "skinparam" && self.skinparam(line) {
            return;
        }
        if stereotypes_shown(line).is_some() || self.elements.read(line, &mut self.d) {
            return;
        }
        match lines::common(line, cursor, &mut self.d) {
            Common::No => {}
            Common::Done => return,
            Common::Title(title) => {
                self.chart.title = Some(title);
                return;
            }
            Common::Direction(d) => {
                self.chart.direction = d;
                return;
            }
        }
        if w == "together" && t.ends_with('{') {
            return self.open(None, line.range);
        }
        if let Some((name, url)) = lines::url_of(t) {
            let id = lines::id_of(name);
            let (click, tooltip) = link::click(url, line.range_of(url), &mut self.d);
            if let Some(&i) = self.index.get(&id) {
                let node = &mut self.chart.nodes[i];
                node.mentions.push(line.range_of(name));
                (node.click, node.tooltip) = (click, tooltip);
            } else if let Some(&i) = self.containers.get(&id) {
                let container = &mut self.chart.subgraphs[i];
                (container.click, container.tooltip) = (click, tooltip);
            }
            return;
        }
        let link = link::link(t);
        // `Card --> X` links an element named like a keyword.
        let named_like_keyword = lines::first_end(t, link.as_ref());
        if w == "note" && !named_like_keyword {
            return self.note(line, cursor);
        }
        if let Some(&(kw, shape)) = ELEMENTS.iter().find(|(k, _)| *k == w)
            && !named_like_keyword
        {
            let rest = line.after_word();
            let rest = rest.strip_prefix('/').unwrap_or(rest);
            return self.declare(line, rest, kw, Some(shape), cursor);
        }
        if !named_like_keyword && lines::json_object(line, cursor, &mut self.d) {
            return;
        }
        if let Some(link) = link {
            return self.link(line, &link);
        }
        if t.starts_with([':', '(', '[']) {
            return self.declare(line, t, "", None, cursor);
        }
        self.error(line.range, lines::unread(&line.text, STATEMENT));
    }

    /// `skinparam actorStyle awesome` or `hollow`; `false` for the settings that are not drawn.
    fn skinparam(&mut self, line: &Line) -> bool {
        let s = lines::squeeze(line.after_word());
        self.actor = match s.as_str() {
            "actorstyle awesome" => Shape::AwesomeActor,
            "actorstyle hollow" => Shape::HollowActor,
            "actorstyle default" | "actorstyle stickman" => Shape::Actor,
            _ => return false,
        };
        true
    }

    /// Whether a block opened now is past `MAX_DEPTH`: then its text is skipped through its
    /// `}`, with the error once per diagram.
    fn too_deep(&mut self, range: TextRange) -> bool {
        if self.stack.len() < MAX_DEPTH {
            return false;
        }
        if !std::mem::replace(&mut self.deep, true) {
            self.error(range, crate::lines::too_deep("containers", MAX_DEPTH));
        }
        self.skip = 1;
        true
    }

    fn open(&mut self, subgraph: Option<usize>, range: TextRange) {
        if !self.too_deep(range) {
            self.stack.push(Open { subgraph, range });
        }
    }

    /// An element (PDSC-2, PDSC-3) or a container (PDSC-4): `kw` and its `shape`, or a short
    /// form with no keyword.
    fn declare(
        &mut self,
        line: &Line,
        rest: &str,
        kw: &str,
        shape: Option<Shape>,
        cursor: &mut Cursor,
    ) {
        // A quoted name may run over lines up to its closing `"`.
        let joined;
        // Joined lines omit indentation and may have normalized line endings.
        let mut offsets = Vec::new();
        let rest = if rest.matches('"').count() % 2 == 1 {
            let mut text = rest.to_owned();
            offsets.push((0, line.range_of(rest).start()));
            let mut closed = false;
            while let Some(next) = cursor.next() {
                text.push('\n');
                offsets.push((text.len(), next.range.start()));
                text.push_str(&next.text);
                if next.text.contains('"') {
                    closed = true;
                    break;
                }
            }
            if !closed {
                return self.error(line.range, "the quoted name has no closing `\"`");
            }
            joined = text;
            joined.as_str()
        } else {
            rest
        };
        let range_of = |part: &str| {
            if offsets.is_empty() {
                return line.range_of(part);
            }
            let Some(at) = lines::subslice_offset(rest, part) else {
                return line.range;
            };
            let source_offset = |at: usize| {
                let (from, source) = offsets[offsets.partition_point(|(from, _)| *from <= at) - 1];
                source + rowan::TextSize::new((at - from) as u32)
            };
            TextRange::new(source_offset(at), source_offset(at + part.len()))
        };
        // `archimate #Technology "Name"`: its color is before the name.
        let (spec, rest) = match rest.starts_with('#') && kw == "archimate" {
            true => inline::split(rest),
            false => ("", rest),
        };
        let color = inline::element(spec, range_of(spec), &mut self.d);
        let rest_is_quoted = rest.trim_start().starts_with('"');
        let Some((short, id, label, after)) = element(rest) else {
            // An unnamed container: `cloud {` or `node #color {`.
            let tail = rest.trim_start();
            if !kw.is_empty() && (tail.starts_with('{') || tail.starts_with('#')) {
                let decor = self.decor(line.range, tail, cursor, &range_of);
                if decor.open {
                    if self.too_deep(line.range) {
                        return;
                    }
                    let id = format!("__unnamed{}", self.chart.subgraphs.len());
                    let i = self.chart.subgraphs.len();
                    self.chart
                        .subgraphs
                        .push(Subgraph::new(&id, Label::plain(""), line.range));
                    if let Some(c) = self.container() {
                        self.chart.subgraphs[c].members.push(id.clone());
                    }
                    self.containers.insert(id.clone(), i);
                    self.last = Some(id);
                    let container = &mut self.chart.subgraphs[i];
                    container.styles.extend(decor.styles);
                    (container.click, container.tooltip) = (decor.click, decor.tooltip);
                    return self.open(Some(i), line.range);
                }
            }
            let what = if kw.is_empty() {
                STATEMENT.to_owned()
            } else {
                format!("expected a name after `{kw}`")
            };
            return self.error(line.range, what);
        };
        // `"Long name" <<s>> as N`: the alias may be after a stereotype.
        let (mut id, mut label, mut after) = (id, label, after);
        let mut early = None;
        if let Some((name, tail)) = after.strip_prefix("<<").and_then(|s| s.split_once(">>"))
            && let Some(written) = keyword(tail.trim_start(), "as")
            && let Some((alias, rest)) = alias(written)
        {
            early = Some(stereotype(name)).filter(|s| !s.is_empty());
            if written.starts_with('"') && !rest_is_quoted {
                label = lines::text(&alias);
            } else {
                id = alias;
            }
            after = rest;
        }
        let shape = shape.or(short).unwrap_or(Shape::Rect);
        let mut decor = self.decor(line.range, after, cursor, &range_of);
        decor.stereotypes.splice(0..0, early);
        decor.styles.splice(0..0, color);
        let mut title = decor.description.unwrap_or(label);
        if decor.open && self.too_deep(line.range) {
            return;
        }
        if !decor.stereotypes.is_empty() && self.stereotypes {
            let s: Vec<String> = decor.stereotypes.iter().map(|s| format!("«{s}»")).collect();
            title = format!("{}\n{title}", s.join(" "));
        }
        self.last = Some(id.clone());
        for tag in &decor.tags {
            self.elements.tag(&id, tag);
        }
        for s in &decor.stereotypes {
            self.elements.stereotype(&id, s);
        }
        if decor.open {
            let i = match self.containers.get(&id) {
                Some(&i) => i,
                None => {
                    // A link-only node of this id goes in `lower`.
                    let i = self.chart.subgraphs.len();
                    self.chart
                        .subgraphs
                        .push(Subgraph::new(&id, Label::plain(title), line.range));
                    if let Some(c) = self.container() {
                        self.chart.subgraphs[c].members.push(id.clone());
                    }
                    self.containers.insert(id, i);
                    i
                }
            };
            let container = &mut self.chart.subgraphs[i];
            container.styles.extend(decor.styles);
            if decor.click.is_some() {
                (container.click, container.tooltip) = (decor.click, decor.tooltip);
            }
            let id = &self.chart.subgraphs[i].id;
            super::skin::tag(&styled_as(kw, shape), id, true);
            for s in &decor.stereotypes {
                super::skin::stereotype(s, id, true);
            }
            return self.open(Some(i), line.range);
        }
        let i = self.node(&id, title.clone(), shape, line.range);
        super::skin::tag(&styled_as(kw, shape), &id, false);
        for s in &decor.stereotypes {
            super::skin::stereotype(s, &id, false);
        }
        let node = &mut self.chart.nodes[i];
        node.label = Label::plain(title);
        node.shape = shape;
        node.styles.extend(decor.styles);
        if decor.click.is_some() {
            (node.click, node.tooltip) = (decor.click, decor.tooltip);
        }
        self.implicit[i] = false;
    }

    /// The stereotypes, color, link, description, and `{` after an element's name.
    fn decor(
        &mut self,
        range: TextRange,
        mut rest: &str,
        cursor: &mut Cursor,
        range_of: &impl Fn(&str) -> TextRange,
    ) -> Decor {
        let mut decor = Decor::default();
        while !rest.is_empty() {
            if let Some(r) = rest.strip_prefix("<<") {
                let Some(end) = r.find(">>") else {
                    self.error(range_of(rest), lines::UNCLOSED_STEREOTYPE);
                    decor.open = rest.ends_with('{');
                    break;
                };
                let s = stereotype(&r[..end]);
                if !s.is_empty() {
                    decor.stereotypes.push(s);
                }
                rest = r[end + 2..].trim_start();
            } else if rest.starts_with("[[") {
                let (url, after) = link::leading_url(rest);
                (decor.click, decor.tooltip) = link::click(url, range_of(url), &mut self.d);
                rest = after;
            } else if let Some(r) = rest.strip_prefix('[') {
                // A description in place of the name: `[text]`, or lines up to `]`.
                match r.find(']') {
                    Some(end) => {
                        decor.description = Some(lines::text(r[..end].trim()));
                        rest = r[end + 1..].trim_start();
                    }
                    None => {
                        let (body, end) = cursor.until(&["]"]);
                        if end.is_none() {
                            self.error(range, "unclosed `[`: expected `]`");
                        }
                        let mut text: Vec<&str> = Vec::new();
                        if !r.trim().is_empty() {
                            text.push(r.trim());
                        }
                        text.extend(body.iter().map(|l| l.text.as_str()));
                        decor.description = Some(lines::text(&text.join("\n")));
                        rest = "";
                    }
                }
            } else if rest.starts_with('#') {
                let (spec, after) = inline::split(rest);
                decor
                    .styles
                    .extend(inline::element(spec, range_of(spec), &mut self.d));
                rest = after.trim_start();
            } else if rest == "{" {
                decor.open = true;
                break;
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let word = &rest[..end];
                rest = rest[end..].trim_start();
                if word.starts_with('$') {
                    decor.tags.push(word.to_owned());
                } else if rest.is_empty() && lines::is_arrow(word) {
                    self.error(range_of(word), format!("expected a name after `{word}`"));
                } else {
                    self.warn(
                        range_of(word),
                        format!("`{word}` is not drawn; ignoring it"),
                    );
                }
            }
        }
        decor
    }

    /// A link between elements (PDSC-5).
    fn link(&mut self, line: &Line, link: &Link) {
        link.report(line, &mut self.d);
        let ends = (self.end(link.from, line), self.end(link.to, line));
        let (Some(from), Some(to)) = ends else {
            return self.error(line.range, STATEMENT);
        };
        let mut edge = Edge::new(from, to, line.range);
        edge.start = link.start;
        edge.end = link.end;
        edge.stroke = link.stroke;
        edge.length = link.length;
        edge.constraint = link.constraint;
        edge.styles = link.styles.clone();
        // `<<extend>>` is drawn `«extend»`.
        edge.label = link
            .label
            .as_deref()
            .map(|l| Label::plain(l.replace("<<", "«").replace(">>", "»")));
        edge.start_label = link.from_label.as_deref().map(Label::plain);
        edge.end_label = link.to_label.as_deref().map(Label::plain);
        (edge.click, edge.tooltip) = link::click(link.url, line.range_of(link.url), &mut self.d);
        self.chart.edges.push(edge);
    }

    /// Notes (PDSC-6): on an element or container, of their own, and on links.
    fn note(&mut self, line: &Line, cursor: &mut Cursor) {
        let Some(stmt) = lines::note(line, cursor, &mut self.d) else {
            return;
        };
        let (side, target, text, styles, range) = match stmt {
            NoteStmt::Free {
                id,
                text,
                decor,
                range,
            } => {
                let id = id.unwrap_or_else(|| format!("note:{}", self.chart.nodes.len()));
                self.elements.note(&id, &decor);
                let i = self.node(&id, text.clone(), Shape::Note, range);
                self.chart.nodes[i].label = Label::plain(text);
                self.chart.nodes[i].shape = Shape::Note;
                self.chart.nodes[i].styles.extend(decor.styles);
                self.implicit[i] = false;
                return;
            }
            NoteStmt::OnLink { text } => {
                if !lines::link_note(&mut self.chart, text) {
                    self.warn(line.range, lines::LINK_NOTE);
                }
                return;
            }
            NoteStmt::Attached {
                side,
                target,
                text,
                styles,
                range,
            } => (side, target, text, styles, range),
        };
        let target = match target {
            Some(t) => self.named(&t, line.range),
            None => self.last.clone(),
        };
        let Some(target) = target else {
            return self.warn(
                line.range,
                "a note needs `of` an element, or an element before it; ignoring it",
            );
        };
        self.chart.notes.push(Note {
            bare: false,
            target,
            side,
            label: Label::plain(text),
            styles,
            range,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flowchart::{Arrow, Stroke};

    fn lower_src(body: &str) -> (Flowchart, Vec<String>) {
        let src = format!("@startuml\n{body}\n@enduml\n");
        let (diagram, d) = super::super::parse(&src).lower();
        (
            diagram.into_graph(),
            d.into_iter().map(|d| d.message).collect(),
        )
    }

    fn shape(g: &Flowchart, id: &str) -> Shape {
        g.node(id).unwrap_or_else(|| panic!("no node {id}")).shape
    }

    #[test]
    fn too_deep_container_is_skipped_to_its_closer() {
        let n = MAX_DEPTH + 3;
        let deep = crate::lines::too_deep("containers", MAX_DEPTH);
        for open in ["node n{} {", "cloud {", "together {"] {
            let mut body = String::from("component Top\n");
            for i in 0..n {
                body.push_str(&open.replace("{}", &i.to_string()));
                body.push('\n');
            }
            body.push_str("component Hidden\nrectangle R {\n}\nnote left of Hidden\n}\nend note\n");
            body.push_str(&"}\n".repeat(n));
            body.push_str("component After");
            let (g, d) = lower_src(&body);
            assert_eq!(d, std::slice::from_ref(&deep), "{open}");
            assert!(g.node("After").is_some(), "{open}");
            assert!(g.node("Hidden").is_none(), "{open}");
            if open != "together {" {
                assert_eq!(g.subgraphs.len(), MAX_DEPTH, "{open}");
            }
        }
    }

    #[test]
    fn names() {
        let e = |s| element(s).map(|(sh, id, label, rest)| (sh, id, label, rest.to_owned()));
        assert_eq!(
            e(":Main Admin: as Admin"),
            Some((
                Some(Shape::Actor),
                "Admin".into(),
                "Main Admin".into(),
                "".into()
            ))
        );
        assert_eq!(
            e("(Use the\\napp)/ as (UC)"),
            Some((
                Some(Shape::UseCase),
                "UC".into(),
                "Use the\napp".into(),
                "".into()
            ))
        );
        assert_eq!(
            e("[Web] #pink"),
            Some((
                Some(Shape::Rect),
                "Web".into(),
                "Web".into(),
                "#pink".into()
            ))
        );
        assert_eq!(
            e("() \"Data\" as D"),
            Some((Some(Shape::Circle), "D".into(), "Data".into(), "".into()))
        );
        assert_eq!(
            e("Bob <<Human>>"),
            Some((None, "Bob".into(), "Bob".into(), "<<Human>>".into()))
        );
        assert_eq!(e("()"), None);
        assert_eq!(e("[]"), None);
    }

    #[test]
    fn container_replaces_link_only_node() {
        let (g, d) = lower_src("[Api] --> N\nnode N {\n  [Db]\n}");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("N").is_none(), "loose node N");
        assert_eq!(g.subgraphs.len(), 1);
        assert_eq!(g.subgraphs[0].id, "N");
        assert_eq!(g.subgraphs[0].members, ["Db"]);
        assert_eq!(g.edges[0].to, "N");
        assert!(g.node("Api").is_some());
    }

    #[test]
    fn container_replaces_link_only_node_variants() {
        // Implicit member of an outer container that later becomes a nested container.
        let (g, d) = lower_src("node Outer {\n  [A] --> N\n  node N {\n    [Db]\n  }\n}");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("N").is_none());
        let outer = g.subgraphs.iter().find(|s| s.id == "Outer").unwrap();
        assert_eq!(outer.members, ["A", "N"]);
        let n = g.subgraphs.iter().find(|s| s.id == "N").unwrap();
        assert_eq!(n.members, ["Db"]);
        // Implicit in one container, the container declared at top level later.
        let (g, _) = lower_src("node Outer {\n  [A] --> N\n}\nnode N {\n  [Db]\n}");
        assert!(g.node("N").is_none());
        let outer = g.subgraphs.iter().find(|s| s.id == "Outer").unwrap();
        assert_eq!(outer.members, ["A"]);
        // A link to the container after it is declared adds no node.
        let (g, d) = lower_src("node N {\n  [Db]\n}\n[Api] --> N\nN --> [Api]");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("N").is_none());
        assert_eq!(g.edges.len(), 2);
        assert!(g.edges.iter().all(|e| e.from == "N" || e.to == "N"));
        // Reopening a container reuses it.
        let (g, _) = lower_src("node N {\n  [A]\n}\nnode N {\n  [B]\n}");
        assert_eq!(g.subgraphs.len(), 1);
        assert_eq!(g.subgraphs[0].members, ["A", "B"]);
        // An explicit element is not dropped by a same-id container later? It stays a node.
        let (g, _) = lower_src("[N]\n[A] --> N\nnode N {\n  [Db]\n}");
        assert!(g.node("N").is_some());
    }

    #[test]
    fn note_named_element_links() {
        let (g, d) = lower_src("[A]\nNote --> [A]\n[A] -up-> note");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.edges.len(), 2);
        assert!(g.notes.is_empty());
        let (g, d) = lower_src("[A]\nnote right of A : a -> b");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.edges.is_empty());
        assert_eq!(g.notes.len(), 1);
    }

    #[test]
    fn quoted_names_over_lines() {
        let (g, d) = lower_src("usecase U as \"one\ntwo\"\nactor A\nA --> U");
        assert!(d.is_empty(), "{d:?}");
        let u = g.nodes.iter().find(|n| n.id == "U").unwrap();
        assert_eq!(u.label.text, "one\ntwo");
        assert_eq!(g.edges.len(), 1);
        let (_, d) = lower_src("usecase U as \"one\ntwo");
        assert_eq!(d, ["the quoted name has no closing `\"`"]);
    }

    #[test]
    fn socket_links_warn() {
        let (g, d) = lower_src("[A] -( [B]\nI )- [A]");
        assert_eq!(g.edges.len(), 2);
        assert_eq!(d.len(), 2, "{d:?}");
        assert!(d[0].contains("head `(` is not drawn"), "{d:?}");
    }

    #[test]
    fn alias_forms() {
        let e = |s| element(s).map(|(sh, id, label, rest)| (sh, id, label, rest.to_owned()));
        assert_eq!(
            e("(a) as (b)"),
            Some((Some(Shape::UseCase), "b".into(), "a".into(), "".into()))
        );
        assert_eq!(
            e("() a as b"),
            Some((Some(Shape::Circle), "b".into(), "a".into(), "".into()))
        );
        assert_eq!(
            e("[a] as () b"),
            Some((Some(Shape::Rect), "b".into(), "a".into(), "".into()))
        );
        assert_eq!(e("[a] as"), None);
        assert_eq!(e("[a] as []"), None);
        assert_eq!(e("[a] as [b"), None);
        // `as` with no space is not an alias.
        let (_, id, _, rest) = e("[a] ask").unwrap();
        assert_eq!((id.as_str(), rest.as_str()), ("a", "ask"));
        let (g, d) = lower_src("actor A as \"B\"\n(Use)");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.node("A").unwrap().label.text, "B");
        assert_eq!(shape(&g, "A"), Shape::Actor);
        let (g, d) = lower_src("(a) as (b)\n() c as d\n[x] as y\nb --> d");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.node("b").unwrap().label.text, "a");
        assert_eq!(shape(&g, "d"), Shape::Circle);
        assert_eq!(g.node("y").unwrap().label.text, "x");
        // A chained alias leaves the rest to the decor path as a warning.
        let (_, d) = lower_src("[a] as [b] as [c]");
        assert_eq!(d, ["cannot read `as [c]`"]);
        // `[a] as` alone is a statement error, not a panic.
        let (_, d) = lower_src("[a] as");
        assert_eq!(d, [STATEMENT]);
    }

    /// ArchiMate elements have their color before the name, and layer names as colors.
    #[test]
    fn archimate_elements() {
        let (g, d) = lower_src(
            "archimate #Technology \"VPN Server\" as V <<technology-device>>\n\
             archimate \"Plain\"\narchimate #pink P\nV --> P",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.nodes.len(), 3);
        let v = g.node("V").unwrap();
        assert_eq!(v.shape, Shape::Rect);
        assert!(v.label.text.ends_with("VPN Server"), "{}", v.label.text);
        assert_eq!(v.styles[0].value, "#c9ffc9");
        assert_eq!(g.node("P").unwrap().styles[0].value, "#ffc0cb");
        assert_eq!(g.edges.len(), 1);
    }

    #[test]
    fn alias_after_a_stereotype() {
        let (g, d) = lower_src(
            "component \"Long name\" <<s>> as N #pink\nrectangle M <<t>> as \"Other\"\nN --> M",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.nodes.len(), 2);
        assert_eq!(g.node("N").unwrap().label.text, "«s»\nLong name");
        assert_eq!(g.node("N").unwrap().styles[0].value, "#ffc0cb");
        assert_eq!(g.node("M").unwrap().label.text, "«t»\nOther");
        let (g, d) = lower_src("node A <<x\nnode B <<y {\n  [C]\n}");
        assert_eq!(d, [lines::UNCLOSED_STEREOTYPE; 2]);
        assert_eq!(g.subgraphs[0].members, ["C"]);
    }

    #[test]
    fn dotted_name_after_keyword_is_a_declaration() {
        // `x.` reads as an arrow head, but `component x.y.Z` declares an element.
        let (g, d) = lower_src("component x.y.Z\nnode x.n {\n  [Db]\n}\n[Api] --> x.y.Z");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("x.y.Z").is_some() && g.node("component").is_none());
        assert_eq!(g.edges.len(), 1);
    }

    #[test]
    fn alias_on_link_end() {
        let (g, d) = lower_src("component Z\n[a] as [b] --> [c] as [d]\nb --> d");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("b").is_some() && g.node("d").is_some());
        assert!(g.node("a").is_none() && g.node("c").is_none());
        assert_eq!(g.node("b").unwrap().label.text, "a");
        assert_eq!(g.edges.len(), 2);
    }

    #[test]
    fn actor_style_skinparam() {
        for (style, expect) in [
            ("awesome", Shape::AwesomeActor),
            ("hollow", Shape::HollowActor),
            ("default", Shape::Actor),
            ("stickman", Shape::Actor),
        ] {
            let (g, d) = lower_src(&format!("skinparam actorStyle {style}\nactor A\n:B:"));
            assert!(d.is_empty(), "{d:?}");
            assert_eq!(shape(&g, "A"), expect);
            assert_eq!(shape(&g, "B"), expect);
        }
    }

    #[test]
    fn alias_chain_does_not_recurse() {
        let e = |s| element(s).map(|(_, id, label, rest)| (id, label, rest.to_owned()));
        assert_eq!(e("[a] as [b]"), Some(("b".into(), "a".into(), "".into())));
        let chain = format!("[a]{}", " as [a]".repeat(10_000));
        let (id, _, rest) = e(&chain).unwrap();
        assert_eq!(id, "a");
        assert!(rest.starts_with("as"));
        // Through a link end and a declaration.
        let (_, _) = lower_src(&format!("{chain} --> X"));
        let (_, _) = lower_src(&chain);
    }

    #[test]
    fn use_cases() {
        let (g, d) = lower_src(
            "skinparam actorStyle awesome\nleft to right direction\nactor Guest as G\n\
             :Admin: <<Human>>\nusecase (Check out) as CO\n(Browse)\nG --> (Browse)\n\
             G -> CO : pays\nAdmin ..> (Browse) : <<extend>>\nUser --> (Browse)\n\
             rectangle Shop #lightblue {\n  (Pay)\n}\nCO .> (Pay)",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(shape(&g, "G"), Shape::AwesomeActor);
        assert_eq!(g.node("G").unwrap().label.text, "Guest");
        assert_eq!(g.node("Admin").unwrap().label.text, "«Human»\nAdmin");
        assert_eq!(shape(&g, "CO"), Shape::UseCase);
        assert_eq!(g.node("CO").unwrap().label.text, "Check out");
        // A bare name in a diagram with use cases is an actor.
        assert_eq!(shape(&g, "User"), Shape::AwesomeActor);
        assert_eq!(g.subgraphs[0].members, ["Pay"]);
        assert_eq!(g.subgraphs[0].styles[0].value, "#add8e6");
        let e = &g.edges[1];
        assert_eq!((e.from.as_str(), e.to.as_str(), e.length), ("G", "CO", 0));
        assert_eq!(e.label.as_ref().unwrap().text, "pays");
        assert_eq!(g.edges[2].stroke, Stroke::Dotted);
        assert_eq!(g.edges.len(), 5);
    }

    #[test]
    fn components_and_deployments() {
        let (g, d) = lower_src(
            "package \"Front end\" as FE {\n  [Web] as W\n  node Server {\n    [Api]\n  }\n}\n\
             database Db\ncloud Net\ninterface HTTP\nDataAccess - [Api]\nW --> HTTP\n\
             HTTP - [Api]\n[Api] ..> Db : reads\ncomponent C [\n  first\n  second\n]\n\
             artifact A <<jar>>\nqueue Q\nFE --> Net",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.subgraphs[0].title.text, "Front end");
        assert_eq!(g.subgraphs[0].members, ["W", "Server"]);
        assert_eq!(g.subgraphs[1].members, ["Api"]);
        assert_eq!(shape(&g, "Db"), Shape::Cylinder);
        assert_eq!(shape(&g, "Net"), Shape::Cloud);
        assert_eq!(shape(&g, "HTTP"), Shape::Circle);
        // A bare name in a diagram with no use cases is an interface.
        assert_eq!(shape(&g, "DataAccess"), Shape::Circle);
        assert_eq!(shape(&g, "Api"), Shape::Rect);
        assert_eq!(g.node("C").unwrap().label.text, "first\nsecond");
        assert_eq!(g.node("A").unwrap().label.text, "«jar»\nA");
        assert_eq!(shape(&g, "Q"), Shape::HorizontalCylinder);
        let last = g.edges.last().unwrap();
        assert_eq!((last.from.as_str(), last.to.as_str()), ("FE", "Net"));
        assert_eq!(last.end, Some(Arrow::Point));
    }

    #[test]
    fn notes_attach_to_unnamed_containers() {
        let (g, d) =
            lower_src("cloud {\n  note left : inside\n}\n[A]\nnode #pink {\n}\nnote right : after");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.subgraphs.len(), 2);
        assert_eq!(g.notes.len(), 2);
        for (note, container) in g.notes.iter().zip(&g.subgraphs) {
            assert_eq!(note.target, container.id);
        }
    }

    #[test]
    fn notes_and_errors() {
        let (g, d) = lower_src(
            "actor A\nnote right of A : hi\n(Use)\nnote left of (Use)\n  two\n  lines\nend note\n\
             package P {\n}\nnote bottom of P : pkg\nnote \"free\" as N\nN .. A\nnote on link : x\n\
             A --> (Use)\nnote left : last",
        );
        assert!(d.is_empty(), "{d:?}");
        let notes: Vec<_> = g
            .notes
            .iter()
            .map(|n| (n.target.as_str(), n.label.text.as_str()))
            .collect();
        assert_eq!(
            notes,
            [
                ("A", "hi"),
                ("Use", "two\nlines"),
                ("P", "pkg"),
                ("P", "last")
            ]
        );
        assert_eq!(shape(&g, "N"), Shape::Note);
        assert_eq!(g.edges[0].label.as_ref().unwrap().text, "x");
        let (_, d) = lower_src(
            "actor\n}\nwhat is this\nactor A ?\n[A] -->\nA -[wavy]-> B\ncomponent C [\n  open\n",
        );
        assert_eq!(
            d,
            [
                "expected a name after `actor`",
                "`}` without a `{` to close",
                STATEMENT,
                "`?` is not drawn; ignoring it",
                "expected a name after `-->`",
                "`-[wavy]->`: style `wavy` is not drawn; ignoring it",
                "unclosed `[`: expected `]`",
            ]
        );
    }
}
