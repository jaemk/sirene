//! `skinparam`, `<style>`, and `!theme` (PSKIN-*): a subset of PlantUML's appearance settings
//! read from a document and mapped onto the theme variables (the whole diagram) and the styles of
//! the elements of one kind (graph and sequence models).

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use rowan::{TextRange, TextSize};

use super::Kind;
use super::description::ELEMENTS;
use super::lines::{self, NoteBody, note_key};
use super::themes::{self, Colors};
use crate::diagnostic::Diagnostic;
use crate::diagram::Diagram;
use crate::flowchart::{Flowchart, Shape, Style};
use crate::scene::{Color, contrast, parse_color};
use crate::sequence::{Event, ParticipantKind, Sequence};

/// The key of a `!theme` line, whose value is the name.
const THEME: &str = "!theme";

/// The participants of a sequence diagram by the names their settings have.
const PARTICIPANTS: [(&str, ParticipantKind); 8] = [
    ("participant", ParticipantKind::Participant),
    ("actor", ParticipantKind::Actor),
    ("boundary", ParticipantKind::Boundary),
    ("control", ParticipantKind::Control),
    ("entity", ParticipantKind::Entity),
    ("database", ParticipantKind::Database),
    ("collections", ParticipantKind::Collections),
    ("queue", ParticipantKind::Queue),
];

/// The elements of a class diagram that the settings of `class` are not for.
const NOT_CLASSES: [&str; 8] = [
    "class", "object", "map", "json", "circle", "diamond", "note", "package",
];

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

/// The endings of settings that only change how a drawing looks, not what it says (LANGS-6), and
/// are ignored without a warning: fonts, line widths, corners, shadows, and spacing.
const COSMETIC_ENDINGS: [&str; 11] = [
    "fontname",
    "fontsize",
    "fontstyle",
    "roundcorner",
    "diagonalcorner",
    "thickness",
    "shadowing",
    "padding",
    "margin",
    "align",
    "textalignment",
];

/// The other settings of that kind, whole: sizes, the routing of lines, and variants of a shape.
const COSMETIC: [&str; 23] = [
    "classattributeiconsize",
    "componentstyle",
    "conditionendstyle",
    "conditionstyle",
    "dpi",
    "fixcirclelabeloverlapping",
    "guillemet",
    "handwritten",
    "hyperlinkunderline",
    "linetype",
    "maxmessagesize",
    "minclasswidth",
    "nodesep",
    "packagestyle",
    "pathhovercolor",
    "ranksep",
    "responsemessagebelowarrow",
    "style",
    "svgdimensionstyle",
    "swimlanewidth",
    "tabsize",
    "usebetastyle",
    "wrapwidth",
];

/// A setting of the elements of a graph.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Setting {
    /// The keyword of the elements it is for; empty for every element.
    element: String,
    /// The `<<stereotype>>` of the elements it is for, as [`compact`] writes it.
    stereotype: Option<String>,
    /// The CSS property and its value.
    property: &'static str,
    value: String,
}

/// What the settings of a document do.
#[derive(Debug, Default)]
pub(crate) struct Skin {
    /// Mermaid theme variables, in the order set.
    pub theme: Vec<(String, String)>,
    /// The colors of a `!theme`, which every setting wins over.
    palette: Vec<Colors>,
    elements: Vec<Setting>,
    pub diagnostics: Vec<Diagnostic>,
}

/// How an element was declared.
#[derive(Debug, Clone, Default)]
struct Tag {
    keyword: String,
    /// Its stereotypes, as [`compact`] writes them.
    stereotypes: Vec<String>,
}

/// Elements by whether a container, and id.
type Tags = HashMap<(bool, String), Tag>;

thread_local! {
    /// The elements the lowering in progress declared.
    static TAGS: RefCell<Tags> = RefCell::new(HashMap::new());
}

/// Starts a lowering with no elements declared.
pub(crate) fn reset() {
    TAGS.with_borrow_mut(HashMap::clear);
}

/// Records that the element or container `id` was declared with `keyword`.
pub(crate) fn tag(keyword: &str, id: &str, container: bool) {
    TAGS.with_borrow_mut(|t| {
        t.entry((container, id.to_owned())).or_default().keyword = keyword.to_ascii_lowercase();
    });
}

/// Records that the element or container `id` was declared with `<<name>>`.
pub(crate) fn stereotype(name: &str, id: &str, container: bool) {
    TAGS.with_borrow_mut(|t| {
        let tag = t.entry((container, id.to_owned())).or_default();
        tag.stereotypes.push(compact(name));
    });
}

fn take_tags() -> Tags {
    TAGS.with_borrow_mut(std::mem::take)
}

/// The stereotypes `params` have settings for, as [`compact`] writes them.
pub(crate) fn stereotypes(params: &[Param]) -> HashSet<String> {
    let names = params.iter().filter_map(|p| {
        let (key, stereotype) = split_stereotype(&p.key);
        let element = || {
            let prop = PROPERTIES.iter().find(|q| key.ends_with(**q))?;
            key[..key.len() - prop.len()].split_once('.')
        };
        match stereotype {
            Some(s) => Some(s.to_owned()),
            None => element().map(|(_, s)| s.to_owned()),
        }
    });
    names.collect()
}

/// `key` without its `<<stereotype>>`, which is after the element or after the property, and the
/// stereotype.
fn split_stereotype(key: &str) -> (Cow<'_, str>, Option<&str>) {
    let found = key.find("<<").and_then(|open| {
        let inner = &key[open + 2..];
        inner
            .find(">>")
            .map(|n| (open, &inner[..n], &inner[n + 2..]))
    });
    match found {
        Some((open, name, after)) => {
            let key = Cow::Owned(format!("{}{after}", &key[..open]));
            (key, Some(name))
        }
        None => (Cow::Borrowed(key), None),
    }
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

/// The `skinparam`, `<style>`, and `!theme` settings of `text`, in source order.
pub(crate) fn read(text: &str) -> Vec<Param> {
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
    let blocks = Blocks::new(&lines);
    let mut i = 0;
    while i < lines.len() {
        let (offset, line) = lines[i];
        i += 1;
        let t = line.trim();
        let lower = t.to_ascii_lowercase();
        // The body of a note, legend, header, footer, title, or ref block is text.
        if let Some(end) = blocks.end(i - 1) {
            i = end + 1;
            continue;
        }
        if rest_starts_blank(&lower, "skinparam") && !is_message(&lower) {
            let lead = line.len() - line.trim_start().len();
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
            let first = &line[line.to_ascii_lowercase().find("<style>").unwrap_or(0) + 7..];
            let base = offset + (line.len() - first.len());
            push_style_line(first, base, &mut body, &mut starts);
            while !closed && i < lines.len() {
                let (o, l) = lines[i];
                i += 1;
                closed = l.to_ascii_lowercase().contains("</style>");
                push_style_line(l, o, &mut body, &mut starts);
            }
            style_params(&body, &starts, closed, &mut params);
        } else if lower == THEME || rest_starts_blank(&lower, THEME) {
            let lead = line.len() - line.trim_start().len();
            params.push(Param {
                key: THEME.to_owned(),
                value: t[THEME.len()..].trim().to_owned(),
                range: range(offset + lead, t.len()),
            });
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
const KIND_CLOSERS: [&[&str]; 7] = [
    &["endnote", "endhnote", "endrnote"],
    &["endref"],
    &["endlegend"],
    &["endheader"],
    &["endfooter"],
    &["endtitle"],
    // A note with a `{`.
    &["}"],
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
        let pos = lines::word(all.get(1)?);
        let placed = matches!(
            pos,
            "left" | "right" | "top" | "bottom" | "over" | "across" | "as" | "on"
        );
        let rest = lower.split_once(first)?.1;
        return match NoteBody::of(rest) {
            _ if !placed => None,
            NoteBody::Inline => None,
            NoteBody::Block => Some(0),
            NoteBody::Braces => Some(6),
        };
    }
    if first == "ref" {
        return (all.get(1) == Some(&"over") && !lines::has_label(lower)).then_some(1);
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
/// `skinparam -[#red]> B`, `skinparam "1" --> B`) or a class field (`skinparam : String`).
fn is_message(lower: &str) -> bool {
    lower.split_whitespace().nth(1).is_some_and(|w| {
        w == ":"
            || w.starts_with(['-', '.', '<', '|', '*', '"'])
            || ["->", "<-", "--", "..", "==", "~~"]
                .iter()
                .any(|a| w.contains(a))
    })
}

fn rest_starts_blank(lower: &str, word: &str) -> bool {
    lower
        .strip_prefix(word)
        .is_some_and(|r| r.starts_with(char::is_whitespace))
}

/// A key or selector as compared: lowercase, with no spaces or underscores.
pub(crate) fn compact(s: &str) -> String {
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
    parse_color(&css).map(|_| css)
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
    let (named, params): (Vec<_>, Vec<_>) = params.iter().partition(|p| p.key == THEME);
    for p in named {
        skin.set_theme(p);
    }
    for p in params {
        // A `skinparam` names a stereotype as `<<name>>`, and a `<style>` block as `.name`.
        let (key, mut stereotype) = split_stereotype(&p.key);
        // `defaultFontSize` and the like set the whole diagram.
        let key = key.strip_prefix("default").unwrap_or(&key);
        let prop = PROPERTIES.iter().find(|q| key.ends_with(**q));
        let Some(&prop) = prop else {
            // Use case diagrams draw `actorStyle` in their lowering.
            if key == "actorstyle" {
                let value = p.value.trim().to_ascii_lowercase();
                if !ACTOR_STYLES.contains(&value.as_str()) {
                    skin.bad_value(p);
                }
            } else if !cosmetic(key) && !(key == "monochrome" && off(&p.value)) {
                skin.unsupported(p);
            }
            continue;
        };
        let mut element = &key[..key.len() - prop.len()];
        if stereotype.is_none()
            && let Some((before, name)) = element.split_once('.')
        {
            (element, stereotype) = (before, Some(name));
        }
        match effect(element, stereotype.is_some(), prop, kind) {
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
            Some(Target::Element(element, property)) => match element_value(property, &p.value) {
                Some(value) => skin.elements.push(Setting {
                    element,
                    stereotype: stereotype.map(str::to_owned),
                    property,
                    value,
                }),
                None => skin.bad_value(p),
            },
            None if cosmetic(key) => {}
            None => skin.unsupported(p),
        }
    }
    if !skin.palette.is_empty() {
        skin.labels_on_page();
    }
    skin
}

/// Whether the setting `key` only changes how a drawing looks.
fn cosmetic(key: &str) -> bool {
    COSMETIC.contains(&key) || COSMETIC_ENDINGS.iter().any(|e| key.ends_with(e))
}

/// Whether a setting's value turns it off.
fn off(value: &str) -> bool {
    let v = value.trim().trim_end_matches(';').trim_end();
    v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("no") || v.parse() == Ok(0.0)
}

/// The colors of an element of a sequence diagram.
struct Look {
    fill: Option<Color>,
    border: Option<Color>,
    text: Option<Color>,
    /// The text of a label that is on the theme's fill.
    on_fill: Option<Color>,
}

impl Look {
    /// Sets the colors an element does not have; `label_on_fill` when its label is on this fill.
    fn paint(
        &self,
        fill: &mut Option<Color>,
        border: &mut Option<Color>,
        text: &mut Option<Color>,
        label_on_fill: bool,
    ) {
        *fill = fill.or(self.fill);
        *border = border.or(self.border);
        let on_fill = self.on_fill.filter(|_| label_on_fill);
        *text = text.or(self.text).or(on_fill);
    }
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
            if (kinds.iter()).any(|&k| effect(element, false, prop, k).is_some()) {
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

/// Where a setting of `element` (empty for every element), of those with a stereotype when
/// `stereotyped`, and `prop` goes in a diagram of `kind`.
fn effect(element: &str, stereotyped: bool, prop: &str, kind: Kind) -> Option<Target> {
    if !stereotyped && (prop == "arrowcolor" || (element == "arrow" && prop == "bordercolor")) {
        return Some(Target::Theme(&["lineColor"]));
    }
    // The kinds whose elements have styles.
    let styled = matches!(
        kind,
        Kind::Description | Kind::Class | Kind::State | Kind::Activity
    );
    let some = stereotyped || !element.is_empty();
    let css = match prop {
        "backgroundcolor" => "fill",
        "bordercolor" => "stroke",
        "fontcolor" => "color",
        "fontsize" if !some => return Some(Target::Theme(&["fontSize"])),
        "borderthickness" if some && styled => "stroke-width",
        "linestyle" if some && styled => "stroke-dasharray",
        "roundcorner" if styled => "border-radius",
        _ => return None,
    };
    if element.is_empty() && (stereotyped || css == "border-radius") {
        return styled.then(|| Target::Element(String::new(), css));
    }
    if element.is_empty() {
        return Some(Target::Theme(match prop {
            "backgroundcolor" => &["background"],
            "bordercolor" => &["nodeBorder"],
            _ => &["nodeTextColor"],
        }));
    }
    if kind == Kind::Sequence {
        let element = element.strip_prefix("sequence").unwrap_or(element);
        let drawn = element == "note" || PARTICIPANTS.iter().any(|(name, _)| *name == element);
        return (!stereotyped && drawn).then(|| Target::Element(element.to_owned(), css));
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

    /// Takes the colors of the theme `p` names. A later theme replaces an earlier one.
    fn set_theme(&mut self, p: &Param) {
        let Some(palette) = themes::find(&p.value) else {
            let message = if p.value.split_whitespace().any(|w| w == "from") {
                "a theme `from` a file is not supported; ignoring the line".to_owned()
            } else if p.value.is_empty() {
                "`!theme` needs a name; ignoring the line".to_owned()
            } else {
                format!("`{}` is not a PlantUML theme; ignoring the line", p.value)
            };
            self.diagnostics.push(Diagnostic::warning(p.range, message));
            return;
        };
        self.theme.clear();
        for c in &palette {
            let vars: [&str; 3] = match c.element {
                "page" => ["background", "lineColor", "nodeTextColor"],
                "box" => ["mainBkg", "nodeBorder", ""],
                "package" => ["clusterBkg", "clusterBorder", ""],
                _ => continue,
            };
            for (var, value) in vars.into_iter().zip([&c.fill, &c.border, &c.text]) {
                if !var.is_empty() {
                    self.theme.push((var.to_owned(), value.clone()));
                }
            }
        }
        self.palette = palette;
    }

    /// The last value of the theme variable `name`.
    fn variable(&self, name: &str) -> Option<&str> {
        let mut all = self.theme.iter().rev();
        all.find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    /// Puts the labels of lines on the page's color, and drops a theme's text colors when a
    /// setting gives one for all text.
    fn labels_on_page(&mut self) {
        if let Some(page) = self.variable("background") {
            let page = page.to_owned();
            self.theme.push(("edgeLabelBackground".to_owned(), page));
        }
        let text = self.variable("nodeTextColor").map(str::to_owned);
        if let Some(text) = text
            && (self.palette.first()).is_some_and(|page| page.text != text)
        {
            for c in &mut self.palette {
                c.text.clone_from(&text);
            }
        }
    }

    /// The theme's colors for `element`, else for `other`.
    fn colors(&self, element: &str, other: &str) -> Option<&Colors> {
        let of = |name: &str| self.palette.iter().find(|c| c.element == name);
        of(element).or_else(|| of(other))
    }

    /// Styles the elements `self` names in `diagram` and clears the declared elements.
    pub fn apply(&mut self, diagram: &mut Diagram, kind: Kind) {
        let tags = take_tags();
        if self.elements.is_empty() && self.palette.is_empty() {
            return;
        }
        match diagram {
            Diagram::Graph(chart) => self.style_graph(chart, kind, &tags),
            Diagram::Sequence(seq) => self.style_sequence(seq),
            // Its labels are in a color that reads on the fill.
            Diagram::Timing(_) => {}
            _ => self.mix_fill(),
        }
    }

    /// Mixes a theme's fill into the page's color where the diagram has one text color, and it
    /// does not read on the fill.
    fn mix_fill(&mut self) {
        let of = |name: &str| self.variable(name).and_then(parse_color);
        if self.palette.is_empty() {
            return;
        }
        if let (Some(fill), Some(text), Some(page)) =
            (of("mainBkg"), of("nodeTextColor"), of("background"))
            && contrast(fill, text) < 3.0
        {
            let Color { r, g, b, .. } = fill.with_alpha(0x40).over(page);
            let mixed = format!("#{r:02x}{g:02x}{b:02x}");
            self.theme.push(("mainBkg".to_owned(), mixed));
        }
    }

    /// Colors the participants and notes of a sequence diagram that have no color of their own.
    fn style_sequence(&self, seq: &mut Sequence) {
        let set = |element: &str, property: &str| {
            let mut all = self.elements.iter().rev();
            all.find(|s| s.element == element && s.property == property)
                .and_then(|s| parse_color(&s.value))
        };
        // The fill, border, and text of an element, and the text a theme gives it on its own fill.
        let look = |element: &str| {
            let theme = self.colors(element, "box");
            // The colors of a box are the theme's variables.
            let own = theme.filter(|c| c.element != "box");
            let of = |c: Option<&Colors>, part: fn(&Colors) -> &str| {
                c.and_then(|c| parse_color(part(c)))
            };
            let fill = set(element, "fill");
            Look {
                fill: fill.or(of(own, |c| &c.fill)),
                border: set(element, "stroke").or(of(own, |c| &c.border)),
                text: set(element, "color"),
                on_fill: of(theme.filter(|_| fill.is_none()), |c| &c.text),
            }
        };
        let looks = PARTICIPANTS.map(|(name, kind)| (kind, look(name)));
        for p in &mut seq.participants {
            let Some((_, look)) = looks.iter().find(|(kind, _)| *kind == p.kind) else {
                continue;
            };
            // The label of a figure is on the page.
            let on_fill = p.color.is_none()
                && !matches!(
                    p.kind,
                    ParticipantKind::Actor
                        | ParticipantKind::Boundary
                        | ParticipantKind::Control
                        | ParticipantKind::Entity
                );
            look.paint(&mut p.color, &mut p.border, &mut p.text_color, on_fill);
        }
        let look = look("note");
        for e in &mut seq.events {
            if let Event::Note(n) = e {
                let on_fill = n.color.is_none();
                look.paint(&mut n.color, &mut n.border, &mut n.text_color, on_fill);
            }
        }
    }

    fn style_graph(&self, chart: &mut Flowchart, kind: Kind, tags: &Tags) {
        // The last value of each property, by stereotype and element.
        let mut by: HashMap<(Option<&str>, &str), Vec<Style>> = HashMap::new();
        for s in &self.elements {
            let styles = by.entry((s.stereotype.as_deref(), &s.element)).or_default();
            match styles.iter_mut().find(|x| x.property == s.property) {
                Some(old) => old.value.clone_from(&s.value),
                None => styles.push(Style {
                    property: s.property.to_owned(),
                    value: s.value.clone(),
                }),
            }
        }
        let of = |stereotype: Option<&str>, element: &str| {
            by.get(&(stereotype, element)).cloned().unwrap_or_default()
        };
        // The settings of `class` are for everything drawn as one, under those of its keyword.
        let of_kind = |stereotype: Option<&str>, keyword: &str| -> Vec<Style> {
            let mut styles = of(stereotype, keyword);
            if kind == Kind::Class && !NOT_CLASSES.contains(&keyword) {
                styles.splice(0..0, of(stereotype, "class"));
            }
            styles
        };
        // The settings of a stereotype win over those of a kind of element, and these over those
        // of every element.
        let stereotyped = |keyword: &str, tag: Option<&Tag>| -> Vec<Style> {
            let names = || tag.into_iter().flat_map(|t| &t.stereotypes);
            let every = names().flat_map(|s| of(Some(s), ""));
            every
                .chain(names().flat_map(|s| of_kind(Some(s), keyword)))
                .collect()
        };
        let styles = |keyword: &str, tag: Option<&Tag>| -> Vec<Style> {
            // The corner of a note is folded, not round.
            let every = if keyword == "note" {
                Vec::new()
            } else {
                of(None, "")
            };
            [every, of_kind(None, keyword), stereotyped(keyword, tag)].concat()
        };
        // `styles` over the theme's for `element`, whose text color goes with its fill.
        let themed =
            |element: &str, other: &str, styles: Vec<Style>, own: &[Style], parts: (bool, bool)| {
                let Some(c) = self.colors(element, other) else {
                    return styles;
                };
                let filled = styles.iter().chain(own).any(|s| s.property == "fill");
                let mut out = Vec::new();
                let mut push = |property: &str, value: &str| {
                    out.push(Style {
                        property: property.to_owned(),
                        value: value.to_owned(),
                    });
                };
                // The colors of `box` and `package` are the theme's variables.
                if c.element != other && parts.0 {
                    push("fill", &c.fill);
                    push("stroke", &c.border);
                }
                if !filled && parts.1 {
                    push("color", &c.text);
                }
                out.extend(styles);
                out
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
            let tag = tags.get(&(false, n.id.clone()));
            let keyword = if n.shape == Shape::Note {
                Some("note")
            } else {
                match kind {
                    Kind::Description => tag.map(|t| t.keyword.as_str()),
                    Kind::Class => Some(tag.map_or("class", |t| t.keyword.as_str())),
                    Kind::State if !pseudo => Some("state"),
                    Kind::Activity if !pseudo => Some("activity"),
                    _ => None,
                }
            };
            let set = keyword.map_or_else(Vec::new, |k| styles(k, tag));
            // Whether a theme's fill and border are for its shape, and the text for its label.
            let parts = match n.shape {
                // The label is under the figure.
                Shape::Actor | Shape::AwesomeActor | Shape::HollowActor => (true, false),
                Shape::Text => (false, false),
                _ if pseudo && kind != Kind::Description => (false, true),
                _ => (true, true),
            };
            // Elements have colors of their own where each is drawn in its own way.
            let element = match keyword {
                Some("note") => "note",
                Some(k) if kind == Kind::Description => k,
                _ => "box",
            };
            // Ahead of the element's own `#color`, which wins.
            let mut all = themed(element, "box", set, &n.styles, parts);
            // The ring of an end circle shows on the page, not on a box's fill.
            if n.shape == Shape::FramedCircle && !self.palette.is_empty() {
                let of = |property: &str, name: &str| {
                    self.variable(name).map(|v| Style {
                        property: property.to_owned(),
                        value: v.to_owned(),
                    })
                };
                let ring = [of("fill", "background"), of("stroke", "lineColor")];
                all.splice(0..0, ring.into_iter().flatten());
            }
            n.styles.splice(0..0, all);
        }
        for n in &mut chart.notes {
            let tag = tags.get(&(false, note_key(n.range)));
            let all = themed("note", "box", styles("note", tag), &n.styles, (true, true));
            n.styles.splice(0..0, all);
        }
        for s in &mut chart.subgraphs {
            let tag = tags.get(&(true, s.id.clone()));
            let own = match (kind, tag) {
                (Kind::Description, Some(t)) => styles(&t.keyword, tag),
                (Kind::Class, _) => styles("package", tag),
                // The settings of `state` are for the boxes of simple states.
                (Kind::State, Some(_)) => stereotyped("state", tag),
                _ => Vec::new(),
            };
            let element = match (kind, tag) {
                (Kind::Description, Some(t)) => t.keyword.as_str(),
                _ => "package",
            };
            let all = themed(element, "package", own, &s.styles, (true, true));
            s.styles.splice(0..0, all);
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

    fn set(element: &str, property: &'static str, value: &str) -> Setting {
        Setting {
            element: element.to_owned(),
            stereotype: None,
            property,
            value: value.to_owned(),
        }
    }

    fn messages(src: &str, kind: Kind) -> Vec<String> {
        let skin = resolve(&read(src), kind);
        skin.diagnostics.into_iter().map(|d| d.message).collect()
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
             skinparam rectangleBackgroundColor pink\nskinparam classBorder Arial\n\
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
        assert_eq!(skin.elements, [set("rectangle", "fill", "pink")]);
        let messages: Vec<_> = skin
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            messages,
            [
                "`classborder` is not drawn; ignoring it",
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
             skinparam componentLineStyle zigzag\nskinparam LineStyle dashed\n",
        );
        let skin = resolve(&params, Kind::Description);
        assert_eq!(
            skin.elements,
            [
                set("rectangle", "stroke-width", "3px"),
                set("rectangle", "stroke-dasharray", "5 5"),
                set("node", "stroke-dasharray", "8 3"),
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
                "`linestyle` is not drawn; ignoring it",
            ]
        );
        // The `<style>` form reads `LineThickness`.
        let params = read("<style>\nrectangle {\n  LineThickness 4\n}\n</style>\n");
        let skin = resolve(&params, Kind::Description);
        assert_eq!(skin.elements, [set("rectangle", "stroke-width", "4px")]);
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
            [
                set("rectangle", "border-radius", "12px"),
                set("", "border-radius", "5px"),
            ]
        );
        assert_eq!(skin.diagnostics.len(), 1, "{:?}", skin.diagnostics);
        // The corners of a sequence diagram's boxes are its own.
        assert!(resolve(&params, Kind::Sequence).elements.is_empty());
        let params = read("<style>\nrectangle {\n  RoundCorner 0\n}\n</style>\n");
        let skin = resolve(&params, Kind::Description);
        assert_eq!(skin.elements, [set("rectangle", "border-radius", "0px")]);
    }

    #[test]
    fn stereotypes_have_settings() {
        let src = "skinparam rectangle<<my ext>> {\n BackgroundColor pink\n}\n\
                   skinparam nodeBorderColor<<Int>> red\n\
                   <style>\n.my_ext { FontColor blue }\ncard {\n .int {\n LineColor lime\n }\n}\n</style>\n";
        let params = read(src);
        let of = |stereotype: &str, element: &str, property, value: &str| Setting {
            stereotype: Some(stereotype.to_owned()),
            ..set(element, property, value)
        };
        let want = [
            of("myext", "rectangle", "fill", "pink"),
            of("int", "node", "stroke", "red"),
            of("myext", "", "color", "blue"),
            of("int", "card", "stroke", "lime"),
        ];
        let skin = resolve(&params, Kind::Description);
        assert_eq!(skin.elements, want);
        assert!(skin.diagnostics.is_empty(), "{:?}", skin.diagnostics);
        let mut names: Vec<_> = stereotypes(&params).into_iter().collect();
        names.sort();
        assert_eq!(names, ["int", "myext"]);
        // A sequence diagram's boxes share one color, and arrows have no stereotype.
        let src = "skinparam participantBackgroundColor<<a>> red\n";
        assert_eq!(messages(src, Kind::Sequence).len(), 1);
        let src = "skinparam ArrowColor<<a>> red\nskinparam x<<a>><<b>>FontColor red\n";
        assert_eq!(messages(src, Kind::Class).len(), 2);
    }

    #[test]
    fn stereotypes_of_notes_have_settings() {
        let skin = "skinparam noteBackgroundColor<<hot>> red\nskinparam noteBackgroundColor lime\n";
        for body in [
            "class A\nnote left <<hot>> : x\nnote right of A : y",
            "class A\nnote left of A::b <<hot>>\nx\nend note\nnote right of A : y",
            "class A\nnote \"x\" as N <<hot>>\nnote right of A : y",
            "state A\nnote left of A <<hot>> {\nx\n}\nnote right of A : y",
            "state A\nnote as N <<hot>>\nx\nend note\nnote right of A : y",
            "[A]\nnote left of [A] <<hot>> : x\nnote right of [A] : y",
            "start\n:a;\nnote left <<hot>> : x\nnote right\ny\nend note",
        ] {
            let src = format!("@startuml\n{skin}{body}\n@enduml\n");
            let (diagram, d) = super::super::parse(&src).lower();
            assert!(d.is_empty(), "{body}: {d:?}");
            let g = diagram.into_graph();
            let notes = g.notes.iter().map(|n| (&n.label, &n.styles));
            let free =
                (g.nodes.iter().filter(|n| n.shape == Shape::Note)).map(|n| (&n.label, &n.styles));
            let fill = |text: &str| {
                let (_, styles) = (notes.clone().chain(free.clone()))
                    .find(|(label, _)| label.text == text)
                    .unwrap_or_else(|| panic!("{body}: no note {text}"));
                styles.last().map(|s| s.value.clone())
            };
            assert_eq!(fill("x").as_deref(), Some("red"), "{body}");
            assert_eq!(fill("y").as_deref(), Some("lime"), "{body}");
        }
    }

    #[test]
    fn text_in_notes_is_not_a_setting() {
        for note in [
            "note left\nBODY\nend note",
            "note left of A::b\nBODY\nend note",
            "note left of :a b: #back:red\nBODY\nend note",
            "note left of A {\nBODY\n}",
            "floating note right\nBODY\nend note",
            "hnote over A\nBODY\nend hnote",
        ] {
            let src = note.replace("BODY", "skinparam backgroundColor red") + "\n";
            assert_eq!(pairs(&src), [], "{note}");
        }
        let src = "note left of A : x\nskinparam backgroundColor red\n";
        assert_eq!(pairs(src), [p("backgroundcolor", "red")]);
    }

    #[test]
    fn settings_of_the_look_are_quiet() {
        let src = "skinparam defaultFontName Arial\nskinparam classFontSize 9\nskinparam dpi 300\n\
                   skinparam linetype ortho\nskinparam nodesep 9\nskinparam handwritten true\n\
                   skinparam componentStyle uml2\nskinparam sequenceMessageAlign center\n\
                   skinparam defaultTextAlignment center\nskinparam sequenceArrowThickness 2\n\
                   skinparam monochrome false\nskinparam shadowing true\nskinparam style strictuml\n\
                   skinparam roundCorner 9\nskinparam BoxPadding 4\nskinparam wrapWidth 90\n";
        for kind in [Kind::Sequence, Kind::Class, Kind::State, Kind::Mindmap] {
            assert_eq!(messages(src, kind), [""; 0], "{kind:?}");
        }
        let skin = resolve(&read("skinparam defaultFontSize 20\n"), Kind::Class);
        assert_eq!(skin.theme, [p("fontSize", "20px")]);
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
    fn sequence_elements() {
        let params = read(
            "skinparam ParticipantBackgroundColor #ddd\nskinparam rectangleBorderColor red\n\
             skinparam sequenceActorFontColor blue\nskinparam noteBorderColor lime\n",
        );
        let skin = resolve(&params, Kind::Sequence);
        assert!(skin.theme.is_empty(), "{:?}", skin.theme);
        assert_eq!(
            skin.elements,
            [
                set("participant", "fill", "#ddd"),
                set("actor", "color", "blue"),
                set("note", "stroke", "lime"),
            ]
        );
        assert_eq!(skin.diagnostics.len(), 1);
    }

    #[test]
    fn themes_are_under_the_settings() {
        let src = "note left\n!theme nope\nend note\nskinparam backgroundColor red\n\
                   !theme plain\n  !theme Mono\n";
        let named: Vec<_> = read(src).into_iter().filter(|p| p.key == THEME).collect();
        assert_eq!(named.len(), 2);
        let r = named[1].range;
        assert_eq!(
            &src[usize::from(r.start())..usize::from(r.end())],
            "!theme Mono"
        );

        let skin = resolve(&read(src), Kind::Class);
        assert!(skin.diagnostics.is_empty(), "{:?}", skin.diagnostics);
        assert_eq!(skin.variable("background"), Some("red"));
        assert_eq!(skin.variable("edgeLabelBackground"), Some("red"));
        assert_eq!(skin.variable("lineColor"), Some("#000000"));

        // One color for all text is for the theme's elements too.
        let skin = resolve(
            &read("!theme cerulean\nskinparam fontColor navy\n"),
            Kind::Class,
        );
        assert!(skin.palette.iter().all(|c| c.text == "navy"));

        for (line, message) in [
            (
                "!theme nope",
                "`nope` is not a PlantUML theme; ignoring the line",
            ),
            ("!theme", "`!theme` needs a name; ignoring the line"),
            (
                "!theme mine from ./themes",
                "a theme `from` a file is not supported; ignoring the line",
            ),
        ] {
            assert_eq!(messages(line, Kind::State), [message]);
        }
        assert!(read("!themes x\n").is_empty());
    }

    /// Where a kind has one color for its text, that reads on the fill a theme gives.
    #[test]
    fn one_text_color_reads_on_a_theme() {
        use crate::scene::Theme;
        for name in themes::names().filter(|n| *n != "_none_") {
            for (kind, body) in [("salt", "{\n[OK]\n}"), ("regex", "a+b")] {
                let src = format!("@start{kind}\n!theme {name}\n{body}\n@end{kind}\n");
                let lowered = crate::diagram::lower(&src);
                assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
                let theme = lowered.theme.apply(&Theme::LIGHT);
                assert_ne!(theme.node_fill, Theme::LIGHT.node_fill, "{name}");
                assert!(
                    contrast(theme.node_fill, theme.text) >= 3.0,
                    "{name}, {kind}: {:?} on {:?}",
                    theme.text,
                    theme.node_fill
                );
            }
        }
    }

    #[test]
    fn actor_styles() {
        for kind in [Kind::Description, Kind::Sequence] {
            assert_eq!(messages("skinparam actorStyle awesome\n", kind), [""; 0]);
            assert_eq!(
                messages("skinparam actorStyle bogus\n", kind),
                ["`bogus` is not a value sirene reads; ignoring it"]
            );
        }
    }
}
