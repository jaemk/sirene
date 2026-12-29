//! Editing support for diagram source (LSP-*): completion, hover, definitions, references, and
//! document symbols, shared by the GUI's source pane, `sirene lsp`, and the web editor.
//!
//! Every function reads the source afresh, picking its language as lowering does and lowering it,
//! so the answers agree with what is drawn (LSP-1). Offsets and ranges are byte offsets into the
//! source; an offset inside a character is moved back to the character's start.

pub mod markdown;
#[cfg(test)]
mod tests;
mod text;
mod vocab;

use std::collections::HashMap;
use std::ops::Range;

use crate::Error;
use crate::diagram::{self, Diagram, Kind, Lang, Lowered};
use crate::flowchart::Shape;
use crate::highlight::{self, Class};

/// What a completion item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CompletionKind {
    /// A diagram header: a Mermaid type, a DOT graph, or a PlantUML `@start` line.
    Header,
    Keyword,
    /// A name the diagram defines (LSP-4).
    Name,
    /// A Mermaid `@{ shape }` name or alias.
    Shape,
    /// A `classDef` name.
    Class,
    Theme,
    /// A DOT attribute or a PlantUML `skinparam` setting.
    Attribute,
    /// One of an attribute's values.
    Value,
    Color,
    /// A PlantUML preprocessor directive.
    Directive,
    /// A PlantUML builtin function.
    Function,
    /// A TeX command.
    Command,
}

impl CompletionKind {
    /// A lowercase name for the kind, e.g. for a CSS class.
    pub fn name(self) -> &'static str {
        match self {
            CompletionKind::Header => "header",
            CompletionKind::Keyword => "keyword",
            CompletionKind::Name => "name",
            CompletionKind::Shape => "shape",
            CompletionKind::Class => "class",
            CompletionKind::Theme => "theme",
            CompletionKind::Attribute => "attribute",
            CompletionKind::Value => "value",
            CompletionKind::Color => "color",
            CompletionKind::Directive => "directive",
            CompletionKind::Function => "function",
            CompletionKind::Command => "command",
        }
    }
}

/// One completion item (LSP-2).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// What the list shows, which is also the text inserted.
    pub label: String,
    pub kind: CompletionKind,
    /// One line on what the item is or does.
    pub detail: Option<String>,
    /// The text before the cursor the item replaces: the partial word, with its `\`, `!`, `%`,
    /// `#`, or `@`.
    pub replace: Range<usize>,
}

/// What hovering a word shows (LSP-3).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hover {
    /// The word hovered.
    pub range: Range<usize>,
    /// Markdown.
    pub text: String,
}

/// What a name a diagram defines is (LSP-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SymbolKind {
    Node,
    /// A subgraph or cluster.
    Cluster,
    Participant,
    /// A git graph's branch.
    Branch,
}

impl SymbolKind {
    /// A lowercase name for the kind, as a hover shows it.
    pub fn name(self) -> &'static str {
        match self {
            SymbolKind::Node => "node",
            SymbolKind::Cluster => "cluster",
            SymbolKind::Participant => "participant",
            SymbolKind::Branch => "branch",
        }
    }
}

/// A name a diagram defines (LSP-5).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    /// The text drawn for it; the name when it has no label of its own.
    pub label: String,
    /// Its first mention.
    pub range: Range<usize>,
}

/// The items that fit at `offset` in `src`, read as `lang` when given (LSP-2).
pub fn complete(src: &str, offset: usize, lang: Option<Lang>) -> Vec<Completion> {
    let offset = floor(src, offset);
    let doc = Doc::new(src, lang);
    let line_start = src[..offset].rfind('\n').map_or(0, |i| i + 1);

    // A TeX command, inside a formula.
    let tex_start = letters_start(src, offset);
    if src[..tex_start].ends_with('\\') {
        let mut items = Items::new(src, tex_start - 1..offset);
        if doc.in_tex(line_start, offset) {
            for c in crate::math::commands::commands() {
                let detail = match (c.glyph, c.args) {
                    (Some(g), _) => Some(g.to_owned()),
                    (None, 0) => None,
                    (None, 1) => Some("1 argument".to_owned()),
                    (None, n) => Some(format!("{n} arguments")),
                };
                items.add(format!("\\{}", c.name), CompletionKind::Command, detail);
            }
        }
        // TeX names are case sensitive: `\alpha` is not `\Alpha`.
        let typed = items.typed;
        items.out.retain(|c| c.label.starts_with(typed));
        return items.out;
    }
    if doc.kind() == Kind::Latex {
        return Vec::new();
    }

    let start = word_start(src, offset);
    let before = &src[line_start..start];
    let sigil = before
        .chars()
        .next_back()
        .filter(|c| matches!(c, '!' | '%' | '#' | '@'));
    let word = Items::new(src, start..offset);
    let with_sigil = || Items::new(src, start - 1..offset);
    let bare = sigil.map_or(before, |s| &before[..before.len() - s.len_utf8()]);

    // A Mermaid theme, before the comment check: an unclosed directive reads as a comment.
    if doc.kind().lang() == Lang::Mermaid && unquoted(before).ends_with("theme:") {
        let mut items = word;
        for name in crate::theme::NAMES {
            items.add(*name, CompletionKind::Theme, None);
        }
        return items.out;
    }
    if doc.inside(Class::Comment, offset) {
        return Vec::new();
    }

    // The header, before the first statement.
    if bare.trim().is_empty() && first_statement(src, line_start) {
        let mut items = if sigil == Some('@') {
            with_sigil()
        } else {
            word
        };
        let langs = match lang {
            Some(l) => vec![l],
            None => vec![Lang::Mermaid, Lang::Dot, Lang::PlantUml],
        };
        for l in langs {
            match l {
                Lang::Mermaid if sigil.is_none() => {
                    for (h, kind) in Kind::mermaid_headers() {
                        items.add(h, CompletionKind::Header, Some(kind.name().to_owned()));
                    }
                }
                Lang::Dot if sigil.is_none() => {
                    for (h, detail) in vocab::DOT_HEADERS {
                        items.add(*h, CompletionKind::Header, Some((*detail).to_owned()));
                    }
                }
                Lang::PlantUml if sigil.is_none_or(|s| s == '@') => {
                    for w in crate::plantuml::start_words() {
                        items.add(format!("@start{w}"), CompletionKind::Header, None);
                    }
                }
                _ => {}
            }
        }
        return items.out;
    }

    match doc.kind().lang() {
        Lang::Mermaid if sigil.is_none() => mermaid(&doc, word, before),
        Lang::Dot if sigil.is_none() => dot(&doc, word, before),
        Lang::PlantUml => match sigil {
            None => plantuml(&doc, word, before),
            Some(s) => plantuml_sigil(&doc, with_sigil(), s, bare),
        },
        _ => Vec::new(),
    }
}

fn mermaid(doc: &Doc, mut items: Items, before: &str) -> Vec<Completion> {
    let lead = unquoted(before);
    if lead.ends_with("shape:") && before.contains("@{") {
        for &(name, shape) in Shape::names() {
            let detail = (name != shape.name()).then(|| format!("alias of `{}`", shape.name()));
            items.add(name, CompletionKind::Shape, detail);
        }
        return items.out;
    }
    // `A:::name`, or `class a,b name` outside class diagrams, whose `class` declares a class.
    let mut words = before.split_whitespace();
    let class_stmt = doc.kind() != Kind::Class
        && words.next() == Some("class")
        && words.next().is_some()
        && words.next().is_none()
        && before.ends_with(char::is_whitespace);
    if before.ends_with(":::") || class_stmt {
        if let Some(g) = doc.lowered.diagram.graph() {
            for c in &g.classes {
                items.add(c.name.as_str(), CompletionKind::Class, None);
            }
        }
        return items.out;
    }
    if doc.inside(Class::String, items.replace.end) || doc.in_label(before) {
        return Vec::new();
    }
    // A direction, after `direction` or a flowchart's header.
    let line_start = items.replace.start - before.len();
    let lead = before.trim();
    let header = first_statement(doc.src, line_start)
        && Kind::mermaid_headers()
            .iter()
            .any(|&(h, k)| h == lead && vocab::takes_direction(k));
    if lead == "direction" || header {
        for (d, detail) in vocab::DIRECTIONS {
            items.add(*d, CompletionKind::Value, Some((*detail).to_owned()));
        }
        return items.out;
    }
    if before.trim().is_empty() {
        for (kw, detail) in vocab::keywords(doc.kind()) {
            items.add(*kw, CompletionKind::Keyword, Some((*detail).to_owned()));
        }
    }
    items.names(doc);
    items.out
}

fn dot(doc: &Doc, mut items: Items, before: &str) -> Vec<Completion> {
    let src = doc.src;
    let start = items.replace.start;
    // A value, after `name=`.
    if let Some(lead) = unquoted(before).strip_suffix('=') {
        let name = lead
            .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        for v in vocab::dot_values(&name) {
            items.add(*v, CompletionKind::Value, None);
        }
        if vocab::dot_color(&name) {
            items.colors();
        }
        return items.out;
    }
    if doc.inside(Class::String, items.replace.end) {
        return Vec::new();
    }
    // An attribute name, inside `[...]`.
    let head = &src[..start];
    let open = head.rfind('[');
    if open.is_some_and(|o| head.rfind(']').is_none_or(|c| c < o)) {
        let open = open.unwrap_or(0);
        let stmt_start = src[..open]
            .rfind([';', '{', '}', '\n'])
            .map_or(0, |i| i + 1);
        let stmt = src[stmt_start..open].trim();
        let attrs = match stmt.rsplit(char::is_whitespace).next().unwrap_or("") {
            w if w.eq_ignore_ascii_case("graph") => crate::dot::lower::GRAPH_ATTRS,
            w if w.eq_ignore_ascii_case("edge") => crate::dot::lower::EDGE_ATTRS,
            w if w.eq_ignore_ascii_case("node") => crate::dot::lower::NODE_ATTRS,
            _ if stmt.contains("->") || stmt.contains("--") => crate::dot::lower::EDGE_ATTRS,
            _ => crate::dot::lower::NODE_ATTRS,
        };
        for a in attrs {
            items.add(
                *a,
                CompletionKind::Attribute,
                vocab::dot_attribute(a).map(str::to_owned),
            );
        }
        return items.out;
    }
    let lead = before.trim();
    if lead.is_empty() || lead.ends_with(['{', ';']) {
        for (kw, detail) in vocab::DOT_KEYWORDS {
            items.add(*kw, CompletionKind::Keyword, Some((*detail).to_owned()));
        }
        items.names(doc);
        for a in crate::dot::lower::GRAPH_ATTRS.iter().chain(&["rank"]) {
            items.add(
                *a,
                CompletionKind::Attribute,
                vocab::dot_attribute(a).map(str::to_owned),
            );
        }
        return items.out;
    }
    items.names(doc);
    items.out
}

fn plantuml(doc: &Doc, mut items: Items, before: &str) -> Vec<Completion> {
    if before.trim().eq_ignore_ascii_case("skinparam") {
        for s in crate::plantuml::skinparams() {
            items.add(s, CompletionKind::Attribute, None);
        }
        return items.out;
    }
    if before.trim().eq_ignore_ascii_case("!theme") {
        for name in crate::plantuml::themes() {
            items.add(name, CompletionKind::Attribute, None);
        }
        return items.out;
    }
    if doc.inside(Class::String, items.replace.end) || in_label(before) {
        return Vec::new();
    }
    if before.trim().is_empty() {
        items.add(
            "skinparam",
            CompletionKind::Keyword,
            Some("An appearance setting: `skinparam ArrowColor red`".to_owned()),
        );
        for kw in crate::highlight::PLANTUML {
            items.add(*kw, CompletionKind::Keyword, None);
        }
    }
    items.names(doc);
    items.out
}

fn plantuml_sigil(doc: &Doc, mut items: Items, sigil: char, bare: &str) -> Vec<Completion> {
    match sigil {
        '!' if bare.trim().is_empty() => {
            for (d, detail) in vocab::PLANTUML_DIRECTIVES {
                items.add(
                    format!("!{d}"),
                    CompletionKind::Directive,
                    Some((*detail).to_owned()),
                );
            }
        }
        '%' => {
            for (f, detail) in vocab::PLANTUML_BUILTINS {
                items.add(
                    format!("%{f}"),
                    CompletionKind::Function,
                    Some((*detail).to_owned()),
                );
            }
        }
        '#' => items.colors_with('#'),
        '@' if bare.trim().is_empty() => {
            // The `@end` of the open document first, then a new one's `@start`.
            let open = doc.src[..items.replace.start]
                .lines()
                .rev()
                .map(str::trim)
                .find(|l| l.starts_with('@'))
                .and_then(|l| l.strip_prefix("@start"));
            if let Some(w) = open {
                let w = w.split_whitespace().next().unwrap_or("");
                items.add(format!("@end{w}"), CompletionKind::Keyword, None);
            }
            for w in crate::plantuml::start_words() {
                items.add(format!("@start{w}"), CompletionKind::Header, None);
            }
        }
        _ => {}
    }
    items.out
}

/// What the word at `offset` is (LSP-3).
pub fn hover(src: &str, offset: usize, lang: Option<Lang>) -> Option<Hover> {
    let offset = floor(src, offset);
    let doc = Doc::new(src, lang);
    let line_start = src[..offset].rfind('\n').map_or(0, |i| i + 1);
    let hover = |range: Range<usize>, text: String| Some(Hover { range, text });

    // A TeX command.
    let start = letters_start(src, offset);
    if src[..start].ends_with('\\') && doc.in_tex(line_start, offset) {
        let end = letters_end(src, offset);
        let c = crate::math::commands::command(&src[start..end])?;
        let text = match (c.glyph, c.args) {
            (Some(g), _) => format!("`\\{}` draws {g}", c.name),
            (None, 0) => format!("`\\{}`", c.name),
            (None, 1) => format!("`\\{}` takes 1 argument", c.name),
            (None, n) => format!("`\\{}` takes {n} arguments", c.name),
        };
        return hover(start - 1..end, text);
    }
    if doc.inside(Class::Comment, offset) {
        return None;
    }

    let range = word_range(src, offset)?;
    let word = &src[range.clone()];
    if let Some(n) = doc.name_at(offset) {
        let label = if n.label.is_empty() || n.label == n.id {
            String::new()
        } else {
            format!(": {}", n.label.replace('\n', " "))
        };
        let count = n.mentions.len();
        let plural = if count == 1 { "" } else { "s" };
        return hover(
            range,
            format!(
                "{} `{}`{label}\n\n{count} mention{plural}",
                n.kind.name(),
                n.shown(src)
            ),
        );
    }

    let before = &src[line_start..range.start];
    let sigil = before.chars().next_back();
    let detail = |words: &[vocab::Word]| {
        words
            .iter()
            .find(|(w, _)| w.eq_ignore_ascii_case(word))
            .map(|(_, d)| (*d).to_owned())
    };
    let text = match doc.kind().lang() {
        Lang::Mermaid => {
            if first_statement(src, line_start) && before.trim().is_empty() {
                Kind::mermaid_headers()
                    .into_iter()
                    .find(|(h, _)| *h == word)
                    .map(|(_, k)| format!("Starts a {}", k.name()))
            } else if unquoted(before).ends_with("shape:") {
                Shape::from_name(word).map(|shape| {
                    let aliases: Vec<String> = Shape::names()
                        .iter()
                        .filter(|(n, s)| *s == shape && *n != shape.name())
                        .map(|(n, _)| format!("`{n}`"))
                        .collect();
                    if aliases.is_empty() {
                        format!("Shape `{}`", shape.name())
                    } else {
                        format!("Shape `{}`, also {}", shape.name(), aliases.join(", "))
                    }
                })
            } else if before.trim().is_empty() {
                detail(vocab::keywords(doc.kind()))
            } else {
                None
            }
        }
        Lang::Dot => {
            let after = src[range.end..].trim_start();
            if after.starts_with('=') {
                let name = word.to_ascii_lowercase();
                vocab::dot_attribute(&name).map(|d| {
                    let targets = vocab::dot_targets(&name);
                    if targets.is_empty() {
                        d.to_owned()
                    } else {
                        format!("{d}\n\nOn: {}", targets.join(", "))
                    }
                })
            } else if first_statement(src, line_start) {
                detail(vocab::DOT_HEADERS)
            } else {
                detail(vocab::DOT_KEYWORDS)
            }
        }
        Lang::PlantUml => match sigil {
            Some('!') => detail(vocab::PLANTUML_DIRECTIVES),
            Some('%') => detail(vocab::PLANTUML_BUILTINS),
            _ => None,
        },
        _ => None,
    }?;
    let range = match sigil {
        Some(s @ ('!' | '%')) if doc.kind().lang() == Lang::PlantUml => {
            range.start - s.len_utf8()..range.end
        }
        _ => range,
    };
    hover(range, text)
}

/// The first mention of the name at `offset` (LSP-4).
pub fn definition(src: &str, offset: usize, lang: Option<Lang>) -> Option<Range<usize>> {
    let doc = Doc::new(src, lang);
    doc.name_at(floor(src, offset))?.mentions.into_iter().next()
}

/// Every mention of the name at `offset`, in source order (LSP-4).
pub fn references(src: &str, offset: usize, lang: Option<Lang>) -> Vec<Range<usize>> {
    let doc = Doc::new(src, lang);
    doc.name_at(floor(src, offset))
        .map(|n| n.mentions)
        .unwrap_or_default()
}

/// The range of the name at `offset`, when there is one to rename (LSP-11).
pub fn renamable(src: &str, offset: usize, lang: Option<Lang>) -> Option<Range<usize>> {
    let offset = floor(src, offset);
    let name = Doc::new(src, lang).name_at(offset)?;
    let at = |r: &Range<usize>| touches(src, r, offset) && src[r.clone()] == name.id;
    name.mentions.into_iter().find(at)
}

/// The ranges to replace with `name` to rename the name at `offset`, in source order (LSP-11).
///
/// An error when there is no name at `offset`, when `name` is one the diagram already defines,
/// and when the diagram would not read the same with it.
pub fn rename(
    src: &str,
    offset: usize,
    name: &str,
    lang: Option<Lang>,
) -> Result<Vec<Range<usize>>, Error> {
    let doc = Doc::new(src, lang);
    let Some(old) = doc.name_at(floor(src, offset)) else {
        return Err(Error::new("there is no name here to rename"));
    };
    if name == old.id {
        return Ok(Vec::new());
    }
    let names = doc.names();
    if names.iter().any(|n| n.id == name) {
        return Err(Error::new(format!("the diagram already has a `{name}`")));
    }
    // Such as an activity's step, or a mention with its characters escaped.
    if old.mentions.iter().any(|r| src[r.clone()] != old.id) {
        return Err(Error::new("what is here is not written as a name"));
    }
    let mut out = String::with_capacity(src.len());
    let mut at = 0;
    for r in &old.mentions {
        out.push_str(&src[at..r.start]);
        out.push_str(name);
        at = r.end;
    }
    out.push_str(&src[at..]);
    // The same names, mentioned as often and with the same labels, and as many problems. Labels
    // and other ids can hold the name (a class's label, a composite state's start), so the old
    // and the new one count as equal in them.
    let new = Doc::new(&out, lang);
    let (long, short) = if name.len() > old.id.len() {
        (name, old.id.as_str())
    } else {
        (old.id.as_str(), name)
    };
    let either = |s: &str| match short {
        "" => s.to_owned(),
        _ => s.replace(long, "\0").replace(short, "\0"),
    };
    let shape = |n: &Name| (either(&n.id), n.kind, either(&n.label), n.mentions.len());
    let same = new.kind() == doc.kind()
        && new.lowered.diagnostics.len() == doc.lowered.diagnostics.len()
        && new.names().iter().map(shape).eq(names.iter().map(shape));
    if !same {
        return Err(Error::new(format!(
            "`{name}` cannot be written as a name here"
        )));
    }
    Ok(old.mentions)
}

/// The names `src` defines, in the order of their first mentions (LSP-5).
pub fn symbols(src: &str, lang: Option<Lang>) -> Vec<Symbol> {
    Doc::new(src, lang)
        .names()
        .into_iter()
        .map(|n| {
            let name = n.shown(src).to_owned();
            Symbol {
                label: if n.label.is_empty() {
                    name.clone()
                } else {
                    n.label
                },
                name,
                kind: n.kind,
                range: n.mentions[0].clone(),
            }
        })
        .collect()
}

/// A source, lowered, and its highlighting spans.
struct Doc<'a> {
    src: &'a str,
    lowered: Lowered,
    spans: Vec<(Range<usize>, Class)>,
}

/// A name the diagram defines and its mentions, never empty.
struct Name {
    id: String,
    kind: SymbolKind,
    label: String,
    mentions: Vec<Range<usize>>,
}

impl Name {
    /// Whether `src` has the name: not a state's `[*]`, a note, or an activity's step, whose ids
    /// are made up.
    fn is_written(&self, src: &str) -> bool {
        self.mentions.iter().any(|r| src[r.clone()] == self.id)
    }

    /// The name, or else the first line of its label or of what is written there.
    fn shown<'a>(&'a self, src: &'a str) -> &'a str {
        if self.is_written(src) {
            return &self.id;
        }
        let first = |s: &'a str| s.lines().map(str::trim).find(|l| !l.is_empty());
        first(&self.label)
            .or_else(|| first(&src[self.mentions[0].clone()]))
            .unwrap_or(&self.id)
    }
}

/// The ranges of each word (a run of letters, digits, and `_`) in a source, built on first use.
type WordIndex<'a> = std::cell::OnceCell<HashMap<&'a str, Vec<Range<usize>>>>;

/// The ranges of each word of `src`, in order.
fn word_runs(src: &str) -> HashMap<&str, Vec<Range<usize>>> {
    let mut out: HashMap<&str, Vec<Range<usize>>> = HashMap::new();
    let mut start = None;
    let ends = src.char_indices().map(Some).chain([None]);
    for c in ends {
        let at = c.map_or(src.len(), |(i, _)| i);
        match (
            start,
            c.is_some_and(|(_, c)| c.is_alphanumeric() || c == '_'),
        ) {
            (None, true) => start = Some(at),
            (Some(s), false) => {
                if let Some(word) = src.get(s..at) {
                    out.entry(word).or_default().push(s..at);
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

impl<'a> Doc<'a> {
    fn new(src: &'a str, lang: Option<Lang>) -> Self {
        Doc {
            src,
            lowered: diagram::lower_as(src, lang),
            spans: highlight::highlight(src, lang),
        }
    }

    fn kind(&self) -> Kind {
        self.lowered.kind
    }

    /// Whether `offset` is inside, or at the end of, a span of `class`.
    fn inside(&self, class: Class, offset: usize) -> bool {
        self.spans
            .iter()
            .any(|(r, c)| *c == class && r.start < offset && offset <= r.end)
    }

    /// Whether `offset` is in a formula: a TeX source, `$$...$$` on a Mermaid or DOT line, or a
    /// PlantUML `@startlatex` or `@startmath` document or `<latex>` or `<math>` element.
    fn in_tex(&self, line_start: usize, offset: usize) -> bool {
        let src = self.src;
        match self.kind().lang() {
            Lang::Latex => true,
            Lang::Mermaid | Lang::Dot => src[line_start..offset].matches("$$").count() % 2 == 1,
            Lang::PlantUml => {
                let first = src
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("");
                let first = first.to_ascii_lowercase();
                if first.starts_with("@startlatex") || first.starts_with("@startmath") {
                    return true;
                }
                let head = src[..offset].to_ascii_lowercase();
                let last = |tags: [&str; 2]| tags.iter().filter_map(|t| head.rfind(t)).max();
                match (last(["<latex>", "<math>"]), last(["</latex>", "</math>"])) {
                    (Some(open), close) => close.is_none_or(|c| c < open),
                    (None, _) => false,
                }
            }
            Lang::Visio => false,
        }
    }

    /// The names the diagram defines, in the order of their first mentions (LSP-4).
    fn names(&self) -> Vec<Name> {
        let mut out = Vec::new();
        let mut push = |id: &str, kind, label: String, mentions: Vec<Range<usize>>| {
            if !id.is_empty() && !mentions.is_empty() {
                out.push(Name {
                    id: id.to_owned(),
                    kind,
                    label,
                    mentions,
                });
            }
        };
        let index = WordIndex::new();
        let text = text::ranges(self.src, self.kind());
        let words = |name: &str| self.words(name, &index, &text);
        let mut diagram = &self.lowered.diagram;
        while let Diagram::Decorated(d) = diagram {
            diagram = &d.diagram;
        }
        match diagram {
            Diagram::Graph(g) => {
                for n in &g.nodes {
                    let recorded = n
                        .mentions
                        .iter()
                        .map(|r| usize::from(r.start())..usize::from(r.end()));
                    // DOT records every mention; the others not `style A`, `note for A`, and such.
                    let words = match self.kind().lang() {
                        Lang::Dot if !n.mentions.is_empty() => Vec::new(),
                        _ => words(&n.id),
                    };
                    let mentions = self.mentions(&n.id, recorded, words);
                    push(&n.id, SymbolKind::Node, n.label.text.clone(), mentions);
                }
                for s in g.subgraphs.iter().filter(|s| !s.region) {
                    push(
                        &s.id,
                        SymbolKind::Cluster,
                        s.title.text.clone(),
                        words(&s.id),
                    );
                }
            }
            Diagram::Sequence(s) => {
                for p in &s.participants {
                    push(
                        &p.id,
                        SymbolKind::Participant,
                        p.label.join(" "),
                        words(&p.id),
                    );
                }
            }
            Diagram::Git(g) => {
                for b in &g.branches {
                    push(&b.name, SymbolKind::Branch, String::new(), words(&b.name));
                }
            }
            _ => {}
        }
        apart(&mut out);
        out.sort_by_key(|n| n.mentions[0].start);
        out
    }

    /// The mentions of a node: `words`, and the name in each range lowering `recorded`, which runs
    /// over the node's shape and label or its whole statement. A range that does not have the
    /// name as it is written is kept whole.
    fn mentions(
        &self,
        name: &str,
        recorded: impl Iterator<Item = Range<usize>>,
        words: Vec<Range<usize>>,
    ) -> Vec<Range<usize>> {
        let mut out = words;
        let known = out.len();
        for r in recorded {
            let text = self.src.get(r.clone()).unwrap_or("");
            let first = out[..known].partition_point(|w| w.start < r.start);
            if !text.starts_with(name) && out[first..known].first().is_some_and(|w| w.end <= r.end)
            {
                continue;
            }
            let found = text.match_indices(name).map(|(i, _)| i).find(|&i| {
                !joins(text[..i].chars().next_back())
                    && !joins(text[i + name.len()..].chars().next())
            });
            out.push(match found {
                Some(i) => r.start + i..r.start + i + name.len(),
                None => r,
            });
        }
        out.sort_by_key(|r| (r.start, r.end));
        out.dedup();
        out
    }

    /// The whole-word occurrences of `name` outside comments, the free `text` of the source, and
    /// labels: not after a `:` or inside brackets on its line, and not in a string other than one
    /// holding just the name. It is found by its rarest word in `index`, the source's words,
    /// built on the first lookup, so many names cost one pass over the source.
    fn words(&self, name: &str, index: &WordIndex<'a>, text: &[Range<usize>]) -> Vec<Range<usize>> {
        let src = self.src;
        let index = index.get_or_init(|| word_runs(src));
        let rarest = name
            .split(|c| !joins(Some(c)))
            .filter(|w| !w.is_empty())
            .map(|w| (w, index.get(w).map_or(&[][..], Vec::as_slice)))
            .min_by_key(|(_, at)| at.len());
        let found: Vec<Range<usize>> = match rarest {
            Some((word, at)) => {
                // Where the word first is a whole one in the name.
                let shift = word_runs(name).get(word).map_or(0, |r| r[0].start);
                at.iter()
                    .filter_map(|r| {
                        let start = r.start.checked_sub(shift)?;
                        let found = start..start + name.len();
                        (src.get(found.clone()) == Some(name)).then_some(found)
                    })
                    .collect()
            }
            None if name.is_empty() => Vec::new(),
            None => src
                .match_indices(name)
                .map(|(i, _)| i..i + name.len())
                .collect(),
        };
        let free = |r: &Range<usize>| {
            let i = text.partition_point(|t| t.start <= r.start);
            i.checked_sub(1).is_some_and(|i| r.start < text[i].end)
        };
        // The spans are in order and do not overlap: the one that can hold `r` starts last
        // at or before it.
        let within = |r: &Range<usize>, class| {
            let i = self.spans.partition_point(|(s, _)| s.start <= r.start);
            let (s, c) = self.spans.get(i.checked_sub(1)?)?;
            (*c == class && r.end <= s.end).then(|| s.clone())
        };
        found
            .into_iter()
            .filter(|r| {
                let line_start = src[..r.start].rfind('\n').map_or(0, |i| i + 1);
                !joins(src[..r.start].chars().next_back())
                    && !joins(src[r.end..].chars().next())
                    && !free(r)
                    && within(r, Class::Comment).is_none()
                    && !self.in_label(&src[line_start..r.start])
                    && within(r, Class::String).is_none_or(|s| {
                        let list = src[line_start..].trim_start().starts_with("cssClass ");
                        let text = src[s].trim_matches(['"', '\'']);
                        text == name || (list && text.split(',').any(|t| t.trim() == name))
                    })
            })
            .collect()
    }

    /// Whether a line that starts with `before` is in label text: in DOT, inside `[...]`, where
    /// `{` opens a block and `:` a port; in an ER diagram, where `{` and `}` are cardinalities
    /// (`||--o{`), as [`in_label`] reads the rest; in a flowchart, also inside an edge's
    /// `|label|`; elsewhere as [`in_label`] reads it.
    fn in_label(&self, before: &str) -> bool {
        match self.kind() {
            k if k.lang() == Lang::Dot => before.matches('[').count() > before.matches(']').count(),
            Kind::Er => in_label(&before.replace(['{', '}'], "")),
            k if vocab::takes_direction(k) => {
                in_label(before) || before.matches('|').count() % 2 == 1
            }
            _ => in_label(before),
        }
    }

    /// The name whose mention holds `offset`: one named by the word there first.
    fn name_at(&self, offset: usize) -> Option<Name> {
        let word = word_range(self.src, offset).map(|r| &self.src[r]);
        let names = self.names();
        let holds = |n: &Name| n.mentions.iter().any(|r| touches(self.src, r, offset));
        let pos = names
            .iter()
            .position(|n| Some(n.id.as_str()) == word && holds(n))
            .or_else(|| names.iter().position(holds))?;
        names.into_iter().nth(pos)
    }
}

/// The items gathered for one replaced range, those starting with its text.
struct Items<'a> {
    typed: &'a str,
    replace: Range<usize>,
    out: Vec<Completion>,
}

impl<'a> Items<'a> {
    fn new(src: &'a str, replace: Range<usize>) -> Self {
        Items {
            typed: &src[replace.clone()],
            replace,
            out: Vec::new(),
        }
    }

    fn add(&mut self, label: impl Into<String>, kind: CompletionKind, detail: Option<String>) {
        let label = label.into();
        let fits = label
            .get(..self.typed.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(self.typed));
        if fits && !self.out.iter().any(|c| c.label == label) {
            self.out.push(Completion {
                label,
                kind,
                detail,
                replace: self.replace.clone(),
            });
        }
    }

    /// The names the diagram defines, but not the word being typed, which the diagram reads as a
    /// name of its own.
    fn names(&mut self, doc: &Doc) {
        for n in doc.names() {
            if n.id != self.typed && n.is_written(doc.src) {
                let detail = if n.label.is_empty() || n.label == n.id {
                    n.kind.name().to_owned()
                } else {
                    format!("{}: {}", n.kind.name(), n.label.replace('\n', " "))
                };
                self.add(n.id, CompletionKind::Name, Some(detail));
            }
        }
    }

    fn colors(&mut self) {
        for (name, rgb) in crate::dot::x11::X11 {
            self.add(*name, CompletionKind::Color, Some(format!("#{rgb:06x}")));
        }
    }

    fn colors_with(&mut self, sigil: char) {
        for (name, rgb) in crate::dot::x11::X11 {
            self.add(
                format!("{sigil}{name}"),
                CompletionKind::Color,
                Some(format!("#{rgb:06x}")),
            );
        }
    }
}

/// Whether the line at `line_start` is the first statement: only blank lines, comments, a
/// directive, and front matter come before it.
fn first_statement(src: &str, line_start: usize) -> bool {
    let mut front = false;
    for (i, line) in src[..line_start].lines().enumerate() {
        let t = line.trim();
        if t == "---" && (i == 0 || front) {
            front = !front;
        } else if !(front
            || t.is_empty()
            || t.starts_with("%%")
            || t.starts_with("//")
            || t.starts_with('#')
            || t.starts_with('\''))
        {
            return false;
        }
    }
    !front
}

/// Whether a line that starts with `before` is in label text: after a `:` (other than `:::`) or
/// inside an open bracket.
fn in_label(before: &str) -> bool {
    let mut depth = 0i32;
    for c in before.chars() {
        match c {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth -= 1,
            _ => {}
        }
    }
    depth > 0 || before.replace(":::", "").contains(':')
}

/// Leaves out the mentions inside one of a longer name (`a` in `a-b`), and those that overlap the
/// one before them.
fn apart(names: &mut [Name]) {
    let mut long: Vec<Range<usize>> = names
        .iter()
        .filter(|n| !n.id.chars().all(|c| joins(Some(c))))
        .flat_map(|n| n.mentions.iter().filter(|r| r.len() == n.id.len()).cloned())
        .collect();
    long.sort_by_key(|r| (r.start, r.end));
    // The furthest end of the ranges up to each.
    let ends: Vec<usize> = long
        .iter()
        .scan(0, |end, r| {
            *end = r.end.max(*end);
            Some(*end)
        })
        .collect();
    let end_before = |i: usize| i.checked_sub(1).map_or(0, |i| ends[i]);
    for n in names {
        let inside = |r: &Range<usize>| {
            end_before(long.partition_point(|l| l.start < r.start)) >= r.end
                || end_before(long.partition_point(|l| l.start <= r.start)) > r.end
        };
        let mut kept: Vec<Range<usize>> = Vec::new();
        for r in n.mentions.iter().filter(|r| !inside(r)) {
            if kept.last().is_none_or(|last| last.end <= r.start) {
                kept.push(r.clone());
            }
        }
        if !kept.is_empty() {
            n.mentions = kept;
        }
    }
}

/// Whether `offset` is in or beside the mention `r`, or beside the quotes around it.
fn touches(src: &str, r: &Range<usize>, offset: usize) -> bool {
    let quoted = src[..r.start].ends_with('"') && src[r.end..].starts_with('"');
    let by = usize::from(quoted);
    r.start - by <= offset && offset <= r.end + by
}

/// Whether `c` is part of a word, so a name beside it is not a whole one.
fn joins(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// `s` without quotes, its trailing whitespace trimmed.
fn unquoted(s: &str) -> String {
    s.replace(['"', '\''], "").trim_end().to_owned()
}

/// `offset` within `src`, at the start of a character.
fn floor(src: &str, offset: usize) -> usize {
    let mut o = offset.min(src.len());
    while !src.is_char_boundary(o) {
        o -= 1;
    }
    o
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// Where the word ending at `offset` starts; a word does not start with `-`.
fn word_start(src: &str, offset: usize) -> usize {
    let mut start = offset;
    for (i, c) in src[..offset].char_indices().rev() {
        if !is_word(c) {
            break;
        }
        start = i;
    }
    while src[start..offset].starts_with('-') {
        start += 1;
    }
    start
}

/// The word around `offset`, without leading or trailing `-`.
fn word_range(src: &str, offset: usize) -> Option<Range<usize>> {
    let start = word_start(src, offset);
    let mut end = offset;
    for (i, c) in src[offset..].char_indices() {
        if !is_word(c) {
            break;
        }
        end = offset + i + c.len_utf8();
    }
    while end > start && src[start..end].ends_with('-') {
        end -= 1;
    }
    (start < end).then_some(start..end)
}

/// Where the ASCII letters ending at `offset` start.
fn letters_start(src: &str, offset: usize) -> usize {
    offset
        - src[..offset]
            .bytes()
            .rev()
            .take_while(u8::is_ascii_alphabetic)
            .count()
}

/// Where the ASCII letters starting at `offset` end.
fn letters_end(src: &str, offset: usize) -> usize {
    offset
        + src[offset..]
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count()
}
