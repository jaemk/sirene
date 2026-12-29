//! PlantUML class and object diagrams (PCLS-*), lowered to the graph model: each class is a
//! node with its members in compartments, and each link an edge.

use std::collections::{HashMap, HashSet};

use rowan::TextRange;

use super::hide::{Elements, Part, Parts};
use super::inline;
use super::lines::{
    self, Common, Cursor, Line, NoteBody, NoteStmt, id_of, keyword, name, stereotype,
};
use super::link::{self, Link};
use crate::diagnostic::Diagnostic;
use crate::flowchart::{Arrow, Edge, Flowchart, Label, Node, Note, Row, Shape, Stroke, Subgraph};
use crate::lines::MAX_DEPTH;
use crate::syntax::SyntaxNode;

pub(crate) const STATEMENT: &str =
    "expected a class diagram statement such as `class A`, `A <|-- B`, or `A : member`";

/// Declaration keywords and the stereotype each shows above the name (PCLS-2).
pub(crate) const KINDS: &[(&str, Option<&str>)] = &[
    ("class", None),
    ("interface", Some("interface")),
    ("enum", Some("enumeration")),
    ("annotation", Some("annotation")),
    ("entity", Some("entity")),
    ("exception", Some("exception")),
    ("metaclass", Some("metaclass")),
    ("protocol", Some("protocol")),
    ("struct", Some("struct")),
    ("stereotype", Some("stereotype")),
    ("dataclass", Some("dataclass")),
    ("record", Some("record")),
    ("object", None),
    ("map", None),
    ("json", None),
    ("circle", None),
    ("diamond", None),
];

/// Grouping keywords that take a `{` block of classes (PCLS-6).
const PACKAGES: &[&str] = &[
    "package",
    "namespace",
    "rectangle",
    "folder",
    "frame",
    "cloud",
    "node",
    "database",
    "card",
];

#[derive(Default)]
struct Class {
    /// The keyword it is declared with, or empty when only a link names it.
    keyword: String,
    stereotypes: Vec<String>,
    fields: Vec<Row>,
    methods: Vec<Row>,
    /// The compartments as written, when the body has separators (`--`, `..`, `==`, `__`).
    sections: Option<Vec<Vec<Row>>>,
    /// A circle, diamond, or note: drawn without compartments.
    plain: bool,
    /// An object or map: one compartment of fields.
    fields_only: bool,
}

/// An open `{` block: a package, or `together` (no subgraph).
struct Open {
    subgraph: Option<usize>,
    range: TextRange,
}

struct Lower {
    chart: Flowchart,
    d: Vec<Diagnostic>,
    index: HashMap<String, usize>,
    classes: Vec<Class>,
    packages: HashMap<String, usize>,
    stack: Vec<Open>,
    /// The last class declared, which `note left: text` attaches to.
    last: Option<String>,
    /// The parts of classes that `hide` turned off (PCLS-7).
    parts: Parts,
    /// The elements that `hide` and `remove` leave out (PCLS-10).
    elements: Elements,
    /// Nodes created only by a link end, so a later package of that name can replace them.
    implicit: HashSet<String>,
    /// The package each node was created in.
    placed: HashMap<String, usize>,
    /// The edges that start at a map's row, with the row's key.
    row_links: Vec<(usize, String)>,
    /// The last edge between two nodes, for the edges before `paired`.
    pairs: HashMap<[String; 2], usize>,
    paired: usize,
    /// How many `{` deep the skipped text of a block past `MAX_DEPTH` is; 0 outside one.
    skip: usize,
    /// Whether the `MAX_DEPTH` error was reported.
    deep: bool,
}

/// The depth of a skipped `{` block after one more of its lines: one more for a line whose last
/// brace is an unclosed `{`, one less for `}`. A note block is read through its closer.
pub(super) fn skipped_depth(depth: usize, line: &Line, cursor: &mut Cursor) -> usize {
    let t = line.text.as_str();
    if line.word() == "note" {
        NoteBody::of(line.after_word()).skip(cursor);
        return depth;
    }
    if t == "}" {
        return depth.saturating_sub(1);
    }
    match (t.rfind('{'), t.rfind('}')) {
        (Some(open), close) if close.is_none_or(|c| c < open) => depth.saturating_add(1),
        _ => depth,
    }
}

pub(crate) fn lower(root: &SyntaxNode) -> (Flowchart, Vec<Diagnostic>) {
    let mut l = Lower {
        chart: Flowchart::default(),
        d: Vec::new(),
        index: HashMap::new(),
        classes: Vec::new(),
        packages: HashMap::new(),
        stack: Vec::new(),
        last: None,
        parts: Parts::default(),
        elements: Elements::default(),
        implicit: HashSet::new(),
        placed: HashMap::new(),
        row_links: Vec::new(),
        pairs: HashMap::new(),
        paired: 0,
        skip: 0,
        deep: false,
    };
    let mut cursor = Cursor::new(lines::read(root));
    while let Some(line) = cursor.next() {
        // A block past `MAX_DEPTH` is not read, through its matching `}`.
        if l.skip > 0 {
            l.skip = skipped_depth(l.skip, &line, &mut cursor);
            continue;
        }
        l.statement(&line, &mut cursor);
    }
    for open in std::mem::take(&mut l.stack) {
        l.error(open.range, "unclosed `{`: expected `}`");
    }
    l.finish()
}

/// A member line: whether it is a method, and its row (PCLS-3).
fn member(raw: &str) -> (bool, Row) {
    let mut t = raw.trim().to_owned();
    let (mut underline, mut italic, mut kind) = (false, false, None);
    for (m, f) in [
        ("{static}", 0),
        ("{classifier}", 0),
        ("{abstract}", 1),
        ("{field}", 2),
        ("{method}", 3),
    ] {
        let lower = t.to_ascii_lowercase();
        if let Some(at) = lower.find(m) {
            t.replace_range(at..at + m.len(), "");
            match f {
                0 => underline = true,
                1 => italic = true,
                2 => kind = Some(false),
                _ => kind = Some(true),
            }
        }
    }
    let mut t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    // The `[[[url]]]` of a member, which is not drawn.
    if let Some(at) = (t.strip_suffix("]]]").and_then(|b| b.rfind("[[[")))
        && !t[at..t.len() - 3].contains(']')
    {
        t.truncate(at);
        t.truncate(t.trim_end().len());
    }
    // `+ make()` after a removed modifier is `+make()`.
    if t.starts_with(['+', '-', '#', '~']) && t[1..].starts_with(' ') {
        t.remove(1);
    }
    let method = kind.unwrap_or_else(|| t.contains('('));
    (
        method,
        Row {
            cells: vec![t],
            italic,
            underline,
            ..Row::default()
        },
    )
}

/// `row` as the rows of its lines, which `\n` breaks outside a formula: a cell of fewer lines
/// than another is empty on the last ones.
fn row_lines(row: &Row) -> Vec<Row> {
    let cells: Vec<Vec<String>> = (row.cells.iter())
        .map(|c| {
            lines::text(c)
                .split('\n')
                .map(|l| l.trim().to_owned())
                .collect()
        })
        .collect();
    let count = cells.iter().map(Vec::len).max().unwrap_or(1);
    let line = |i: usize| Row {
        cells: (cells.iter())
            .map(|c| c.get(i).cloned().unwrap_or_default())
            .collect(),
        ..row.clone()
    };
    (0..count).map(line).collect()
}

/// The names of an `extends` or `implements` list: split on the commas outside `<...>`.
fn parents(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    for (i, c) in s.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// The row of `node` that shows the member `name`: the row a link end or note names after `::`,
/// numbered as [`Edge::rows`].
fn member_row(node: &Node, name: &str) -> Option<usize> {
    let name = name.trim().trim_end_matches("()");
    // The name of a member is before its `(`, `:`, or `=`, and after its type.
    let named = |row: &Row| {
        let cell = row.cells.first().map_or("", String::as_str);
        let front = cell.split(['(', ':', '=']).next().unwrap_or(cell).trim();
        let other = |c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$'));
        front == name || front.rsplit(other).next() == Some(name)
    };
    let title = if node.untitled() {
        0
    } else {
        node.label.spans().len()
    };
    let at = node.sections.iter().flatten().position(named)?;
    Some(title + at)
}

/// A compartment separator (`--`, `..`, `==`, `__`), with its title if it has one.
fn separator(t: &str) -> Option<Option<String>> {
    let c = t.chars().next()?;
    if !matches!(c, '-' | '.' | '=' | '_')
        || !t.starts_with([c, c].iter().collect::<String>().as_str())
    {
        return None;
    }
    let inner = t.trim_matches(c).trim();
    if inner.is_empty() {
        return Some(None);
    }
    t.ends_with([c, c].iter().collect::<String>().as_str())
        .then(|| Some(inner.to_owned()))
}

impl Lower {
    fn error(&mut self, range: TextRange, message: impl Into<String>) {
        self.d.push(Diagnostic::new(range, message));
    }

    fn warn(&mut self, range: TextRange, message: impl Into<String>) {
        self.d.push(Diagnostic::warning(range, message));
    }

    /// The innermost open package.
    fn package(&self) -> Option<usize> {
        self.stack.iter().rev().find_map(|o| o.subgraph)
    }

    /// The node for class `id`, created in the current package if new.
    fn class(&mut self, id: &str, range: TextRange) -> usize {
        if let Some(&i) = self.index.get(id) {
            self.chart.nodes[i].mentions.push(range);
            return i;
        }
        let i = self.chart.nodes.len();
        let mut node = Node::new(id, Label::plain(id), Shape::Rect);
        node.mentions.push(range);
        self.chart.nodes.push(node);
        self.classes.push(Class::default());
        self.index.insert(id.to_owned(), i);
        if let Some(p) = self.package() {
            self.chart.subgraphs[p].members.push(id.to_owned());
            self.placed.insert(id.to_owned(), p);
        }
        i
    }

    /// The node or package a link end names, creating a class for a new name.
    fn end(&mut self, raw: &str, range: TextRange) -> String {
        let id = id_of(raw);
        if !self.index.contains_key(&id) && self.packages.contains_key(&id) {
            return id;
        }
        if !self.index.contains_key(&id) {
            self.implicit.insert(id.clone());
        }
        self.class(&id, range);
        id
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
        if self.parts.read(line) || self.elements.read(line, &mut self.d) {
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
        if let Some((name, url)) = lines::url_of(t) {
            let id = id_of(name);
            let (click, tooltip) = link::click(url, line.range_of(url), &mut self.d);
            if let Some(&i) = self.index.get(&id) {
                let node = &mut self.chart.nodes[i];
                node.mentions.push(line.range_of(name));
                (node.click, node.tooltip) = (click, tooltip);
            } else if let Some(&i) = self.packages.get(&id) {
                let package = &mut self.chart.subgraphs[i];
                (package.click, package.tooltip) = (click, tooltip);
            }
            return;
        }
        let link = link::link(t);
        // `Entity --> X` and `Entity : id` are about a class named like a keyword.
        let named_like_keyword = lines::named_like_keyword(t, link.as_ref());
        if w == "note" && !named_like_keyword {
            return self.note(line, cursor);
        }
        if w == "together" && t.ends_with('{') {
            return self.open(None, line.range);
        }
        if !named_like_keyword
            && PACKAGES.contains(&w.as_str())
            && (t.ends_with('{') || w == "package" || w == "namespace")
        {
            return self.package_decl(line);
        }
        if !named_like_keyword && let Some(rest) = keyword(t, "abstract") {
            let rest = keyword(rest, "class").unwrap_or(rest);
            return self.declare(line, rest, "class", Some("abstract"), cursor);
        }
        if !named_like_keyword && lines::json_object(line, cursor, &mut self.d) {
            return;
        }
        if !named_like_keyword && let Some(&(kw, stereo)) = KINDS.iter().find(|(k, _)| *k == w) {
            return self.declare(line, line.after_word(), kw, stereo, cursor);
        }
        if let Some(link) = link {
            return self.link(line, &link);
        }
        // `() name` and `<> name` are short for `circle` and `diamond`.
        for (short, kw) in [("()", "circle"), ("<>", "diamond")] {
            if let Some(rest) = t.strip_prefix(short) {
                return self.declare(line, rest, kw, None, cursor);
            }
        }
        // The member colon is the first `:` that is not half of a `::` pair.
        let colon = {
            let b = t.as_bytes();
            let mut i = 0;
            let mut found = None;
            while i < b.len() {
                if b[i] == b':' {
                    if b.get(i + 1) == Some(&b':') {
                        i += 2;
                        continue;
                    }
                    found = Some(i);
                    break;
                }
                i += 1;
            }
            found
        };
        if let Some(c) = colon
            && let (target, member) = (&t[..c], &t[c + 1..])
            && !target.trim().is_empty()
        {
            let i = self.class(&id_of(target), line.range_of(target.trim()));
            return self.add_member(i, member);
        }
        self.error(line.range, lines::unread(&line.text, STATEMENT));
    }

    /// Whether a block opened now is past `MAX_DEPTH`: then its text is skipped through its
    /// `}`, with the error once per diagram.
    fn too_deep(&mut self, range: TextRange) -> bool {
        if self.stack.len() < MAX_DEPTH {
            return false;
        }
        if !std::mem::replace(&mut self.deep, true) {
            self.error(range, crate::lines::too_deep("packages", MAX_DEPTH));
        }
        self.skip = 1;
        true
    }

    fn open(&mut self, subgraph: Option<usize>, range: TextRange) {
        if !self.too_deep(range) {
            self.stack.push(Open { subgraph, range });
        }
    }

    /// `package name [<<style>>] [[[url]]] [#color] {` (PCLS-6).
    fn package_decl(&mut self, line: &Line) {
        if line.text.ends_with('{') && self.too_deep(line.range) {
            return;
        }
        let body = line.after_word().trim_end_matches('{').trim_end();
        let Some((id, label, mut rest)) = name(body) else {
            return self.error(line.range, "expected a package name");
        };
        let i = match self.packages.get(&id) {
            Some(&i) => i,
            None => {
                // A node of this id made only by a link end goes in `finish`.
                let i = self.chart.subgraphs.len();
                self.chart
                    .subgraphs
                    .push(Subgraph::new(&id, Label::plain(label), line.range));
                if let Some(p) = self.package() {
                    self.chart.subgraphs[p].members.push(id.clone());
                }
                self.packages.insert(id, i);
                i
            }
        };
        while !rest.is_empty() {
            let package = &mut self.chart.subgraphs[i];
            if let Some(r) = rest.strip_prefix("<<") {
                let Some(end) = r.find(">>") else {
                    self.error(line.range_of(rest), lines::UNCLOSED_STEREOTYPE);
                    break;
                };
                let s = stereotype(&r[..end]);
                super::skin::stereotype(&s, &package.id, true);
                self.elements.stereotype(&package.id, &s);
                rest = r[end + 2..].trim_start();
            } else if rest.starts_with("[[") {
                let (url, after) = link::leading_url(rest);
                (package.click, package.tooltip) =
                    link::click(url, line.range_of(url), &mut self.d);
                rest = after;
            } else if rest.starts_with('#') {
                let styles;
                (styles, rest) = lines::leading_color(line, rest, &mut self.d);
                package.styles.extend(styles);
            } else if rest.starts_with('$') {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                self.elements.tag(&package.id, &rest[..end]);
                rest = rest[end..].trim_start();
            } else {
                rest = lines::unknown_word(line, rest, &mut self.d);
            }
        }
        if line.text.ends_with('{') {
            self.open(Some(i), line.range);
        }
    }

    /// A class declaration (PCLS-2): its name, stereotypes, color, `extends` and `implements`
    /// links, and a `{` body of members.
    fn declare(
        &mut self,
        line: &Line,
        rest: &str,
        kw: &str,
        stereo: Option<&str>,
        cursor: &mut Cursor,
    ) {
        let Some((id, label, mut rest)) = name(rest) else {
            return self.error(line.range, format!("expected a name after `{kw}`"));
        };
        let i = self.class(&id, line.range);
        self.implicit.remove(&id);
        self.chart.nodes[i].label = Label::plain(label);
        self.last = Some(id.clone());
        super::skin::tag(kw, &id, false);
        kw.clone_into(&mut self.classes[i].keyword);
        if let Some(s) = stereo
            && !self.classes[i].stereotypes.iter().any(|x| x == s)
        {
            self.classes[i].stereotypes.insert(0, s.to_owned());
        }
        match kw {
            "object" | "map" => self.classes[i].fields_only = true,
            "circle" => {
                self.chart.nodes[i].shape = Shape::Circle;
                self.classes[i].plain = true;
            }
            "diamond" => {
                self.chart.nodes[i].shape = Shape::Diamond;
                self.chart.nodes[i].label = Label::default();
                self.classes[i].plain = true;
            }
            _ => {}
        }
        let mut body = false;
        while !rest.is_empty() {
            if let Some(r) = rest.strip_prefix("<<") {
                let Some(end) = r.find(">>") else {
                    self.error(line.range_of(rest), lines::UNCLOSED_STEREOTYPE);
                    body = rest.ends_with('{');
                    break;
                };
                let s = stereotype(&r[..end]);
                if !s.is_empty() {
                    super::skin::stereotype(&s, &id, false);
                    self.elements.stereotype(&id, &s);
                    self.classes[i].stereotypes.push(s);
                }
                rest = r[end + 2..].trim_start();
            } else if rest.starts_with("[[") {
                let (url, after) = link::leading_url(rest);
                let node = &mut self.chart.nodes[i];
                (node.click, node.tooltip) = link::click(url, line.range_of(url), &mut self.d);
                rest = after;
            } else if rest.starts_with('#') {
                let (spec, after) = inline::split(rest);
                let styles = inline::element(spec, line.range_of(spec), &mut self.d);
                self.chart.nodes[i].styles.extend(styles);
                rest = after.trim_start();
            } else if let Some(r) = keyword(rest, "extends").or_else(|| keyword(rest, "implements"))
            {
                let dotted = keyword(rest, "implements").is_some();
                let end = r.find('{').unwrap_or(r.len());
                let end = r[..end].find(" implements").unwrap_or(end);
                for parent in parents(&r[..end]) {
                    let parent = parent.trim();
                    if parent.is_empty() {
                        continue;
                    }
                    let range = line.range_of(parent);
                    let to = self.end(parent, range);
                    let mut edge = Edge::new(to, &id, line.range);
                    edge.start = Some(Arrow::Triangle);
                    edge.end = None;
                    if dotted {
                        edge.stroke = Stroke::Dotted;
                    }
                    self.chart.edges.push(edge);
                }
                rest = r[end..].trim_start();
            } else if let Some(r) = rest.strip_prefix('{') {
                match r.trim_end().strip_suffix('}') {
                    // `class A { }` or `class A { x }` on one line.
                    Some(inner) => {
                        for m in inner.split(';') {
                            self.add_member(i, m);
                        }
                    }
                    None => {
                        let first = r.trim();
                        if !first.is_empty() {
                            self.warn(
                                line.range_of(first),
                                format!(
                                    "members start on the line after `{{`; reading `{first}` as one"
                                ),
                            );
                            self.add_member(i, first);
                        }
                        body = true;
                    }
                }
                break;
            } else if rest.starts_with('$') {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                self.elements.tag(&id, &rest[..end]);
                rest = rest[end..].trim_start();
            } else {
                rest = lines::unknown_word(line, rest, &mut self.d);
            }
        }
        if body {
            self.body(i, kw, line, cursor);
        }
    }

    /// The members of a `{` ... `}` body (PCLS-3), or a map's `key => value` rows (PCLS-5).
    fn body(&mut self, i: usize, kw: &str, line: &Line, cursor: &mut Cursor) {
        let (rows, end) = cursor.until(&["}"]);
        if end.is_none() {
            self.error(line.range, format!("unclosed `{kw}` body: expected `}}`"));
        }
        for row in rows {
            let t = row.text.as_str();
            if kw == "map" {
                if let Some((key, target)) = t.split_once("*->") {
                    let rows = row_lines(&Row {
                        cells: vec![key.to_owned()],
                        ..Row::default()
                    });
                    let target = self.end(target.trim(), row.range);
                    let from = self.chart.nodes[i].id.clone();
                    let mut edge = Edge::new(from, target, row.range);
                    edge.start = Some(Arrow::Circle);
                    // The link starts at the key's first line.
                    let key = rows[0].cells[0].clone();
                    self.row_links.push((self.chart.edges.len(), key));
                    self.chart.edges.push(edge);
                    self.classes[i].fields.extend(rows);
                } else {
                    let (k, v) = t.split_once("=>").unwrap_or((t, ""));
                    self.classes[i].fields.extend(row_lines(&Row {
                        cells: vec![k.to_owned(), v.to_owned()],
                        ..Row::default()
                    }));
                }
                continue;
            }
            if let Some(title) = separator(t) {
                let class = &mut self.classes[i];
                let sections = class.sections.get_or_insert_with(|| {
                    let mut first = std::mem::take(&mut class.fields);
                    first.append(&mut class.methods);
                    // A body that opens with a separator has no first compartment.
                    if first.is_empty() {
                        vec![]
                    } else {
                        vec![first]
                    }
                });
                let title = title.map(|title| {
                    row_lines(&Row {
                        cells: vec![title],
                        italic: true,
                        underline: false,
                        ..Row::default()
                    })
                });
                sections.push(title.unwrap_or_default());
                continue;
            }
            self.add_member(i, t);
        }
    }

    fn add_member(&mut self, i: usize, raw: &str) {
        let raw = raw.trim();
        if raw.is_empty() {
            return;
        }
        let (method, row) = member(raw);
        let rows = row_lines(&row);
        let class = &mut self.classes[i];
        if let Some(sections) = &mut class.sections {
            if let Some(last) = sections.last_mut() {
                last.extend(rows);
            }
        } else if method && !class.fields_only {
            class.methods.extend(rows);
        } else {
            class.fields.extend(rows);
        }
    }

    /// The node, package, or association (`(A, B)`) a link end names.
    fn link_end(&mut self, line: &Line, raw: &str) -> String {
        let pair = (raw.strip_prefix('(').and_then(|r| r.strip_suffix(')')))
            .and_then(|r| r.split_once(','))
            .map(|(a, b)| (a.trim(), b.trim()))
            .filter(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains(','));
        match pair {
            Some((a, b)) => self.association(line, a, b),
            None => self.end(raw, line.range_of(raw)),
        }
    }

    /// The point on the last link between `a` and `b` that an association class joins, which
    /// splits the link in two (PCLS-4). Without a link the two are joined by a line.
    fn association(&mut self, line: &Line, a: &str, b: &str) -> String {
        let a = self.end(a, line.range_of(a));
        let b = self.end(b, line.range_of(b));
        let (id, turned) = (format!("({a}, {b})"), format!("({b}, {a})"));
        if let Some(known) = [&id, &turned]
            .into_iter()
            .find(|i| self.index.contains_key(*i))
        {
            return known.clone();
        }
        let pair = |a: &str, b: &str| [a.min(b).to_owned(), a.max(b).to_owned()];
        for (i, e) in self.chart.edges.iter().enumerate().skip(self.paired) {
            self.pairs.insert(pair(&e.from, &e.to), i);
        }
        self.paired = self.chart.edges.len();
        let known = self.pairs.get(&pair(&a, &b)).copied();
        let at = known.unwrap_or_else(|| {
            let mut edge = Edge::new(a.clone(), b.clone(), line.range);
            edge.end = None;
            self.chart.edges.push(edge);
            self.chart.edges.len() - 1
        });
        let point = self.chart.nodes.len();
        let mut node = Node::new(&id, Label::default(), Shape::SmallCircle);
        node.mentions.push(line.range);
        self.chart.nodes.push(node);
        self.classes.push(Class {
            plain: true,
            ..Class::default()
        });
        self.index.insert(id.clone(), point);
        // In the package the two are both in.
        if let Some(&p) = self.placed.get(&a)
            && self.placed.get(&b) == Some(&p)
        {
            self.chart.subgraphs[p].members.push(id.clone());
            self.placed.insert(id.clone(), p);
        }
        let first = &mut self.chart.edges[at];
        let mut second = first.clone();
        first.to.clone_from(&id);
        (first.end, first.end_label, first.rows[1]) = (None, None, None);
        second.from.clone_from(&id);
        (second.start, second.start_label, second.rows[0]) = (None, None, None);
        second.label = None;
        self.chart.edges.push(second);
        id
    }

    /// A link between classes (PCLS-4).
    fn link(&mut self, line: &Line, link: &Link) {
        link.report(line, &mut self.d);
        let from = self.link_end(line, link.from);
        let to = self.link_end(line, link.to);
        let mut edge = Edge::new(from, to, line.range);
        edge.start = link.start;
        edge.end = link.end;
        edge.stroke = link.stroke;
        edge.length = link.length;
        edge.constraint = link.constraint;
        edge.styles = link.styles.clone();
        edge.label = link.label.as_deref().map(Label::plain);
        edge.start_label = link.from_label.as_deref().map(Label::plain);
        edge.end_label = link.to_label.as_deref().map(Label::plain);
        (edge.click, edge.tooltip) = link::click(link.url, line.range_of(link.url), &mut self.d);
        self.chart.edges.push(edge);
    }

    /// Notes (PCLS-8): `note left of A : text`, a block to `end note`, `note "text" as N`,
    /// `note left : text` after a declaration, and `note on link`.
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
                let i = self.class(&id, range);
                self.chart.nodes[i].label = Label::plain(text);
                self.chart.nodes[i].shape = Shape::Note;
                self.chart.nodes[i].styles.extend(decor.styles);
                self.classes[i].plain = true;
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
        let target = match target.and_then(|t| name(&t).map(|n| n.0)) {
            Some(t) => t,
            None => match self.last.clone() {
                Some(t) => t,
                None => {
                    return self.warn(
                        line.range,
                        "a note needs `of` a class, or a class before it; ignoring it",
                    );
                }
            },
        };
        if self.index.contains_key(&target) || !self.packages.contains_key(&target) {
            if !self.index.contains_key(&target) {
                self.implicit.insert(target.clone());
            }
            self.class(&target, line.range);
        }
        self.chart.notes.push(Note {
            bare: false,
            target,
            side,
            label: Label::plain(text),
            styles,
            range,
        });
    }

    /// Stereotypes above the name, then the compartments (PCLS-2, PCLS-3, PCLS-7).
    fn finish(mut self) -> (Flowchart, Vec<Diagnostic>) {
        // A package of the same name replaces a node made only by a link end.
        let stray = |id: &String| self.implicit.contains(id) && self.packages.contains_key(id);
        // `A::m` is the member `m` of the class `A`, unless it is a class itself.
        let members: HashMap<String, (String, String)> = (self.implicit.iter())
            .filter_map(|id| {
                let (class, member) = id.rsplit_once("::")?;
                let known = self.index.contains_key(class)
                    && !(self.implicit.contains(class) && class.contains("::"));
                let class = class.to_owned();
                (known && !stray(&class)).then(|| (id.clone(), (class, member.to_owned())))
            })
            .collect();
        let gone = |id: &String| stray(id) || members.contains_key(id);
        // Its membership came before any entry for the package of the same id, so drop the
        // first one in the package it was made in.
        let mut drop: HashMap<usize, HashSet<String>> = HashMap::new();
        for id in self.implicit.iter().filter(|id| gone(id)) {
            if let Some(&p) = self.placed.get(id) {
                drop.entry(p).or_default().insert(id.clone());
            }
        }
        for (p, mut ids) in drop {
            self.chart.subgraphs[p].members.retain(|m| !ids.remove(m));
        }
        let (mut nodes, classes): (Vec<Node>, Vec<Class>) = std::mem::take(&mut self.chart.nodes)
            .into_iter()
            .zip(std::mem::take(&mut self.classes))
            .filter(|(n, _)| !gone(&n.id))
            .unzip();
        for (node, class) in nodes.iter_mut().zip(classes) {
            let hidden = self.parts.of(&node.id, &class.keyword, &class.stereotypes);
            if !class.stereotypes.is_empty() && !hidden(Part::Stereotypes) {
                let s: Vec<String> = class.stereotypes.iter().map(|s| format!("«{s}»")).collect();
                node.label.text = format!("{}\n{}", s.join(" "), node.label.text);
            }
            if class.plain {
                continue;
            }
            let marked = |row: &Row, methods: bool| {
                let mark = row.cells.first().and_then(|c| c.chars().next());
                mark.is_some_and(|c| hidden(Part::Marked(c, methods)))
            };
            if let Some(mut sections) = class.sections {
                if hidden(Part::Fields) && hidden(Part::Methods) {
                    continue;
                }
                let empty = hidden(Part::NoFields) && hidden(Part::NoMethods);
                for s in &mut sections {
                    s.retain(|row| {
                        let method = row.cells.first().is_some_and(|c| c.contains('('));
                        !marked(row, method)
                    });
                }
                sections.retain(|s| !(s.is_empty() && empty));
                node.sections = sections;
                continue;
            }
            let (mut fields, mut methods) = (class.fields, class.methods);
            fields.retain(|row| !marked(row, false));
            methods.retain(|row| !marked(row, true));
            let fields = (!hidden(Part::Fields)).then_some(fields);
            let methods = (!hidden(Part::Methods) && !class.fields_only).then_some(methods);
            let any = fields.iter().chain(&methods).any(|s| !s.is_empty());
            if !any {
                continue;
            }
            for (section, hide_empty) in [
                (fields, hidden(Part::NoFields)),
                (methods, hidden(Part::NoMethods)),
            ] {
                if let Some(s) = section
                    && !(s.is_empty() && hide_empty)
                {
                    node.sections.push(s);
                }
            }
        }
        let by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let row = |class: &str, member: &str| {
            let node = by_id.get(class)?;
            member_row(node, member)
        };
        for (edge, key) in &self.row_links {
            let edge = &mut self.chart.edges[*edge];
            edge.rows[0] = row(&edge.from, key);
        }
        if !members.is_empty() {
            for edge in &mut self.chart.edges {
                let ends = [&mut edge.from, &mut edge.to];
                for (end, joined) in ends.into_iter().zip(&mut edge.rows) {
                    if let Some((class, member)) = members.get(end) {
                        *joined = row(class, member);
                        end.clone_from(class);
                    }
                }
            }
            for note in &mut self.chart.notes {
                if let Some((class, _)) = members.get(&note.target) {
                    note.target.clone_from(class);
                }
            }
        }
        self.chart.nodes = nodes;
        self.elements.apply(&mut self.chart, &mut self.d);
        (self.chart, self.d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lower_src(body: &str) -> (Flowchart, Vec<String>) {
        let src = format!("@startuml\n{body}\n@enduml\n");
        let (diagram, d) = super::super::parse(&src).lower();
        (
            diagram.into_graph(),
            d.into_iter().map(|d| d.message).collect(),
        )
    }

    fn cells(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.cells[0].as_str()).collect()
    }

    #[test]
    fn too_deep_package_is_skipped_to_its_closer() {
        let n = MAX_DEPTH + 3;
        let deep = crate::lines::too_deep("packages", MAX_DEPTH);
        for open in ["package p{} {", "namespace n{} {", "together {"] {
            let mut body = String::new();
            for i in 0..n {
                body.push_str(&open.replace("{}", &i.to_string()));
                body.push('\n');
            }
            // Class bodies and notes inside do not end the skipped block early.
            body.push_str("class Hidden {\n}\nclass Q { x\n}\nnote left of Q\n}\nend note\n");
            body.push_str(&"}\n".repeat(n));
            body.push_str("class After");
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
    fn links_and_notes_join_members() {
        let (g, d) = lower_src(
            "package P {\nA::id --> B::owner : fk\n}\nclass A {\n+int id\n+go(int x): int\n}\n\
             class B {\nowner : int\n}\nA::go() --> B\nA::none --> A::id\n\
             note left of A::id : n\nns::C --> ns::D",
        );
        assert!(d.is_empty(), "{d:?}");
        let ids: Vec<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["A", "B", "ns::C", "ns::D"]);
        assert!(g.subgraphs[0].members.is_empty());
        let ends: Vec<_> = (g.edges.iter())
            .map(|e| (e.from.as_str(), e.to.as_str(), e.rows))
            .collect();
        assert_eq!(
            ends,
            [
                ("A", "B", [Some(1), Some(1)]),
                ("A", "B", [Some(2), None]),
                ("A", "A", [None, Some(1)]),
                ("ns::C", "ns::D", [None, None]),
            ]
        );
        assert_eq!(g.notes[0].target, "A");
        // A declared class of that name is the class.
        let (g, _) = lower_src("class A\nclass A::b\nA::b --> A");
        assert_eq!(g.edges[0].from, "A::b");
        let (g, d) = lower_src("map M {\nUK => London\nUS *-> W\n}\nobject u\nu --> M::UK");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.edges[0].rows, [Some(2), None]);
        assert_eq!(
            (g.edges[1].to.as_str(), g.edges[1].rows),
            ("M", [None, Some(1)])
        );
    }

    #[test]
    fn association_classes_join_the_link() {
        let (g, d) = lower_src(
            "package P {\nclass S\nclass C\n}\nS \"0..*\" <-- \"1\" C : in\n(S, C) .. E\n\
             F . (C,S)\n(S, X) .. E",
        );
        assert!(d.is_empty(), "{d:?}");
        let ends: Vec<_> = (g.edges.iter())
            .map(|e| (e.from.as_str(), e.to.as_str(), e.start, e.end))
            .collect();
        let point = Some(Arrow::Point);
        assert_eq!(
            ends,
            [
                ("S", "(S, C)", point, None),
                ("(S, C)", "C", None, None),
                ("(S, C)", "E", None, None),
                ("F", "(S, C)", None, None),
                ("S", "(S, X)", None, None),
                ("(S, X)", "X", None, None),
                ("(S, X)", "E", None, None),
            ]
        );
        let text = |l: &Option<Label>| l.as_ref().map(|l| l.text.clone());
        assert_eq!(text(&g.edges[0].start_label).as_deref(), Some("0..*"));
        assert_eq!(text(&g.edges[0].label).as_deref(), Some("in"));
        assert_eq!(text(&g.edges[1].end_label).as_deref(), Some("1"));
        assert_eq!(text(&g.edges[1].label), None);
        assert_eq!(g.subgraphs[0].members, ["S", "C", "(S, C)"]);
        assert_eq!(g.node("(S, C)").unwrap().shape, Shape::SmallCircle);
    }

    #[test]
    fn keyword_named_classes_link() {
        for name in [
            "Exception",
            "Entity",
            "Map",
            "Object",
            "Annotation",
            "Circle",
            "Record",
            "Package",
            "abstract",
        ] {
            let (g, d) = lower_src(&format!("class Z\n{name} --> X"));
            assert!(d.is_empty(), "{name}: {d:?}");
            assert_eq!(g.edges.len(), 1, "{name}");
            assert_eq!(g.edges[0].to, "X");
        }
        let (g, d) = lower_src("class Z\nException <|-- IOException");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.edges.len(), 1);
        let (g, d) = lower_src("class A\nentity E\npackage P {\nclass B\n}");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("A").is_some() && g.node("E").is_some() && g.node("B").is_some());
    }

    #[test]
    fn text_after_an_open_brace_is_the_first_member() {
        let (g, d) = lower_src("enum Color { RED\nGREEN\n}");
        assert_eq!(
            d,
            ["members start on the line after `{`; reading `RED` as one"]
        );
        let color = g.node("Color").unwrap();
        let rows: Vec<&str> = color
            .sections
            .iter()
            .flatten()
            .map(|r| r.cells[0].as_str())
            .collect();
        assert_eq!(rows, ["RED", "GREEN"]);
    }

    #[test]
    fn namespaced_member() {
        let (g, d) = lower_src("class ns::Foo\nns::Foo : +bar()");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("ns").is_none());
        assert_eq!(g.nodes.len(), 1);
        assert_eq!(g.nodes[0].sections.len(), 2);
    }

    #[test]
    fn dotted_name_after_keyword_is_a_declaration() {
        // `x.` reads as an arrow head, but `class x.y.Z {` declares a class.
        let (g, d) = lower_src("class x.y.Z {\n  -id : int\n  +run()\n}\nclass x.Y");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.edges.is_empty());
        assert!(g.node("x.y.Z").is_some() && g.node("x.Y").is_some());
    }

    #[test]
    fn link_end_package_replaces_stray_node() {
        let (g, d) = lower_src("A --> P\npackage P {\nclass B\n}");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("P").is_none());
        assert_eq!(g.edges.len(), 1);
        assert_eq!(g.edges[0].to, "P");
        assert!(
            g.subgraphs
                .iter()
                .all(|s| !s.members.iter().any(|m| m == "P"))
        );
    }

    #[test]
    fn note_named_class_links() {
        for name in ["note", "Note", "NOTE"] {
            let (g, d) = lower_src(&format!("class Z\n{name} --> X"));
            assert!(d.is_empty(), "{name}: {d:?}");
            assert_eq!(g.edges.len(), 1, "{name}");
            assert_eq!(g.edges[0].from, name);
            assert!(g.notes.is_empty(), "{name}");
        }
        // Real notes, even with arrow-like text, stay notes.
        let (g, d) = lower_src("class A\nnote \"x -> y\" as N\nnote right of A : a -> b");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.edges.is_empty(), "{:?}", g.edges.len());
        assert_eq!(g.node("N").unwrap().shape, Shape::Note);
        assert_eq!(g.notes.len(), 1);
    }

    #[test]
    fn members_and_links_of_keyword_named_classes() {
        let words = KINDS.iter().map(|&(k, _)| k);
        for word in words.chain(PACKAGES.iter().copied()).chain([
            "note",
            "abstract",
            "skinparam",
            "together",
        ]) {
            let name = format!("{}{}", word[..1].to_ascii_uppercase(), &word[1..]);
            let (g, d) = lower_src(&format!(
                "class Z {{\n f\n}}\n{name} : -id\n{name}: run()\n{name}::id --> Z::f\n\
                 {name} o-- Z\n{name} \"1\" --> \"2\" Z\n{name} ==> Z"
            ));
            assert!(d.is_empty(), "{name}: {d:?}");
            assert_eq!(g.edges.len(), 4, "{name}");
            assert!(g.edges.iter().all(|e| e.from == name && e.to == "Z"));
            assert!(g.notes.is_empty() && g.subgraphs.is_empty(), "{name}");
            let rows = g.node(&name).unwrap().sections.concat();
            let rows: Vec<&str> = rows.iter().map(|r| r.cells[0].as_str()).collect();
            assert_eq!(rows, ["-id", "run()"], "{name}");
        }
    }

    #[test]
    fn keyword_named_class_with_multiplicities() {
        let (g, d) = lower_src("class Z\nEntity \"1\" --> \"n\" Map : uses");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.edges.len(), 1);
        let e = &g.edges[0];
        assert_eq!((e.from.as_str(), e.to.as_str()), ("Entity", "Map"));
        assert_eq!(e.start_label.as_ref().unwrap().text, "1");
        assert_eq!(e.end_label.as_ref().unwrap().text, "n");
        // A declaration that merely follows a keyword is still a declaration.
        let (g, d) = lower_src("class Entity\nentity E2 <<x>>");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("E2").is_some());
        assert!(g.edges.is_empty());
    }

    #[test]
    fn member_colon_skips_double_colons() {
        let (g, d) = lower_src("class Z\nns::Foo::Bar : +x : int");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("ns").is_none() && g.node("ns::Foo").is_none());
        assert_eq!(g.nodes.len(), 2);
        assert_eq!(cells(&g.nodes[1].sections[0]), ["+x : int"]);
        // A member holding `::` itself.
        let (g, d) = lower_src("class Z\nA : +std::vector<int> v");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            cells(&g.node("A").unwrap().sections[0]),
            ["+std::vector<int> v"]
        );
        // Only `::` pairs: no member colon is an error, and a leading colon has no target.
        let (_, d) = lower_src("class Z\nns::Foo");
        assert_eq!(d, [STATEMENT]);
        let (_, d) = lower_src("class Z\n: x");
        assert_eq!(d, [STATEMENT]);
    }

    #[test]
    fn implicit_node_declared_then_packaged() {
        // Declared as a class, so the later package does not replace it.
        let (g, d) = lower_src("A --> P\nclass P\npackage P {\nclass B\n}");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("P").is_some());
        assert_eq!(g.edges[0].to, "P");
        // A link end that names an existing package never makes a node.
        let (g, d) = lower_src("package P {\nclass B\n}\nA --> P\nP --> C");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("P").is_none());
        assert_eq!(g.edges.len(), 2);
    }

    #[test]
    fn stray_node_removal_keeps_classes_aligned() {
        let (g, d) = lower_src(
            "X --> P1\nclass K {\n  km()\n}\nY --> P2\nclass L {\n  lf\n}\n\
             package P1 {\n}\npackage P2 {\n  class In\n}\nclass M {\n  mm()\n}\n\
             note left of M : n",
        );
        assert!(d.is_empty(), "{d:?}");
        let ids: Vec<_> = g.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["X", "K", "Y", "L", "In", "M"]);
        assert_eq!(cells(&g.node("K").unwrap().sections[1]), ["km()"]);
        assert_eq!(cells(&g.node("L").unwrap().sections[0]), ["lf"]);
        assert_eq!(cells(&g.node("M").unwrap().sections[1]), ["mm()"]);
        assert!(g.node("X").unwrap().sections.is_empty());
        assert!(
            g.subgraphs
                .iter()
                .all(|s| s.members.iter().all(|m| m != "P1" && m != "P2"))
        );
        assert_eq!(g.subgraphs[1].members, ["In"]);
        assert_eq!(g.notes[0].target, "M");
    }

    #[test]
    fn stray_package_removed_from_enclosing_subgraph() {
        // The link end `Q` is created inside `outer`, then a package `Q` replaces it.
        let (g, d) = lower_src("package outer {\nA --> Q\n}\npackage Q {\nclass B\n}");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("Q").is_none());
        assert_eq!(g.subgraphs[0].members, ["A"]);
    }

    #[test]
    fn stray_removal_keeps_nested_package_membership() {
        // The package `Q` itself stays a member of `outer`; only the stray node goes.
        let (g, d) = lower_src("A --> Q\npackage outer {\npackage Q {\nclass B\n}\n}");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("Q").is_none());
        let outer = g.subgraphs.iter().find(|s| s.id == "outer").unwrap();
        assert_eq!(outer.members, ["Q"]);
        // Both in one package: the node's entry goes and the package's stays.
        let (g, d) = lower_src("package outer {\nA --> Q\npackage Q {\nclass B\n}\n}");
        assert!(d.is_empty(), "{d:?}");
        assert!(g.node("Q").is_none());
        let outer = g.subgraphs.iter().find(|s| s.id == "outer").unwrap();
        assert_eq!(outer.members, ["A", "Q"]);
    }

    #[test]
    fn declarations() {
        let (g, d) = lower_src(
            "class \"Long name\" as L <<Entity>> #pink\nabstract class Shape\ninterface I<T>\n\
             enum E {\n  RED\n  GREEN\n}\nclass A extends Shape implements I",
        );
        assert!(d.is_empty(), "{d:?}");
        let label = |id: &str| g.node(id).unwrap().label.text.clone();
        assert_eq!(label("L"), "«Entity»\nLong name");
        assert_eq!(g.node("L").unwrap().styles[0].value, "#ffc0cb");
        assert_eq!(label("Shape"), "«abstract»\nShape");
        assert_eq!(label("I"), "«interface»\nI<T>");
        assert_eq!(cells(&g.node("E").unwrap().sections[0]), ["RED", "GREEN"]);
        let edges: Vec<_> = g
            .edges
            .iter()
            .map(|e| (e.from.as_str(), e.to.as_str(), e.stroke))
            .collect();
        assert_eq!(
            edges,
            [("Shape", "A", Stroke::Normal), ("I", "A", Stroke::Dotted)]
        );
    }

    #[test]
    fn generic_parents_are_one_class() {
        let (g, d) = lower_src(
            "class Cache extends HashMap<String, Integer> implements Map<K, V>, Serializable",
        );
        assert!(d.is_empty(), "{d:?}");
        let edges: Vec<_> = g
            .edges
            .iter()
            .map(|e| (e.from.as_str(), e.to.as_str()))
            .collect();
        assert_eq!(
            edges,
            [
                ("HashMap", "Cache"),
                ("Map", "Cache"),
                ("Serializable", "Cache")
            ]
        );
        assert_eq!(g.nodes.len(), 4);
    }

    #[test]
    fn object_rows_with_parentheses_are_fields() {
        let (g, d) = lower_src(
            "object user { name = \"Dummy\"; born = Date(2000) }\nobject o {\n  call()\n}",
        );
        assert!(d.is_empty(), "{d:?}");
        let user = g.node("user").unwrap();
        assert_eq!(user.sections.len(), 1);
        assert_eq!(
            cells(&user.sections[0]),
            ["name = \"Dummy\"", "born = Date(2000)"]
        );
        assert_eq!(cells(&g.node("o").unwrap().sections[0]), ["call()"]);
    }

    #[test]
    fn members() {
        let (g, d) = lower_src(
            "class A {\n  -id : int\n  +{static} make() : A\n  {abstract} #draw()\n  {method} run\n}\n\
             A : +name : String\nclass B {\n  a\n  --\n  b()\n  .. Getters ..\n  c()\n}",
        );
        assert!(d.is_empty(), "{d:?}");
        let a = g.node("A").unwrap();
        assert_eq!(cells(&a.sections[0]), ["-id : int", "+name : String"]);
        assert_eq!(cells(&a.sections[1]), ["+make() : A", "#draw()", "run"]);
        assert!(a.sections[1][0].underline && a.sections[1][1].italic);
        let b = g.node("B").unwrap();
        let sections: Vec<_> = b.sections.iter().map(|s| cells(s)).collect();
        assert_eq!(sections, [vec!["a"], vec!["b()"], vec!["Getters", "c()"]]);
        let (g, d) = lower_src(
            "class A {\n  a : int [[[https://a.b/c]]]\n  b [[https://a.b/c]]\n  c[][][]\n}\n\
             A : d() [[[https://a.b/c{a tip} text]]]",
        );
        assert!(d.is_empty(), "{d:?}");
        let a = g.node("A").unwrap();
        assert_eq!(
            cells(&a.sections[0]),
            ["a : int", "b [[https://a.b/c]]", "c[][][]"]
        );
        assert_eq!(cells(&a.sections[1]), ["d()"]);
        let (g, _) = lower_src("hide empty members\nclass A {\n  x\n}\nclass B");
        assert_eq!(g.node("A").unwrap().sections.len(), 1);
        assert!(g.node("B").unwrap().sections.is_empty());
    }

    #[test]
    fn links_packages_and_notes() {
        let (g, d) = lower_src(
            "package shop {\n  class Order\n  package items {\n    class Item\n  }\n}\n\
             Order \"1\" *-- \"many\" Item : contains\nOrder ..> Customer\nnote left of Order : n\n\
             note \"free\" as N\nN .. Item\nnote on link : about\nmap M {\n  k => v\n}",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(g.subgraphs[0].members, ["Order", "items"]);
        assert_eq!(g.subgraphs[1].members, ["Item"]);
        let e = &g.edges[0];
        assert_eq!((e.start, e.end), (Some(Arrow::Diamond), None));
        assert_eq!(e.start_label.as_ref().unwrap().text, "1");
        assert_eq!(e.label.as_ref().unwrap().text, "contains");
        assert!(g.node("Customer").is_some());
        assert_eq!(g.notes[0].target, "Order");
        assert_eq!(g.node("N").unwrap().shape, Shape::Note);
        assert_eq!(g.edges[2].label.as_ref().unwrap().text, "about");
        assert_eq!(g.node("M").unwrap().sections[0][0].cells, ["k", "v"]);
    }

    /// A note on a package, declared before or after it, makes no class of that name.
    #[test]
    fn notes_on_packages() {
        for body in [
            "package \"Shop\" as P {\nclass A\n}\nnote top of P #pink : n",
            "note top of P #pink : n\npackage \"Shop\" as P {\nclass A\n}",
        ] {
            let (g, d) = lower_src(body);
            assert!(d.is_empty(), "{d:?}");
            assert_eq!((g.nodes.len(), g.subgraphs.len()), (1, 1), "{body}");
            assert_eq!(g.subgraphs[0].members, ["A"], "{body}");
            let note = &g.notes[0];
            assert_eq!(
                (note.target.as_str(), note.styles.len()),
                ("P", 1),
                "{body}"
            );
        }
    }

    /// What follows a package's or a class's name is read in any order, and nothing of it is
    /// dropped without a word.
    #[test]
    fn parts_after_a_name() {
        let (g, d) = lower_src(
            "package A #pink;line:red <<big one>> [[http://x.y]] $t {\n  class B\n}\nhide $t",
        );
        assert!(d.is_empty(), "{d:?}");
        assert!(g.subgraphs.is_empty() || g.subgraphs[0].members.is_empty());
        let (g, d) = lower_src(
            "package A [[http://x.y]] #pink;line:red <<big one>> zq {\n  class B\n}\n\
             package C <<x {\n  class D <<y\n  class E <<z {\n    m\n  }\n}",
        );
        let unclosed = lines::UNCLOSED_STEREOTYPE;
        assert_eq!(
            d,
            [
                "`zq` is not drawn; ignoring it",
                unclosed,
                unclosed,
                unclosed
            ]
        );
        let a = &g.subgraphs[0];
        assert!(a.click.is_some());
        let styles: Vec<&str> = a.styles.iter().map(|s| s.property.as_str()).collect();
        assert_eq!(styles, ["fill", "stroke"]);
        assert_eq!(a.members, ["B"]);
        assert_eq!(g.subgraphs[1].members, ["D", "E"]);
        assert_eq!(g.node("E").unwrap().sections[0][0].cells, ["m"]);
    }

    #[test]
    fn errors() {
        let (_, d) = lower_src(
            "class A {\n  x\nwhat is this\n}\n}\nclass B <<x>> ?\nA -[wavy]-> B\nclass C {",
        );
        assert_eq!(
            d,
            [
                "`}` without a `{` to close",
                "`?` is not drawn; ignoring it",
                "`-[wavy]->`: style `wavy` is not drawn; ignoring it",
                "unclosed `class` body: expected `}`",
            ],
        );
    }
}
