//! The part of PlantUML's Creole that sirene reads (PCREO-4): `<latex>...</latex>` (TeX) and
//! `<math>...</math>` (AsciiMath) formulas inside label text, the `\n` line breaks around them,
//! and the labels of a lowered graph.
//!
//! A formula is an inline run of a label line, so its source is a [`Span`] with `math` set and
//! its tags kept in the text, as `$$...$$` formulas of Mermaid labels are (LEMB-2); the tag says
//! the language ([`Span::is_asciimath`]).

use std::collections::HashSet;
use std::ops::Range;

use rowan::TextRange;

use crate::decor::{self, Marker};
use crate::diagnostic::Diagnostic;
use crate::flowchart::{Delim, Flowchart, Label, Span};
use crate::scene::Color;
use crate::syntax::SyntaxNode;

use super::lines::color_of;

/// The formula tags: the opening tag and its closing tag, lowercase. `<latex>` holds TeX and
/// `<math>` AsciiMath.
const TAGS: [(&str, &str); 2] = [("<latex>", "</latex>"), ("<math>", "</math>")];

/// The byte ranges of the `<latex>...</latex>` and `<math>...</math>` formulas in one line, tags
/// included. The tags are matched in any case and the body is opaque up to the first closing
/// tag of the same name (no nesting). An unclosed tag, and a tag with an empty or blank body,
/// are text.
pub(crate) fn latex_tags(line: &str) -> Vec<Range<usize>> {
    /// One tag name's place in the line. Positions only move forward, so each is searched for at
    /// most once past where it was found, and a name whose closing tag is missing is done: no
    /// later opening tag of it can close either.
    struct Tag {
        open: &'static str,
        close: &'static str,
        /// The first opening tag at or after the scan position, once searched for.
        opener: Option<usize>,
        /// The first closing tag after the last opening tag used, once searched for.
        closer: Option<usize>,
        done: bool,
    }
    // ASCII lowercasing keeps byte offsets.
    let lower = line.to_ascii_lowercase();
    let mut tags = TAGS.map(|(open, close)| Tag {
        open,
        close,
        opener: None,
        closer: None,
        done: false,
    });
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        for t in tags.iter_mut().filter(|t| !t.done) {
            if t.opener.is_some_and(|o| o >= at) {
                continue;
            }
            match lower[at..].find(t.open) {
                Some(i) => t.opener = Some(at + i),
                None => t.done = true,
            }
        }
        // The first opening tag from `at`, of either name.
        let next = tags
            .iter_mut()
            .filter(|t| !t.done)
            .filter_map(|t| t.opener.map(|o| (o, t)))
            .min_by_key(|&(o, _)| o);
        let Some((open, t)) = next else {
            break;
        };
        let body = open + t.open.len();
        let closer = match t.closer {
            Some(c) if c >= body => Some(c),
            _ => lower[body..].find(t.close).map(|i| body + i),
        };
        let Some(end) = closer else {
            // No closing tag: this is text, and a tag of the other name may still follow.
            t.done = true;
            at = body;
            continue;
        };
        t.closer = Some(end);
        let after = end + t.close.len();
        if !line[body..end].trim().is_empty() {
            out.push(open..after);
        }
        at = after;
    }
    out
}

/// The byte offset of the first `pat` in `s` that is not inside a formula, so a `->`, `:`, `#`, or
/// `,` written in a formula is not a statement's.
pub(crate) fn find_outside(s: &str, pat: &str) -> Option<usize> {
    let tags = latex_tags(s);
    let mut tag = 0;
    let mut from = 0;
    while let Some(i) = s.get(from..)?.find(pat) {
        let at = from + i;
        match formula_at(&tags, &mut tag, at) {
            Some(r) => from = r.end,
            None => return Some(at),
        }
    }
    None
}

/// The formula of `tags` (in order) that holds offset `at`. `next` is the first formula that may
/// still hold it; offsets only move forward, so a walk over a line reads each formula once.
pub(super) fn formula_at(
    tags: &[Range<usize>],
    next: &mut usize,
    at: usize,
) -> Option<Range<usize>> {
    while tags.get(*next).is_some_and(|r| r.end <= at) {
        *next += 1;
    }
    tags.get(*next).filter(|r| r.contains(&at)).cloned()
}

/// `s` split at each `sep` outside a formula, in time linear in `s`.
pub(crate) fn split_outside(s: &str, sep: char) -> Vec<&str> {
    let tags = latex_tags(s);
    let mut tag = 0;
    let mut out = Vec::new();
    let mut start = 0;
    for (i, _) in s.match_indices(sep) {
        if formula_at(&tags, &mut tag, i).is_some() {
            continue;
        }
        out.push(&s[start..i]);
        start = i + sep.len_utf8();
    }
    out.push(&s[start..]);
    out
}

/// `line` as a row of text runs and formula runs. Without the `math` feature, or without a
/// formula, one plain run.
pub(crate) fn runs(line: &str) -> Vec<Span> {
    crate::flowchart::formula::runs(line, Delim::Latex)
}

/// `line` as styled runs: the text and formula runs of [`runs`], each with the Creole style in
/// force where it starts (PCREO-4). Read: `**bold**`, `//italic//`, `__underline__`,
/// `--strike--`, `<b>`, `<i>`, `<u>`, `<s>`, `<color:c>`, `<font color=c>`, `<size:N>`, and
/// `<back:c>`, with their closing tags, and the text of a link (`[[url text]]`), underlined.
/// `""monospace""` is read and drawn in the normal font. A style carries across a formula.
/// `bold_all` makes the whole line bold (a heading). A marker with no closing marker later in the
/// line, or followed by a space, is text, so `A --> B` and `a__b` are not styled, and so is one
/// after a `~`, which is left out.
pub(crate) fn styled(line: &str, bold_all: bool) -> Vec<Span> {
    let mut state = State {
        bold: bold_all,
        ..State::default()
    };
    let mut out = Vec::new();
    let mut at = 0;
    for piece in runs(line) {
        let len = piece.text.len();
        if piece.math {
            state.icon = None;
            out.push(Span {
                color: state.color,
                ..piece
            });
        } else {
            state.read(&line[at..], len, bold_all, &mut out);
        }
        at += len;
    }
    // A line with nothing but an icon shows the icon's name.
    if let Some(name) = state.icon.take()
        && out.iter().all(|r| r.text.trim().is_empty())
    {
        state.push(&mut name.to_owned(), &mut out);
    }
    out
}

/// What an icon tag stands for.
enum Icon<'a> {
    /// `<:1f600:>` or `<U+2713>`: a character.
    Char(char),
    /// `<&key>`, `<$sprite>`, `<:smile:>`, or `<img:file.png>`, by the name in it: not drawn.
    Named(&'a str),
}

/// The icon tag at the start of `rest`, with its length. `before` is the character before it:
/// `Vec<&str>` holds no icon.
fn icon(rest: &str, before: Option<char>) -> Option<(usize, Icon<'_>)> {
    let body = rest.strip_prefix('<')?;
    let kind = body.chars().next()?;
    let character = |hex: &str| {
        let c = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
        (!c.is_control()).then_some(c)
    };
    if let Some(code) = body.strip_prefix("U+").or_else(|| body.strip_prefix("u+")) {
        let n = code.char_indices().take(8).find(|&(_, c)| c == '>')?.0;
        return Some((n + 4, Icon::Char(character(&code[..n])?)));
    }
    let image = body
        .get(..4)
        .is_some_and(|t| t.eq_ignore_ascii_case("img:") || t.eq_ignore_ascii_case("img "));
    if !image && (!matches!(kind, '&' | '$' | ':') || before.is_some_and(char::is_alphanumeric)) {
        return None;
    }
    let close = body
        .char_indices()
        .take(if image { MAX_IMAGE } else { MAX_TAG })
        .find_map(|(i, c)| (c == '>').then_some(i))?;
    let n = close + 2;
    if image {
        return Some((n, Icon::Named("image")));
    }
    let inner = &body[1..close];
    let end = inner
        .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-')))
        .unwrap_or(inner.len());
    let (name, after) = inner.split_at(end);
    if name.is_empty() {
        return None;
    }
    if kind == ':' {
        // An emoji by its code point or its name.
        if after != ":" {
            return None;
        }
        let ch = (name.len() >= 4).then(|| character(name)).flatten();
        return Some((n, ch.map_or(Icon::Named(name), Icon::Char)));
    }
    // A scale or a color may follow the name: `<$x*0.5>`, `<$x{scale=2}>`, `<$x,color=red>`.
    let options = after.is_empty() || after.starts_with(['*', '{', ',', ' ']);
    options.then_some((n, Icon::Named(name)))
}

/// The link at the start of `rest`, with its length and what it shows: the text of
/// `[[url text]]` or `[[url{tooltip} text]]`, or the URL when it has none.
fn link(rest: &str) -> Option<(usize, &str)> {
    let body = rest.strip_prefix("[[")?;
    // There is no bracket in a link, so a line of `[[` is read in linear time.
    let end = body.find(['[', ']'])?;
    if !body[end..].starts_with("]]") {
        return None;
    }
    let (url, _, text) = link_parts(&body[..end])?;
    let shown = if text.is_empty() { url } else { text };
    (!shown.is_empty()).then_some((end + 4, shown))
}

/// The URL, tooltip, and text of what is between the brackets of a link, `url{tooltip} text`.
pub(super) fn link_parts(inner: &str) -> Option<(&str, Option<&str>, &str)> {
    let inner = inner.trim();
    let (url, after) = match inner.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"')?,
        None => inner.split_at(
            inner
                .find(|c: char| c.is_whitespace() || c == '{')
                .unwrap_or(inner.len()),
        ),
    };
    let after = after.trim_start();
    Some(match after.strip_prefix('{') {
        Some(rest) => {
            let (tooltip, text) = rest.split_once('}')?;
            (url, Some(tooltip), text.trim_start())
        }
        None => (url, None, after),
    })
}

/// The first link in `text` with a URL, as written (`[[url text]]`), formulas and `~[[` left out.
pub(super) fn first_link(text: &str) -> Option<&str> {
    if !text.contains("[[") {
        return None;
    }
    let formulas = latex_tags(text);
    (text.match_indices("[["))
        .filter(|(i, _)| !text[..*i].ends_with('~') && !formulas.iter().any(|r| r.contains(i)))
        .find_map(|(i, _)| {
            let (n, _) = link(&text[i..])?;
            let whole = &text[i..i + n];
            let (url, ..) = link_parts(&whole[2..n - 2])?;
            (!url.is_empty()).then_some(whole)
        })
}

/// Where the first icon of `text` that is not drawn is, `'` comments left out.
pub(crate) fn first_icon(text: &str) -> Option<Range<usize>> {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        if !line.trim_start().starts_with('\'') {
            for (i, _) in line.match_indices('<') {
                let before = line[..i].chars().next_back();
                if let Some((n, Icon::Named(_))) = icon(&line[i..], before) {
                    return Some(start + i..start + i + n);
                }
            }
        }
        start += line.len();
    }
    None
}

/// `line` of a PlantUML label as spans ([`styled`]). A line with no marker is one plain span.
pub(crate) fn label_spans(line: &str) -> Vec<Span> {
    spans(line, false)
}

fn spans(line: &str, bold_all: bool) -> Vec<Span> {
    let spans = styled(line, bold_all);
    if spans.is_empty() {
        vec![Span::plain(line)]
    } else {
        spans
    }
}

/// Whether [`label_spans`] reads `line` as more than its text.
pub(crate) fn styles(line: &str) -> bool {
    !matches!(label_spans(line).as_slice(), [s] if *s == Span::plain(line))
}

/// Whether `line` may have text of its own size, in a `<size:N>` tag.
pub(crate) fn sized(line: &str) -> bool {
    let tag = |i| (line.get(i..i + 5)).is_some_and(|t: &str| t.eq_ignore_ascii_case("<size"));
    line.match_indices('<').any(|(i, _)| tag(i))
}

/// Whether `line` is a list item: `* text` or `# text`.
pub(crate) fn listed(line: &str) -> bool {
    decor::marker(line.trim(), &mut Vec::new()).0 != Marker::None
}

/// The lines of a PlantUML label or note as spans (PCREO-4): a list item starts with a bullet or
/// its number, `= text` is a bold heading, and the cells of a table row `|a|b|` are set apart by
/// bars. A rule (`----`) is kept as written.
pub(crate) fn block(lines: impl IntoIterator<Item = String>) -> Vec<Vec<Span>> {
    let mut numbers = Vec::new();
    lines
        .into_iter()
        .map(|line| {
            let (marker, item) = decor::marker(line.trim(), &mut numbers);
            if marker != Marker::None {
                let mut out = vec![Span::plain(marker.prefix("\u{2022}"))];
                out.extend(label_spans(item));
                return out;
            }
            if decor::rule(line.trim()).is_some() {
                return vec![Span::plain(line)];
            }
            if let (text, true) = decor::heading(line.trim()) {
                return spans(text, true);
            }
            match line.trim() {
                row if decor::is_row(row) => table(row),
                _ => label_spans(&line),
            }
        })
        .collect()
}

/// The row of a table as one line.
fn table(row: &str) -> Vec<Span> {
    let mut out = Vec::new();
    for (i, cell) in decor::table_row(row)
        .unwrap_or_default()
        .into_iter()
        .enumerate()
    {
        if i > 0 {
            out.push(Span::plain(" | "));
        }
        out.extend(cell.runs);
    }
    out
}

/// The style in force while a line is read.
#[derive(Default)]
struct State {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    mono: bool,
    color: Option<Color>,
    size: Option<u32>,
    back: Option<Color>,
    /// The name of the last icon left out.
    icon: Option<String>,
}

/// The longest `<img:...>` tag, in characters.
const MAX_IMAGE: usize = 1024;

/// The largest `<size:N>`, in pixels.
const MAX_SIZE: u32 = 200;

/// The most characters a `<color:...>`, `<size:...>`, or `<back:...>` tag may have.
const MAX_TAG: usize = 64;

/// A style marker that is a pair of characters. `~~` is a wavy underline, drawn straight.
const PAIRS: [&str; 4] = ["__", "~~", "--", "\"\""];

/// The characters a marker, an icon, a link, or an escape starts with.
const STARTS: [char; 8] = ['~', '<', '[', '*', '/', '_', '-', '"'];

impl State {
    /// Reads the first `len` bytes of `tail` (the rest of the line from here), adding its runs
    /// to `out` and changing the state at each marker.
    fn read(&mut self, tail: &str, len: usize, bold_all: bool, out: &mut Vec<Span>) {
        let text = &tail[..len];
        let mut buf = String::new();
        let mut i = 0;
        while i < text.len() {
            // Text up to the next character that can start a marker, an icon, or a link.
            let plain = text[i..].find(STARTS).unwrap_or(text.len() - i);
            if plain > 0 {
                buf.push_str(&text[i..i + plain]);
                i += plain;
                continue;
            }
            let rest = &tail[i..];
            // PlantUML's own set.
            if let Some(c) = rest.strip_prefix('~').and_then(|r| r.chars().next())
                && "_-\"#[]*./<".contains(c)
                && i + 1 < text.len()
            {
                buf.push(c);
                i += 2;
                continue;
            }
            let before = if i == 0 {
                None
            } else {
                text[..i].chars().next_back()
            };
            match icon(rest, before) {
                Some((n, Icon::Char(c))) => {
                    buf.push(c);
                    i += n;
                    continue;
                }
                Some((n, Icon::Named(name))) => {
                    self.icon = Some(name.to_owned());
                    i += n;
                    // One space is enough where the icon was.
                    if buf.ends_with(' ') || (buf.is_empty() && out.is_empty()) {
                        i += usize::from(tail[i..].starts_with(' ') && i < text.len());
                    }
                    continue;
                }
                None => {}
            }
            if let Some((n, shown)) = link(rest).filter(|&(n, _)| n <= text.len() - i) {
                self.push(&mut buf, out);
                let underline = std::mem::replace(&mut self.underline, true);
                self.push(&mut shown.to_owned(), out);
                self.underline = underline;
                i += n;
                continue;
            }
            match self.marker(rest, before, bold_all) {
                Some((n, change)) => {
                    self.push(&mut buf, out);
                    self.apply(change);
                    i += n;
                }
                None => {
                    let c = rest.chars().next().map_or(1, char::len_utf8);
                    buf.push_str(&rest[..c]);
                    i += c;
                }
            }
        }
        self.push(&mut buf, out);
    }

    /// The marker `rest` starts with, its length and what it changes.
    fn marker(&self, rest: &str, before: Option<char>, bold_all: bool) -> Option<(usize, Change)> {
        // An opener has a closer later.
        let closes = |pair: &str| rest[2..].contains(pair);
        if rest.starts_with("**") && (self.bold || closes("**")) {
            return Some((2, Change::Bold(!self.bold)));
        }
        if rest.starts_with("//") && before != Some(':') && (self.italic || closes("//")) {
            return Some((2, Change::Italic(!self.italic)));
        }
        for pair in PAIRS {
            if !rest.starts_with(pair) {
                continue;
            }
            let on = match pair {
                "__" | "~~" => self.underline,
                "--" => self.strike,
                _ => self.mono,
            };
            // An opener has text after it and a closer later; a closer closes.
            let after = &rest[2..];
            let opens = after.chars().next().is_some_and(|c| {
                !c.is_whitespace()
                    && c != '>'
                    && after.get(c.len_utf8()..).is_some_and(|r| r.contains(pair))
            });
            if !on && !opens {
                return None;
            }
            let change = match pair {
                "__" | "~~" => Change::Underline(!on),
                "--" => Change::Strike(!on),
                _ => Change::Mono(!on),
            };
            return Some((2, change));
        }
        if !rest.starts_with('<') {
            return None;
        }
        // Tags are matched in any case.
        let tag = |t: &str| {
            let start = rest.get(..t.len())?;
            start.eq_ignore_ascii_case(t).then_some(t.len())
        };
        if let Some(n) = tag("<b>") {
            return Some((n, Change::Bold(true)));
        }
        if let Some(n) = tag("</b>") {
            return Some((n, Change::Bold(bold_all)));
        }
        if let Some(n) = tag("<i>") {
            return Some((n, Change::Italic(true)));
        }
        if let Some(n) = tag("</i>") {
            return Some((n, Change::Italic(false)));
        }
        if let Some(n) = tag("<u>") {
            return Some((n, Change::Underline(true)));
        }
        if let Some(n) = tag("</u>") {
            return Some((n, Change::Underline(false)));
        }
        if let Some(n) = tag("<s>").or_else(|| tag("<del>")) {
            return Some((n, Change::Strike(true)));
        }
        if let Some(n) = tag("</s>").or_else(|| tag("</del>")) {
            return Some((n, Change::Strike(false)));
        }
        if let Some(n) = tag("</color>").or_else(|| tag("</font>")) {
            return Some((n, Change::Color(None)));
        }
        if let Some(n) = tag("</size>") {
            return Some((n, Change::Size(None)));
        }
        if let Some(n) = tag("</back>") {
            return Some((n, Change::Back(None)));
        }
        // `<font color=red>`: its color, and a tag with none (`<font:courier>`) dropped.
        if tag("<font").is_some_and(|n| rest[n..].starts_with([' ', ':', '>'])) {
            let close = rest
                .char_indices()
                .take(MAX_TAG)
                .find_map(|(i, c)| (c == '>').then_some(i))?;
            let inner = &rest[5..close];
            let color = (inner.to_ascii_lowercase().find("color="))
                .and_then(|i| inner[i + 6..].split_whitespace().next())
                .map(|c| c.trim_matches(['"', '\'']).trim_start_matches('#'))
                .filter(|c| !c.is_empty());
            let change = color.map_or(Change::Nothing, |c| Change::Color(color_of(c)));
            return Some((close + 1, change));
        }
        // `<color:red>`, `<size:14>`, `<back:#ff0>`: the tag, a colon or a space, the value, a
        // `>`. The value is short, so only so far is searched, and a line of unclosed tags stays
        // linear.
        for open in ["<color", "<size", "<back"] {
            let Some(n) = tag(open).filter(|&n| rest[n..].starts_with([' ', ':'])) else {
                continue;
            };
            let close = rest
                .char_indices()
                .take(MAX_TAG)
                .find_map(|(i, c)| (c == '>').then_some(i))?;
            let value = rest[n + 1..close].trim().trim_start_matches('#');
            let change = match open {
                "<color" => Change::Color(color_of(value)),
                // At most the largest theme `fontSize`, so one tag cannot make the drawing
                // billions of pixels wide.
                "<size" => Change::Size(Some(
                    value.parse::<u32>().ok().filter(|n| *n > 0)?.min(MAX_SIZE),
                )),
                _ => Change::Back(color_of(value)),
            };
            return Some((close + 1, change));
        }
        None
    }

    fn apply(&mut self, change: Change) {
        match change {
            Change::Bold(b) => self.bold = b,
            Change::Italic(b) => self.italic = b,
            Change::Underline(b) => self.underline = b,
            Change::Strike(b) => self.strike = b,
            Change::Mono(b) => self.mono = b,
            Change::Color(c) => self.color = c,
            Change::Size(s) => self.size = s,
            Change::Back(c) => self.back = c,
            Change::Nothing => {}
        }
    }

    fn push(&self, buf: &mut String, out: &mut Vec<Span>) {
        if buf.is_empty() {
            return;
        }
        out.push(Span {
            text: std::mem::take(buf),
            bold: self.bold,
            italic: self.italic,
            color: self.color,
            underline: self.underline,
            strike: self.strike,
            size: self.size,
            back: self.back,
            ..Span::default()
        });
    }
}

enum Change {
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Strike(bool),
    Mono(bool),
    Color(Option<Color>),
    Size(Option<u32>),
    Back(Option<Color>),
    Nothing,
}

/// `s` with each literal `\n` made a line break, except inside a formula: `\neq` and `\nu` are
/// TeX commands, not breaks.
pub(crate) fn newlines(s: &str) -> String {
    if !s.contains("\\n") {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    for r in latex_tags(s) {
        out.push_str(&s[at..r.start].replace("\\n", "\n"));
        out.push_str(&s[r.clone()]);
        at = r.end;
    }
    out.push_str(&s[at..].replace("\\n", "\n"));
    out
}

/// Marks every label of a lowered graph as PlantUML text, so `<latex>` tags in it are formulas
/// and `$$` is not, and reports each formula that does not typeset on its body in the source.
pub(crate) fn mark_labels(chart: &mut Flowchart, root: &SyntaxNode) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    each_label(chart, |label, at| {
        label.delim = Delim::Latex;
        if label.has_formula() {
            found.push((label.clone(), at.to_vec()));
        }
    });
    // Compartment rows (class members, state bodies) are read with their node's label delimiters.
    // A row has no range of its own, so its formulas are looked for in the whole source, after
    // the labels have taken the places they are written in.
    let whole = [root.text_range()];
    for cell in chart
        .nodes
        .iter()
        .flat_map(|n| n.sections.iter().flatten().flat_map(|r| &r.cells))
    {
        let label = Label {
            text: cell.clone(),
            markdown: false,
            delim: Delim::Latex,
            ..Label::default()
        };
        if label.has_formula() {
            found.push((label, whole.to_vec()));
        }
    }
    // The document title has no range of its own either, so it is looked for in the whole source.
    chart.title_delim = Delim::Latex;
    if let Some(title) = &chart.title {
        let label = Label {
            text: title.clone(),
            markdown: false,
            delim: Delim::Latex,
            ..Label::default()
        };
        if label.has_formula() {
            found.push((label, whole.to_vec()));
        }
    }
    diagnose(found, root)
}

/// A diagnostic for each formula of `texts` that does not typeset (and without the `math`
/// feature, for each formula), for a kind that keeps its text as plain strings: each text comes
/// with the source ranges it may be written in, and its formulas are found there as written,
/// each taking a place of its own in order.
pub(crate) fn check_texts(
    root: &SyntaxNode,
    texts: impl IntoIterator<Item = (String, Vec<TextRange>)>,
) -> Vec<Diagnostic> {
    let found = texts
        .into_iter()
        .map(|(text, at)| {
            let label = Label {
                text,
                markdown: false,
                delim: Delim::Latex,
                ..Label::default()
            };
            (label, at)
        })
        .filter(|(label, _)| label.has_formula())
        .collect();
    diagnose(found, root)
}

/// Calls `f` with every label of `chart` and the source ranges it may be written in.
fn each_label(chart: &mut Flowchart, mut f: impl FnMut(&mut Label, &[TextRange])) {
    for n in &mut chart.nodes {
        f(&mut n.label, &n.mentions);
    }
    for e in &mut chart.edges {
        let at = [e.range];
        for l in [&mut e.label, &mut e.start_label, &mut e.end_label]
            .into_iter()
            .flatten()
        {
            f(l, &at);
        }
    }
    for s in &mut chart.subgraphs {
        f(&mut s.title, &[s.range]);
    }
    for n in &mut chart.notes {
        f(&mut n.label, &[n.range]);
    }
}

/// A diagnostic for each formula in `labels` that does not typeset (and without the `math`
/// feature, for each formula), on the formula's body where the label's source has it as written.
fn diagnose(labels: Vec<(Label, Vec<TextRange>)>, root: &SyntaxNode) -> Vec<Diagnostic> {
    let src = root.text().to_string();
    let mut used = HashSet::new();
    let mut out = Vec::new();
    for (label, at) in labels {
        let lines = label.text.split('\n').map(crate::flowchart::clean);
        out.extend(crate::flowchart::formula::errors_among(
            &src,
            lines,
            &at,
            &mut used,
            root.text_range(),
            Delim::Latex,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(line: &str) -> Vec<&str> {
        latex_tags(line).into_iter().map(|r| &line[r]).collect()
    }

    #[test]
    fn escapes() {
        for (line, text) in [
            ("~**not bold~**", "**not bold**"),
            ("~__a__", "__a__"),
            ("a ~<b>b", "a <b>b"),
            ("~[[https://a.b text]]", "[[https://a.b text]]"),
            ("~* a", "* a"),
            ("~a ~ b~", "~a ~ b~"),
            ("a ~~ b", "a ~~ b"),
        ] {
            assert_eq!(label_spans(line), [Span::plain(text)], "{line}");
        }
        let spans = label_spans("~**a** **b**");
        assert!(spans.iter().any(|s| s.bold), "{spans:?}");
        assert_eq!(
            first_link("~[[https://a]] [[https://b]]"),
            Some("[[https://b]]")
        );
    }

    #[test]
    fn a_wave_is_an_underline() {
        let spans = label_spans("a ~~wavy~~ b");
        let read: Vec<_> = (spans.iter())
            .map(|s| (s.text.as_str(), s.underline))
            .collect();
        assert_eq!(read, [("a ", false), ("wavy", true), (" b", false)]);
    }

    #[test]
    fn links_show_their_text() {
        let shown = |line: &str| -> Vec<(String, bool)> {
            (styled(line, false).into_iter())
                .map(|r| (r.text, r.underline))
                .collect()
        };
        for (line, text) in [
            ("[[https://a.b/c]]", "https://a.b/c"),
            ("[[https://a.b/c the page]]", "the page"),
            ("[[https://a.b/c{a tooltip} the page]]", "the page"),
            ("[[https://a.b/c {a tooltip}]]", "https://a.b/c"),
            ("[[\"a b.html\" the page]]", "the page"),
            ("[[{a tooltip} the page]]", "the page"),
        ] {
            assert_eq!(shown(line), [(text.to_owned(), true)], "{line}");
        }
        assert_eq!(
            shown("see [[u **docs**]], **now**"),
            [
                ("see ".to_owned(), false),
                ("**docs**".to_owned(), true),
                (", ".to_owned(), false),
                ("now".to_owned(), false),
            ]
        );
        for text in [
            "[[1, 2], [3]]",
            "a[[",
            "[[ ]]",
            "[[{only a tooltip}]]",
            "[[a]",
        ] {
            assert_eq!(shown(text), [(text.to_owned(), false)]);
        }
        // A line of openers is read in linear time.
        let many = "[[a ".repeat(20_000);
        assert_eq!(shown(&many), [(many.clone(), false)]);
    }

    #[test]
    fn finds_closed_tags() {
        assert_eq!(found("a <latex>x</latex> b"), ["<latex>x</latex>"]);
        assert_eq!(
            found("<latex>a</latex>+<latex>b</latex>"),
            ["<latex>a</latex>", "<latex>b</latex>"]
        );
        assert!(found("no formula here").is_empty());
    }

    #[test]
    fn tags_match_in_any_case() {
        assert_eq!(found("<LaTeX>x</LATEX>"), ["<LaTeX>x</LATEX>"]);
    }

    #[test]
    fn unclosed_and_empty_tags_are_text() {
        assert!(found("<latex>x").is_empty());
        assert!(found("x</latex>").is_empty());
        assert!(found("<latex></latex>").is_empty());
        assert!(found("<latex>  </latex>").is_empty());
        assert_eq!(
            found("<latex></latex> <latex>y</latex>"),
            ["<latex>y</latex>"]
        );
        // An unclosed second tag does not touch the first formula.
        assert_eq!(found("<latex>x</latex> <latex>y"), ["<latex>x</latex>"]);
    }

    #[test]
    fn body_is_opaque_up_to_the_first_closing_tag() {
        assert_eq!(
            found("<latex>a<latex>b</latex>c</latex>"),
            ["<latex>a<latex>b</latex>"]
        );
        assert_eq!(found("<latex>$$x$$</latex>"), ["<latex>$$x$$</latex>"]);
    }

    #[test]
    fn other_tags_are_text() {
        assert!(found("<b>x</b> <i>y</i> <mathx>z</mathx>").is_empty());
    }

    #[test]
    fn math_tags_are_formulas() {
        assert_eq!(
            found("a <math>x^2</math> b <MATH>y</Math>"),
            ["<math>x^2</math>", "<MATH>y</Math>"]
        );
        assert_eq!(
            found("<latex>a</latex><math>b</math>"),
            ["<latex>a</latex>", "<math>b</math>"]
        );
    }

    #[test]
    fn each_tag_closes_with_its_own_name() {
        // The body is opaque up to the closing tag of the same name.
        assert_eq!(
            found("<math>a</latex>b</math>"),
            ["<math>a</latex>b</math>"]
        );
        assert_eq!(
            found("<latex>a</math>b</latex>"),
            ["<latex>a</math>b</latex>"]
        );
    }

    #[test]
    fn an_unclosed_tag_leaves_the_other_name_alone() {
        assert_eq!(found("<latex>x <math>y</math>"), ["<math>y</math>"]);
        assert!(found("<math>x").is_empty());
        assert!(found("<math></math>").is_empty());
        assert!(found("<math> </math>").is_empty());
    }

    /// Many unclosed tags are scanned once, not once per tag: this was quadratic (50000 tags
    /// took over two minutes). The bound is generous; the quadratic scan misses it by far.
    #[test]
    fn many_unclosed_tags_are_scanned_in_linear_time() {
        use std::time::Duration;
        let start = cpu_time::ThreadTime::now();
        assert!(found(&"<latex>x ".repeat(50_000)).is_empty());
        assert!(found(&"<math>x ".repeat(50_000)).is_empty());
        assert!(found(&"<latex>a <math>b ".repeat(50_000)).is_empty());
        // Another name's formula after the unclosed ones is still found.
        let line = format!("{}<math>y</math>", "<latex>".repeat(50_000));
        assert_eq!(found(&line), ["<math>y</math>"]);
        // Another name's closer does not close a tag.
        assert!(found(&"<latex>a</math> ".repeat(50_000)).is_empty());
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn a_closed_tag_after_many_blank_ones_is_found() {
        let line = format!("{}<latex>x</latex>", "<latex> </latex>".repeat(1_000));
        assert_eq!(found(&line), ["<latex>x</latex>"]);
    }

    #[test]
    fn multibyte_text_keeps_offsets() {
        let line = "\u{e9}\u{e9} <latex>\\alpha</latex> \u{e9}";
        assert_eq!(found(line), ["<latex>\\alpha</latex>"]);
    }

    #[cfg(feature = "math")]
    #[test]
    fn runs_split_text_and_formulas() {
        let r = runs("see <latex>x^2</latex> and <LATEX>y</LATEX>!");
        let shown: Vec<(&str, bool)> = r.iter().map(|s| (s.text.as_str(), s.math)).collect();
        assert_eq!(
            shown,
            [
                ("see ", false),
                ("<latex>x^2</latex>", true),
                (" and ", false),
                ("<LATEX>y</LATEX>", true),
                ("!", false),
            ]
        );
        assert_eq!(r[1].formula().as_deref(), Some("x^2"));
        assert_eq!(r[3].formula().as_deref(), Some("y"));
    }

    #[cfg(feature = "math")]
    #[test]
    fn dollars_are_not_math_here() {
        let r = runs("$$x$$");
        assert_eq!(r.len(), 1);
        assert!(!r[0].math);
    }

    #[cfg(feature = "math")]
    #[test]
    fn math_runs_are_asciimath() {
        let r = runs("a <math>x^2</math> <latex>y</latex>");
        assert_eq!(r[1].formula().as_deref(), Some("x^2"));
        assert!(r[1].is_asciimath());
        assert!(!r[3].is_asciimath());
        assert!(r[1].typeset().unwrap().is_ok());
    }

    #[test]
    fn font_tags() {
        let red = Some(Color::rgb(0xff0000));
        let shown = |line: &str| -> Vec<(String, Option<Color>)> {
            (styled(line, false).into_iter())
                .map(|r| (r.text, r.color))
                .collect()
        };
        for tag in [
            "<font color=red>",
            "<FONT COLOR=\"red\">",
            "<font size=3 color='red'>",
        ] {
            assert_eq!(
                shown(&format!("{tag}a</font> b")),
                [("a".to_owned(), red), (" b".to_owned(), None)]
            );
        }
        assert_eq!(shown("<font:courier>a</font>"), [("a".to_owned(), None)]);
        assert_eq!(shown("<fonts>a"), [("<fonts>a".to_owned(), None)]);
    }

    #[test]
    fn value_tags_are_short() {
        let text = |line: &str| -> String {
            styled(line, false)
                .iter()
                .map(|r| r.text.as_str())
                .collect()
        };
        let r = styled("<color:red>a</color>", false);
        assert_eq!(
            (r[0].text.as_str(), r[0].color),
            ("a", Some(Color::rgb(0xff0000)))
        );
        // A tag with no `>` near it is text, so a line of them is read once.
        let long = format!("<color:{}>a", "x".repeat(MAX_TAG));
        assert_eq!(text(&long), long);
        let r = styled("<size:4000000000>a", false);
        assert_eq!(r[0].size, Some(MAX_SIZE));
        let many = "<size:".repeat(50_000);
        assert_eq!(text(&many), many);
    }

    #[test]
    fn markers_are_read_in_the_middle_of_text() {
        let runs = |line: &str| -> Vec<String> {
            (styled(line, false).into_iter()).map(|r| r.text).collect()
        };
        for marked in [
            "**b**",
            "//b//",
            "__b__",
            "~~b~~",
            "--b--",
            "\"\"b\"\"",
            "<B>b</B>",
            "<Color red>b</COLOR>",
            "<size:9>b</size>",
            "<back:red>b</back>",
            "[[b]]",
        ] {
            assert_eq!(runs(&format!("é a{marked}c é")), ["é a", "b", "c é"]);
        }
        for (line, text) in [
            ("a<U+2713>b", "a\u{2713}b"),
            ("a <&key> b", "a b"),
            ("a~*b", "a*b"),
            ("a*b/c_d-e\"f<g[h", "a*b/c_d-e\"f<g[h"),
        ] {
            assert_eq!(runs(line), [text]);
        }
    }

    /// Text with no marker is copied, not tried against each marker at each character.
    #[test]
    fn long_plain_text_is_read_fast() {
        let long = "plain text, 1 2 3. ".repeat(200_000);
        let start = cpu_time::ThreadTime::now();
        assert_eq!(label_spans(&long), [Span::plain(&long)]);
        let many = "a<b-c*d/e ".repeat(100_000);
        assert_eq!(label_spans(&many), [Span::plain(&many)]);
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    }

    #[test]
    fn tags_before_non_ascii_text_are_read() {
        let text = |line: &str| -> String {
            styled(line, false)
                .iter()
                .map(|r| r.text.as_str())
                .collect()
        };
        // Byte 8 of the rest falls inside a multi-byte character after each tag.
        let r = styled("<b>日本語</b> and <i>ok</i>", false);
        assert_eq!(text("<b>日本語</b> and <i>ok</i>"), "日本語 and ok");
        assert!(r[0].bold && r[0].text == "日本語");
        assert_eq!(text("<u>é😀x</u>"), "é😀x");
        assert_eq!(text("x</b>é😀"), "xé😀");
    }

    #[test]
    fn statement_punctuation_in_a_formula_is_not_the_statements() {
        assert_eq!(find_outside("a -> b", "->"), Some(2));
        assert_eq!(find_outside("<math>a->b</math> -> c", "->"), Some(18));
        assert_eq!(find_outside("<math>a->b</math>", "->"), None);
        // An unclosed tag is text.
        assert_eq!(find_outside("<math>a->b", "->"), Some(7));
        assert_eq!(
            split_outside("a, <math>f(x,y)</math>, b", ','),
            ["a", " <math>f(x,y)</math>", " b"]
        );
        assert_eq!(split_outside("", ','), [""]);
        assert_eq!(
            split_outside("<latex>a,b</latex>,<math>,</math>,,<math>c,", ','),
            ["<latex>a,b</latex>", "<math>,</math>", "", "<math>c", ""]
        );
        // A formula's body runs to the first closing tag.
        assert_eq!(
            split_outside("<math>x, y <math>a,b</math>,c", ','),
            ["<math>x, y <math>a,b</math>", "c"]
        );
        // One pass over a long line.
        let long = vec!["a"; 200_000].join(",");
        let start = cpu_time::ThreadTime::now();
        assert_eq!(split_outside(&long, ',').len(), 200_000);
        assert_eq!(
            find_outside(&long.replace(',', "<math>,</math>"), ","),
            None
        );
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        // A caption's `:` is outside the formula.
        let (head, caption) = super::super::lines::caption("x : <latex>a: b</latex>");
        assert_eq!(
            (head, caption.as_deref()),
            ("x", Some("<latex>a: b</latex>"))
        );
        let (head, caption) = super::super::lines::caption("<latex>a: b</latex>");
        assert_eq!((head, caption.as_deref()), ("<latex>a: b</latex>", None));
    }

    #[test]
    fn backslash_n_breaks_lines_outside_formulas() {
        assert_eq!(newlines("a\\nb"), "a\nb");
        assert_eq!(
            newlines("a\\n<latex>x \\neq y</latex>\\nb"),
            "a\n<latex>x \\neq y</latex>\nb"
        );
        assert_eq!(newlines("<latex>a\\nb"), "<latex>a\nb");
        assert_eq!(
            newlines("a\\n<math>x \\n y</math>"),
            "a\n<math>x \\n y</math>"
        );
        assert_eq!(newlines("plain"), "plain");
    }
}
