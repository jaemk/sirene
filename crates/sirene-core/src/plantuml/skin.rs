//! `skinparam` and `<style>` (PSKIN-*): a subset of PlantUML's appearance settings read from a
//! document and mapped onto the theme variables (the whole diagram) and the styles of the
//! elements of one kind (graph models).

use std::cell::RefCell;
use std::collections::HashMap;

use rowan::{TextRange, TextSize};

use super::Kind;
use super::description::ELEMENTS;
use crate::diagnostic::Diagnostic;
use crate::diagram::Diagram;
use crate::flowchart::{Flowchart, Shape, Style};

/// One setting as written: its key (the element name and the property, lowercase, with no
/// separators) and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Param {
    pub key: String,
    pub value: String,
    pub range: TextRange,
}

/// The properties a key ends with, longest first where one ends another.
const PROPERTIES: [&str; 12] = [
    "backgroundcolor",
    "bordercolor",
    "fontcolor",
    "fontsize",
    "fontname",
    "fontstyle",
    "arrowcolor",
    "roundcorner",
    "borderthickness",
    "shadowing",
    "linestyle",
    "linecolor",
];

/// The `actorStyle` values the use case lowering draws (PDSC-2).
const ACTOR_STYLES: [&str; 4] = ["awesome", "hollow", "default", "stickman"];

/// What the settings of a document do.
#[derive(Debug, Default)]
pub(crate) struct Skin {
    /// Mermaid theme variables, in the order set.
    pub theme: Vec<(String, String)>,
    /// `(element keyword, CSS property, value)`.
    elements: Vec<(String, &'static str, String)>,
    pub diagnostics: Vec<Diagnostic>,
}

thread_local! {
    /// The elements the lowering in progress declared, by id and whether a container, with their
    /// keyword.
    static TAGS: RefCell<HashMap<(bool, String), String>> = RefCell::new(HashMap::new());
}

/// Starts a lowering with no elements declared.
pub(crate) fn reset() {
    TAGS.with_borrow_mut(HashMap::clear);
}

/// Records that the element or container `id` was declared with `keyword`.
pub(crate) fn tag(keyword: &str, id: &str, container: bool) {
    TAGS.with_borrow_mut(|t| {
        t.insert((container, id.to_owned()), keyword.to_ascii_lowercase());
    });
}

fn take_tags() -> HashMap<(bool, String), String> {
    TAGS.with_borrow_mut(std::mem::take)
}

/// The longest element part of a key kept from nested blocks, in bytes. Real keys are a few
/// dozen; the bound keeps deep nesting from making each key (and its warning) as long as the
/// nesting.
const MAX_PREFIX: usize = 128;

/// The element part of the keys in nested blocks: the block names joined, held to
/// [`MAX_PREFIX`].
#[derive(Default)]
struct Prefix {
    text: String,
    ends: Vec<usize>,
}

impl Prefix {
    fn push(&mut self, name: &str) {
        self.ends.push(self.text.len());
        let mut n = MAX_PREFIX.saturating_sub(self.text.len()).min(name.len());
        while !name.is_char_boundary(n) {
            n -= 1;
        }
        self.text.push_str(&name[..n]);
    }

    fn pop(&mut self) {
        if let Some(end) = self.ends.pop() {
            self.text.truncate(end);
        }
    }

    fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }
}

fn range(start: usize, len: usize) -> TextRange {
    let size = |n: usize| TextSize::new(u32::try_from(n).unwrap_or(u32::MAX));
    TextRange::at(size(start), size(len))
}

/// The `skinparam` and `<style>` settings of `text`, in source order.
#[cfg(test)]
pub(crate) fn read(text: &str) -> Vec<Param> {
    read_in(text, None)
}

/// [`read`], where in a data document (`Some(yaml)`: JSON or YAML) a setting is a line
/// [`is_statement`] accepts, and no block is skipped.
pub(crate) fn read_in(text: &str, data: Option<bool>) -> Vec<Param> {
    let mut params = Vec::new();
    let mut at = 0;
    let lines: Vec<(usize, &str)> = text
        .split_inclusive('\n')
        .map(|l| {
            let start = at;
            at += l.len();
            (start, l.trim_end_matches(['\n', '\r']))
        })
        .collect();
    let blocks = (data.is_none()).then(|| Blocks::new(&lines));
    let mut i = 0;
    while i < lines.len() {
        let (offset, raw) = lines[i];
        i += 1;
        let t = raw.trim();
        let lower = t.to_ascii_lowercase();
        // The body of a note, legend, header, footer, title, or ref block is text.
        if let Some(end) = blocks.as_ref().and_then(|b| b.end(i - 1)) {
            i = end + 1;
            continue;
        }
        let setting = match data {
            Some(yaml) => is_statement(raw, yaml),
            None => rest_starts_blank(&lower, "skinparam") && !is_message(&lower),
        };
        if setting {
            let lead = raw.len() - raw.trim_start().len();
            let body = &t["skinparam".len()..];
            let rest = body.trim_start();
            let at = offset + lead + "skinparam".len() + (body.len() - rest.len());
            if let Some(prefix) = rest.trim_end().strip_suffix('{') {
                let mut stack = Prefix::default();
                stack.push(&compact(prefix));
                while i < lines.len() && !stack.is_empty() {
                    let (o, full) = lines[i];
                    i += 1;
                    let l = full.trim();
                    let lead = full.len() - full.trim_start().len();
                    if l.starts_with('}') {
                        stack.pop();
                    } else if let Some(name) = l.strip_suffix('{') {
                        stack.push(&compact(name));
                    } else if !l.is_empty() && !l.starts_with('\'') {
                        let (key, value) = split_pair(l);
                        params.push(Param {
                            key: format!("{}{}", stack.text, compact(key)),
                            value: value.to_owned(),
                            range: range(o + lead, key.len()),
                        });
                    }
                }
            } else if !rest.is_empty() {
                let (key, value) = split_pair(rest);
                params.push(Param {
                    key: compact(key),
                    value: value.to_owned(),
                    range: range(at, key.len()),
                });
            }
        } else if lower.starts_with("<style>") {
            let mut body = String::new();
            let mut starts = Vec::new();
            let mut closed = lower.contains("</style>");
            let first = &raw[raw.to_ascii_lowercase().find("<style>").unwrap_or(0) + 7..];
            let base = offset + (raw.len() - first.len());
            push_style_line(first, base, &mut body, &mut starts);
            while !closed && i < lines.len() {
                let (o, l) = lines[i];
                i += 1;
                closed = l.to_ascii_lowercase().contains("</style>");
                push_style_line(l, o, &mut body, &mut starts);
            }
            style_params(&body, &starts, closed, &mut params);
        }
    }
    params
}

/// The text blocks of a document. An opener runs to the next closer of its kind, its body
/// text whatever it says; an opener with no closer after it is not a block. A line in the
/// `{` body of a class-like declaration is a member (a field named `title`), never an opener.
struct Blocks {
    /// The kind each line opens, if any.
    opens: Vec<Option<usize>>,
    /// Per kind, for each line, the index of the next closer after it.
    next_closer: Vec<Vec<usize>>,
}

/// The block kinds, by their closers (spaces removed).
const KIND_CLOSERS: [&[&str]; 6] = [
    &["endnote", "endhnote", "endrnote"],
    &["endref"],
    &["endlegend"],
    &["endheader"],
    &["endfooter"],
    &["endtitle"],
];

impl Blocks {
    fn new(lines: &[(usize, &str)]) -> Self {
        let n = lines.len();
        let mut opens = Vec::with_capacity(n);
        let mut closes = Vec::with_capacity(n);
        // The depth of `{` bodies of class-like declarations, whose lines are members.
        let mut members = 0usize;
        for (_, l) in lines {
            let lower = l.trim().to_ascii_lowercase();
            if members > 0 {
                if lower.ends_with('{') {
                    members += 1;
                } else if lower.starts_with('}') {
                    members -= 1;
                }
                opens.push(None);
            } else {
                let first = lower.split_whitespace().next().unwrap_or("");
                let first = if first == "abstract" {
                    lower.split_whitespace().nth(1).unwrap_or("class")
                } else {
                    first
                };
                if lower.ends_with('{') && super::class::KINDS.iter().any(|(kw, _)| *kw == first) {
                    members = 1;
                }
                opens.push(block_opener(&lower));
            }
            let compact: String = lower.split_whitespace().collect();
            closes.push(
                KIND_CLOSERS
                    .iter()
                    .position(|c| c.contains(&compact.as_str())),
            );
        }
        let mut next_closer = vec![vec![usize::MAX; n]; KIND_CLOSERS.len()];
        let mut closer = [usize::MAX; KIND_CLOSERS.len()];
        for i in (0..n).rev() {
            for k in 0..KIND_CLOSERS.len() {
                next_closer[k][i] = closer[k];
            }
            if let Some(k) = closes[i] {
                closer[k] = i;
            }
        }
        Self { opens, next_closer }
    }

    /// The closing line of the block line `i` opens, if it opens one.
    fn end(&self, i: usize) -> Option<usize> {
        let k = self.opens[i]?;
        let close = self.next_closer[k][i];
        (close != usize::MAX).then_some(close)
    }
}

const POSITIONS: &[&str] = &["left", "right", "center", "top", "bottom"];

/// The kind (an index of [`KIND_CLOSERS`]) of the block a trimmed lowercase line opens, if it
/// opens one:
/// - `note`, `hnote`, or `rnote` (after `/` or `floating`), a position word, and no `:` label;
/// - `legend`, `header`, `footer`, or `title`, with at most position words around it;
/// - `ref over ...` with no `:` label.
fn block_opener(lower: &str) -> Option<usize> {
    let mut words = lower.split_whitespace().peekable();
    while words.peek().is_some_and(|w| matches!(*w, "/" | "floating")) {
        words.next();
    }
    let all: Vec<&str> = words.collect();
    let first = *all.first()?;
    if matches!(first, "note" | "hnote" | "rnote") {
        let pos = *all.get(1)?;
        let placed = matches!(
            pos,
            "left" | "right" | "top" | "bottom" | "over" | "across" | "as" | "on"
        );
        return (placed && !has_label(lower)).then_some(0);
    }
    if first == "ref" {
        return (all.get(1) == Some(&"over") && !has_label(lower)).then_some(1);
    }
    let rest: Vec<&str> = all.into_iter().filter(|w| !POSITIONS.contains(w)).collect();
    match rest.as_slice() {
        ["legend"] => Some(2),
        ["header"] => Some(3),
        ["footer"] => Some(4),
        ["title"] => Some(5),
        _ => None,
    }
}

/// Whether a lowercase line starting with `skinparam` names something called `skinparam`
/// rather than setting one: a message or relation (`skinparam -> B`, `skinparam ..|> B`,
/// `skinparam -[#red]> B`) or a class field (`skinparam : String`).
fn is_message(lower: &str) -> bool {
    lower.split_whitespace().nth(1).is_some_and(|w| {
        w == ":"
            || w.starts_with(['-', '.', '<', '|', '*'])
            || ["->", "<-", "--", ".."].iter().any(|a| w.contains(a))
    })
}

/// Whether `line` is a `skinparam` statement in a JSON or YAML document. In YAML it is at the
/// start of the line and is no key (`skinparam x: 1`, `skinparam-mode: on`): no `: ` and no
/// trailing `:`, so URLs in values still read. In JSON indentation does not matter.
pub(crate) fn is_statement(line: &str, yaml: bool) -> bool {
    let line = if yaml { line } else { line.trim_start() };
    let lower = line.trim_end().to_ascii_lowercase();
    if !rest_starts_blank(&lower, "skinparam") {
        return false;
    }
    !yaml || (!lower.contains(": ") && !lower.ends_with(':'))
}

/// Whether a line has a `:` label: a `:` outside quotes and `[[...]]` links that is not part
/// of `::`.
fn has_label(line: &str) -> bool {
    let b = line.as_bytes();
    let mut quoted = false;
    let mut link = 0usize;
    for (i, &c) in b.iter().enumerate() {
        match c {
            b'"' if link == 0 => quoted = !quoted,
            b'[' if !quoted && b.get(i + 1) == Some(&b'[') => link += 1,
            b']' if !quoted && link > 0 && b.get(i + 1) == Some(&b']') => link -= 1,
            b':' if !quoted && link == 0 => {
                let double = b.get(i + 1) == Some(&b':') || (i > 0 && b[i - 1] == b':');
                if !double {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn rest_starts_blank(lower: &str, word: &str) -> bool {
    lower
        .strip_prefix(word)
        .is_some_and(|r| r.starts_with(char::is_whitespace))
}

/// A key or selector as compared: lowercase, with no spaces or underscores.
fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn split_pair(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.find(char::is_whitespace) {
        Some(n) => (&s[..n], s[n..].trim()),
        None => (s, ""),
    }
}

/// Adds a line of a `<style>` block to `body`, up to `</style>`, noting where each byte came
/// from in `starts` as `(body offset, source offset)`.
fn push_style_line(line: &str, source: usize, body: &mut String, starts: &mut Vec<(usize, usize)>) {
    let end = line
        .to_ascii_lowercase()
        .find("</style>")
        .unwrap_or(line.len());
    starts.push((body.len(), source));
    body.push_str(&line[..end]);
    body.push('\n');
}

/// The settings of a `<style>` body: selectors with `{ Property value }` blocks, nested.
fn style_params(body: &str, starts: &[(usize, usize)], closed: bool, out: &mut Vec<Param>) {
    let source_of = |at: usize| {
        let i = starts.partition_point(|(b, _)| *b <= at).saturating_sub(1);
        starts.get(i).map_or(0, |(b, s)| s + (at - b))
    };
    let mut stack = Prefix::default();
    let mut pending = String::new();
    let mut pending_at = 0;
    let mut statement_start = 0;
    // A line's statement and its offset, until the next statement says what it is: a
    // selector whose `{` is on a later line, or a property.
    let mut selector = (String::new(), 0usize);
    let mut comment = false;
    let mut prev = '\0';
    for (i, ch) in body.char_indices() {
        // `/* ... */` comments are skipped.
        if comment {
            if prev == '*' && ch == '/' {
                comment = false;
                prev = '\0';
            } else {
                prev = ch;
            }
            continue;
        }
        if ch == '*' && pending.ends_with('/') {
            pending.pop();
            comment = true;
            prev = '\0';
            continue;
        }
        match ch {
            '{' => {
                if pending.trim().is_empty() {
                    pending = std::mem::take(&mut selector).0;
                } else {
                    let (s, at) = std::mem::take(&mut selector);
                    flush(&s, at, &stack, &source_of, out);
                }
                let name = compact(pending.trim());
                // `sequenceDiagram`, `root`, and `document` select no element.
                let name =
                    if name.ends_with("diagram") || ["root", "document"].contains(&name.as_str()) {
                        String::new()
                    } else {
                        name
                    };
                stack.push(&name);
                pending.clear();
                statement_start = i + 1;
            }
            '}' => {
                let (s, at) = std::mem::take(&mut selector);
                flush(&s, at, &stack, &source_of, out);
                flush(&pending, pending_at, &stack, &source_of, out);
                stack.pop();
                pending.clear();
                statement_start = i + 1;
            }
            ';' | '\n' => {
                // A line's statement waits: a `{` on a later line makes it a selector,
                // anything else a property. A blank line keeps it waiting.
                if ch == '\n' && pending.trim().is_empty() {
                    pending.clear();
                    statement_start = i + 1;
                    continue;
                }
                let (s, at) = std::mem::take(&mut selector);
                flush(&s, at, &stack, &source_of, out);
                if ch == '\n' {
                    selector = (std::mem::take(&mut pending), pending_at);
                } else {
                    flush(&pending, pending_at, &stack, &source_of, out);
                }
                pending.clear();
                statement_start = i + 1;
            }
            c => {
                if pending.is_empty() {
                    pending_at = statement_start.max(i);
                }
                pending.push(c);
            }
        }
    }
    // An unclosed block before `</style>` keeps its last property. With no `</style>` the
    // body ran to the end of the document, and its last line is the diagram's.
    if closed && !comment {
        flush(&selector.0, selector.1, &stack, &source_of, out);
        flush(&pending, pending_at, &stack, &source_of, out);
    }
}

fn flush(
    pending: &str,
    at: usize,
    stack: &Prefix,
    source_of: &impl Fn(usize) -> usize,
    out: &mut Vec<Param>,
) {
    let t = pending.trim();
    if t.is_empty() || stack.is_empty() {
        return;
    }
    let (key, value) = split_pair(t);
    let prop = match compact(key).as_str() {
        "linecolor" => "bordercolor".to_owned(),
        "linethickness" => "borderthickness".to_owned(),
        other => other.to_owned(),
    };
    let lead = pending.len() - pending.trim_start().len();
    out.push(Param {
        key: format!("{}{prop}", stack.text),
        value: value.to_owned(),
        range: range(source_of(at + lead), key.len()),
    });
}

/// A PlantUML color as a CSS one: `#red`, `Red`, `#FF0000`, or a gradient (its first color).
fn color(value: &str) -> Option<String> {
    let first = value
        .trim()
        .split(['|', '/', '\\', '-'])
        .next()
        .unwrap_or("")
        .trim_start_matches('#');
    if first.is_empty() {
        return None;
    }
    let hex = first.bytes().all(|b| b.is_ascii_hexdigit()) && matches!(first.len(), 3 | 4 | 6 | 8);
    let css = if hex {
        format!("#{first}")
    } else {
        first.to_ascii_lowercase()
    };
    crate::scene::parse_color(&css).map(|_| css)
}

/// The CSS value of the element setting `value` for the property `css`: a color, a width in
/// pixels, or a dash pattern.
fn element_value(css: &str, value: &str) -> Option<String> {
    match css {
        "stroke-width" | "border-radius" => value
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|n| (0.0..=32.0).contains(n))
            .map(|n| format!("{n}px")),
        "stroke-dasharray" => dash(value),
        _ => color(value),
    }
}

/// A `lineStyle` as a dash pattern: `dashed`, `dotted`, `solid`, or `dash-gap` (`8-3`, `8;3`,
/// `8,3`) in pixels.
fn dash(value: &str) -> Option<String> {
    let v = value.trim().to_ascii_lowercase();
    match v.as_str() {
        "dashed" => return Some("5 5".to_owned()),
        "dotted" => return Some("2 3".to_owned()),
        "solid" => return Some("none".to_owned()),
        _ => {}
    }
    if v.starts_with('-') {
        return None;
    }
    let lengths: Vec<f32> = v
        .split(['-', ';', ',', ' '])
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<f32>().ok().filter(|n| (0.0..=64.0).contains(n)))
        .collect::<Option<_>>()?;
    match lengths[..] {
        [d] => Some(format!("{d} {d}")),
        [d, g] => Some(format!("{d} {g}")),
        _ => None,
    }
}

fn is_element(word: &str) -> bool {
    ELEMENTS.iter().any(|(k, _)| *k == word)
        || ["class", "state", "activity", "note", "interface", "enum"].contains(&word)
}

/// The theme variables and element styles `params` set in a diagram of `kind`.
pub(crate) fn resolve(params: &[Param], kind: Kind) -> Skin {
    let mut skin = Skin::default();
    for p in params {
        let prop = PROPERTIES.iter().find(|q| p.key.ends_with(**q));
        let Some(&prop) = prop else {
            // Use case diagrams draw `actorStyle` in their lowering.
            if p.key == "actorstyle" && kind == Kind::Description {
                let value = p.value.trim().to_ascii_lowercase();
                if !ACTOR_STYLES.contains(&value.as_str()) {
                    skin.bad_value(p);
                }
            } else {
                skin.unsupported(p);
            }
            continue;
        };
        let element = &p.key[..p.key.len() - prop.len()];
        match effect(element, prop, kind) {
            Some(Target::Theme(vars)) => {
                let value = match prop {
                    "fontsize" => p
                        .value
                        .trim()
                        .parse::<f32>()
                        .ok()
                        .filter(|n| (1.0..=200.0).contains(n))
                        .map(|n| format!("{n}px")),
                    _ => color(&p.value),
                };
                match value {
                    Some(v) => skin
                        .theme
                        .extend(vars.iter().map(|k| ((*k).to_owned(), v.clone()))),
                    None => skin.bad_value(p),
                }
            }
            Some(Target::Element(keyword, css)) => match element_value(css, &p.value) {
                Some(v) => skin.elements.push((keyword.to_owned(), css, v)),
                None => skin.bad_value(p),
            },
            // Shadows are never drawn.
            None if prop == "shadowing" && off(&p.value) => {}
            None => skin.unsupported(p),
        }
    }
    skin
}

/// Whether a setting's value turns it off.
fn off(value: &str) -> bool {
    let v = value.trim().trim_end_matches(';').trim_end();
    v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("no") || v.parse() == Ok(0.0)
}

enum Target {
    Theme(&'static [&'static str]),
    Element(String, &'static str),
}

/// The settings that have an effect in some kind, an element's name then a property, in
/// PlantUML's CamelCase (keys are read without regard to case), for completion (LSP-2).
pub(crate) fn settings() -> Vec<String> {
    const NAMES: [(&str, &str); 12] = [
        ("backgroundcolor", "BackgroundColor"),
        ("bordercolor", "BorderColor"),
        ("fontcolor", "FontColor"),
        ("fontsize", "FontSize"),
        ("fontname", "FontName"),
        ("fontstyle", "FontStyle"),
        ("arrowcolor", "ArrowColor"),
        ("roundcorner", "RoundCorner"),
        ("borderthickness", "BorderThickness"),
        ("shadowing", "Shadowing"),
        ("linestyle", "LineStyle"),
        ("linecolor", "LineColor"),
    ];
    let mut elements = vec!["", "participant", "actor"];
    elements.extend(ELEMENTS.iter().map(|(k, _)| *k));
    elements.extend(super::class::KINDS.iter().map(|(k, _)| *k));
    elements.extend(["note", "package", "state", "activity"]);
    let kinds = [
        Kind::Sequence,
        Kind::Description,
        Kind::Class,
        Kind::State,
        Kind::Activity,
    ];
    let mut out: Vec<String> = Vec::new();
    for element in elements {
        for (prop, name) in NAMES {
            // Every key ending in `arrowcolor` sets the one arrow color.
            if prop == "arrowcolor" && !element.is_empty() {
                continue;
            }
            if kinds.iter().any(|&k| effect(element, prop, k).is_some()) {
                let mut head = element.chars();
                let key = match head.next() {
                    Some(c) => format!("{}{}{name}", c.to_ascii_uppercase(), head.as_str()),
                    None => name.to_owned(),
                };
                if !out.contains(&key) {
                    out.push(key);
                }
            }
        }
    }
    out
}

/// Where a setting of `element` and `prop` goes in a diagram of `kind`.
fn effect(element: &str, prop: &str, kind: Kind) -> Option<Target> {
    if prop == "arrowcolor" || (element == "arrow" && prop == "bordercolor") {
        return Some(Target::Theme(&["lineColor"]));
    }
    let css = match prop {
        "backgroundcolor" => "fill",
        "bordercolor" => "stroke",
        "fontcolor" => "color",
        "fontsize" if element.is_empty() => return Some(Target::Theme(&["fontSize"])),
        "borderthickness" if !element.is_empty() && kind != Kind::Sequence => "stroke-width",
        "linestyle" if !element.is_empty() && kind != Kind::Sequence => "stroke-dasharray",
        "roundcorner" if !element.is_empty() && kind != Kind::Sequence => "border-radius",
        _ => return None,
    };
    if element.is_empty() {
        return Some(Target::Theme(match prop {
            "backgroundcolor" => &["background"],
            "bordercolor" => &["nodeBorder"],
            _ => &["nodeTextColor"],
        }));
    }
    if kind == Kind::Sequence {
        let family = [
            "participant",
            "sequenceparticipant",
            "actor",
            "sequenceactor",
        ];
        return family
            .contains(&element)
            .then_some(Target::Theme(match prop {
                "backgroundcolor" => &["mainBkg"],
                "bordercolor" => &["nodeBorder"],
                _ => &["nodeTextColor"],
            }));
    }
    // The elements each kind draws; a setting for another is a warning.
    let drawn = match kind {
        Kind::Description => is_element(element),
        Kind::Class => {
            element == "note"
                || element == "package"
                || super::class::KINDS.iter().any(|(k, _)| *k == element)
        }
        Kind::State => matches!(element, "state" | "note"),
        Kind::Activity => matches!(element, "activity" | "note"),
        _ => false,
    };
    drawn.then(|| Target::Element(element.to_owned(), css))
}

impl Skin {
    fn unsupported(&mut self, p: &Param) {
        self.diagnostics.push(Diagnostic::warning(
            p.range,
            format!("`{}` is not drawn; ignoring it", p.key),
        ));
    }

    fn bad_value(&mut self, p: &Param) {
        self.diagnostics.push(Diagnostic::warning(
            p.range,
            format!("`{}` is not a value sirene reads; ignoring it", p.value),
        ));
    }

    /// Styles the elements `self` names in `diagram` and clears the declared elements.
    pub fn apply(&self, diagram: &mut Diagram, kind: Kind) {
        let tags = take_tags();
        if self.elements.is_empty() {
            return;
        }
        if let Diagram::Graph(chart) = diagram {
            self.style_graph(chart, kind, &tags);
        }
    }

    fn style_graph(
        &self,
        chart: &mut Flowchart,
        kind: Kind,
        tags: &HashMap<(bool, String), String>,
    ) {
        let styles = |keyword: &str| -> Vec<Style> {
            self.elements
                .iter()
                .filter(|(k, _, _)| k == keyword)
                .map(|(_, property, value)| Style {
                    property: (*property).to_owned(),
                    value: value.clone(),
                })
                .collect()
        };
        for n in &mut chart.nodes {
            // Start and end circles, choices, and fork bars are not actions or states.
            let pseudo = matches!(
                n.shape,
                Shape::Circle
                    | Shape::SmallCircle
                    | Shape::FramedCircle
                    | Shape::Diamond
                    | Shape::Fork
            );
            let keyword = if n.shape == Shape::Note {
                Some("note".to_owned())
            } else {
                match kind {
                    Kind::Description => tags.get(&(false, n.id.clone())).cloned(),
                    Kind::Class => Some(
                        tags.get(&(false, n.id.clone()))
                            .cloned()
                            .unwrap_or_else(|| "class".to_owned()),
                    ),
                    Kind::State if !pseudo => Some("state".to_owned()),
                    Kind::Activity if !pseudo => Some("activity".to_owned()),
                    _ => None,
                }
            };
            if let Some(k) = keyword {
                // Ahead of the element's own `#color`, which wins.
                n.styles.splice(0..0, styles(&k));
            }
        }
        for n in &mut chart.notes {
            n.styles.splice(0..0, styles("note"));
        }
        for s in &mut chart.subgraphs {
            let keyword = match kind {
                Kind::Description => tags.get(&(true, s.id.clone())).cloned(),
                Kind::Class => Some("package".to_owned()),
                _ => None,
            };
            if let Some(k) = keyword {
                s.styles.splice(0..0, styles(&k));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(src: &str) -> Vec<(String, String)> {
        read(src).into_iter().map(|p| (p.key, p.value)).collect()
    }

    fn p(k: &str, v: &str) -> (String, String) {
        (k.to_owned(), v.to_owned())
    }

    #[test]
    fn deep_nesting_keeps_keys_short() {
        let n = 2000;
        let deep = |open: &str, close: &str| {
            format!(
                "{open}{}{}{}{close}",
                "xy {\n".repeat(n),
                "k v\n".repeat(n),
                "}\n".repeat(n)
            )
        };
        for src in [
            deep("skinparam a {\n", "}\n"),
            deep("<style>\n", "</style>\n"),
        ] {
            let params = read(&src);
            assert_eq!(params.len(), n);
            assert!(
                params.iter().all(|p| p.key.len() <= MAX_PREFIX + 1),
                "{src:.40}"
            );
        }
        // Shallow keys are whole.
        let src =
            "<style>\nsequenceDiagram {\n participant {\n  BackgroundColor red\n }\n}\n</style>\n";
        assert_eq!(pairs(src), [p("participantbackgroundcolor", "red")]);
    }

    #[test]
    fn reads_a_line_a_block_and_a_nested_block() {
        assert_eq!(
            pairs("skinparam backgroundColor #EEE\nSkinParam Rectangle_BorderColor red\n"),
            [
                p("backgroundcolor", "#EEE"),
                p("rectanglebordercolor", "red")
            ]
        );
        assert_eq!(
            pairs("skinparam rectangle {\n  BackgroundColor red\n  FontColor white\n}\nx\n"),
            [
                p("rectanglebackgroundcolor", "red"),
                p("rectanglefontcolor", "white")
            ]
        );
        assert_eq!(
            pairs("skinparam {\n a {\n  BackgroundColor red\n }\n BorderColor blue\n}\n"),
            [p("abackgroundcolor", "red"), p("bordercolor", "blue")]
        );
    }

    #[test]
    fn reads_style_blocks() {
        let src = "<style>\nrectangle {\n  BackgroundColor red\n  LineColor blue; FontSize 14\n}\n\
                   root { FontColor white }\n</style>\n";
        assert_eq!(
            pairs(src),
            [
                p("rectanglebackgroundcolor", "red"),
                p("rectanglebordercolor", "blue"),
                p("rectanglefontsize", "14"),
                p("fontcolor", "white"),
            ]
        );
        let nested = "<style>\nclassDiagram {\n class {\n BackgroundColor red\n }\n}\n</style>\n";
        assert_eq!(pairs(nested), [p("classbackgroundcolor", "red")]);
    }

    #[test]
    fn unclosed_style_block_and_many_openers() {
        let keys: Vec<String> = read("<style>\nrectangle {\n BackgroundColor red\n</style>\n")
            .into_iter()
            .map(|p| p.key)
            .collect();
        assert_eq!(keys, ["rectanglebackgroundcolor"]);
        // With no `</style>`, the last line is not read as a property.
        assert_eq!(
            read("<style>\nrectangle {\n BackgroundColor red\nA -> B\n").len(),
            1
        );
        // A body line that reads as an opener of the same kind is text.
        assert!(read("note left\nskinparam a b\nNote on usage\nend note\n").is_empty());
        assert!(read("title\nskinparam a b\nTitle\nend title\n").is_empty());
        // Unclosed openers are found in linear time.
        let src = format!(
            "{}skinparam backgroundColor red\n",
            "note left\n".repeat(50_000)
        );
        let start = cpu_time::ThreadTime::now();
        assert_eq!(read(&src).len(), 1);
        assert!(start.elapsed().as_secs() < 5);
    }

    #[test]
    fn style_selectors_comments_and_closers() {
        let own_line = "<style>\nrectangle\n{\n BackgroundColor red\n}\n</style>\n";
        assert_eq!(pairs(own_line), [p("rectanglebackgroundcolor", "red")]);
        let comment =
            "<style>\nrectangle {\n /* { */\n LineColor blue\n /* FontColor red */\n}\n</style>\n";
        assert_eq!(pairs(comment), [p("rectanglebordercolor", "blue")]);
        let element = "<style>\nelement {\n BackgroundColor red\n}\n</style>\n";
        assert_eq!(pairs(element), [p("elementbackgroundcolor", "red")]);
        let closer = "<style>\nrectangle {\n BackgroundColor red\n}</style>\nx\n";
        assert_eq!(pairs(closer), [p("rectanglebackgroundcolor", "red")]);
    }

    #[test]
    fn param_ranges_slice_to_the_key() {
        let src = "x\nskinparam rectangle {\n  BackgroundColor red\n}\n<style>\n  node {\n    LineColor red\n  }\n</style>\n";
        for param in read(src) {
            let r = param.range;
            let text = &src[usize::from(r.start())..usize::from(r.end())];
            assert!(["BackgroundColor", "LineColor"].contains(&text), "{text}");
        }
    }

    #[test]
    fn colors() {
        assert_eq!(color("#red").as_deref(), Some("red"));
        assert_eq!(color("LightBlue").as_deref(), Some("lightblue"));
        assert_eq!(color("#FF0000").as_deref(), Some("#FF0000"));
        assert_eq!(color("#white/#black").as_deref(), Some("white"));
        assert_eq!(color("#nonsense"), None);
        assert_eq!(color(""), None);
    }

    #[test]
    fn resolves_to_theme_and_elements() {
        let params = read(
            "skinparam backgroundColor #eee\nskinparam ArrowColor red\nskinparam FontSize 20\n\
             skinparam rectangleBackgroundColor pink\nskinparam FontName Arial\n\
             skinparam backgroundColor bogus\nskinparam monochrome true\nskinparam actorStyle awesome\n",
        );
        let skin = resolve(&params, Kind::Description);
        assert_eq!(
            skin.theme,
            [
                p("background", "#eee"),
                p("lineColor", "red"),
                p("fontSize", "20px")
            ]
        );
        assert_eq!(
            skin.elements,
            [("rectangle".to_owned(), "fill", "pink".to_owned())]
        );
        let messages: Vec<_> = skin
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            messages,
            [
                "`fontname` is not drawn; ignoring it",
                "`bogus` is not a value sirene reads; ignoring it",
                "`monochrome` is not drawn; ignoring it",
            ]
        );
    }

    #[test]
    fn border_thickness_and_line_style_style_elements() {
        let params = read(
            "skinparam rectangleBorderThickness 3\nskinparam rectangleLineStyle dashed\n\
             skinparam nodeLineStyle 8-3\nskinparam cloudBorderThickness 99\n\
             skinparam componentLineStyle zigzag\nskinparam BorderThickness 2\n",
        );
        let skin = resolve(&params, Kind::Description);
        assert_eq!(
            skin.elements,
            [
                ("rectangle".to_owned(), "stroke-width", "3px".to_owned()),
                ("rectangle".to_owned(), "stroke-dasharray", "5 5".to_owned()),
                ("node".to_owned(), "stroke-dasharray", "8 3".to_owned()),
            ]
        );
        let messages: Vec<_> = skin
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            messages,
            [
                "`99` is not a value sirene reads; ignoring it",
                "`zigzag` is not a value sirene reads; ignoring it",
                "`borderthickness` is not drawn; ignoring it",
            ]
        );
        // The `<style>` form reads `LineThickness`.
        let params = read("<style>\nrectangle {\n  LineThickness 4\n}\n</style>\n");
        let skin = resolve(&params, Kind::Description);
        assert_eq!(
            skin.elements,
            [("rectangle".to_owned(), "stroke-width", "4px".to_owned())]
        );
    }

    #[test]
    fn round_corner_styles_elements() {
        let params = read(
            "skinparam rectangleRoundCorner 12\nskinparam cloudRoundCorner 99\n\
             skinparam RoundCorner 5\n",
        );
        let skin = resolve(&params, Kind::Description);
        assert_eq!(
            skin.elements,
            [("rectangle".to_owned(), "border-radius", "12px".to_owned())]
        );
        assert_eq!(skin.diagnostics.len(), 2, "{:?}", skin.diagnostics);
        let params = read("<style>\nrectangle {\n  RoundCorner 0\n}\n</style>\n");
        let skin = resolve(&params, Kind::Description);
        assert_eq!(
            skin.elements,
            [("rectangle".to_owned(), "border-radius", "0px".to_owned())]
        );
    }

    #[test]
    fn dash_patterns() {
        assert_eq!(dash("dotted").as_deref(), Some("2 3"));
        assert_eq!(dash("solid").as_deref(), Some("none"));
        assert_eq!(dash("4").as_deref(), Some("4 4"));
        assert_eq!(dash("8;3").as_deref(), Some("8 3"));
        assert_eq!(dash("1-2-3"), None);
        assert_eq!(dash("-5"), None);
        assert_eq!(dash(""), None);
    }

    #[test]
    fn sequence_participants_set_the_node_colors() {
        let params =
            read("skinparam ParticipantBackgroundColor #ddd\nskinparam rectangleBorderColor red\n");
        let skin = resolve(&params, Kind::Sequence);
        assert_eq!(skin.theme, [p("mainBkg", "#ddd")]);
        assert_eq!(skin.diagnostics.len(), 1);
    }

    #[test]
    fn linetype_and_actor_style_outside_use_cases_warn() {
        let messages = |src: &str, kind| -> Vec<String> {
            resolve(&read(src), kind)
                .diagnostics
                .into_iter()
                .map(|d| d.message)
                .collect()
        };
        let lt = "skinparam linetype ortho\nskinparam linetype polyline\n";
        for kind in [Kind::Description, Kind::Class, Kind::Sequence] {
            assert_eq!(
                messages(lt, kind),
                ["`linetype` is not drawn; ignoring it"; 2],
                "{kind:?}"
            );
        }
        let actor = "skinparam actorStyle awesome\n";
        assert!(messages(actor, Kind::Description).is_empty());
        assert_eq!(
            messages(actor, Kind::Sequence),
            ["`actorstyle` is not drawn; ignoring it"]
        );
        assert_eq!(
            messages("skinparam actorStyle bogus\n", Kind::Description),
            ["`bogus` is not a value sirene reads; ignoring it"]
        );
    }
}
