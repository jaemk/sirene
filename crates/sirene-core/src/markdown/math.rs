//! Formulas in Markdown, found beside the diagram blocks (MARKDO-5): fenced blocks named `math`,
//! `latex`, or `tex`, `$$...$$` display blocks, and inline `$...$`.

use std::ops::Range;

use super::{Block, Fenced, diagram_block, fence_end, fenced, info_word, lines};
use super::{list_item, quotes, spaces};
use crate::diagram::{self, Lang, Lowered};

/// How a formula is written.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MathKind {
    /// A fenced block named `math`, `latex`, or `tex`: a TeX source, in display style.
    Fenced,
    /// `$$...$$`, in display style.
    Display,
    /// `$...$`, in text style.
    Inline,
}

/// One formula of a Markdown file.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathBlock {
    /// The formula as the typesetter reads it: for a fenced block the TeX source (with any
    /// `$$`, `\[`, or document around it), otherwise the text between the delimiters, with its
    /// lines joined by `\n` and the blockquote markers and list indentation of each taken off.
    pub source: String,
    pub kind: MathKind,
    /// The Markdown line of the first line of `source`, from 1.
    pub line: usize,
    range: Range<usize>,
    /// The columns before each line of `source` in its Markdown line, in characters.
    strips: Vec<usize>,
    /// The columns of a line `strips` has no entry for.
    indent: usize,
}

impl MathBlock {
    /// The formula's byte range in the Markdown: its fences, or its delimiters, included.
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Where a position in [`MathBlock::source`] (line and column from 1) is in the Markdown.
    pub fn position(&self, line: usize, col: usize) -> (usize, usize) {
        let at = line.saturating_sub(1);
        let strip = self.strips.get(at).copied().unwrap_or(self.indent);
        (self.line + at, col + strip)
    }

    /// The formula lowered: its equation and the problems found reading it, with positions in
    /// [`MathBlock::source`].
    pub fn lower(&self) -> Lowered {
        match self.kind {
            MathKind::Fenced => diagram::lower_as(&self.source, Some(Lang::Latex)),
            MathKind::Display => diagram::lower_formula(&self.source, false),
            MathKind::Inline => diagram::lower_formula(&self.source, true),
        }
    }
}

/// A diagram or a formula of a Markdown file.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Diagram(Block),
    Math(MathBlock),
}

impl Part {
    /// The part's byte range in the Markdown.
    pub fn range(&self) -> Range<usize> {
        match self {
            Part::Diagram(b) => b.range(),
            Part::Math(m) => m.range(),
        }
    }

    /// The text the part is read from: [`Block::code`] or [`MathBlock::source`].
    pub fn code(&self) -> &str {
        match self {
            Part::Diagram(b) => &b.code,
            Part::Math(m) => &m.source,
        }
    }

    /// The language [`Part::code`] is in: [`Lang::Latex`] for a formula.
    pub fn lang(&self) -> Lang {
        match self {
            Part::Diagram(b) => b.lang,
            Part::Math(_) => Lang::Latex,
        }
    }

    /// Where a position in [`Part::code`] (line and column from 1) is in the Markdown.
    pub fn position(&self, line: usize, col: usize) -> (usize, usize) {
        match self {
            Part::Diagram(b) => b.position(line, col),
            Part::Math(m) => m.position(line, col),
        }
    }

    /// The part lowered in its language, with positions in [`Part::code`]. A PlantUML block's
    /// `!include`s are not read; use [`lower_in`](crate::diagram::lower_in) for those.
    pub fn lower(&self) -> Lowered {
        match self {
            Part::Diagram(b) => diagram::lower_as(&b.code, Some(b.lang)),
            Part::Math(m) => m.lower(),
        }
    }
}

/// The diagram blocks and formulas in `src`, in source order and not overlapping (MARKDO-5).
/// Math is not read inside a fenced block of any language, an indented code block, or a code
/// span.
pub fn parts(src: &str) -> Vec<Part> {
    let lines = lines(src);
    let offset = |i: usize| lines.get(i).map_or(src.len(), |(at, _)| *at);
    let mut covered = vec![false; lines.len()];
    let mut out = Vec::new();
    for b in fenced(src) {
        let end = match b.close {
            Some(j) => j + 1,
            None if b.stop != usize::MAX => b.stop,
            None => lines.len(),
        };
        for c in covered.iter_mut().take(end).skip(b.open) {
            *c = true;
        }
        if b.lang.is_some() {
            out.extend(diagram_block(b, &offset).map(Part::Diagram));
        } else if info_word(&b.info).is_some_and(|w| matches!(w.as_str(), "math" | "latex" | "tex"))
        {
            out.push(Part::Math(fenced_math(b, &offset)));
        }
    }
    text(&lines, &covered, &mut out);
    out.sort_by_key(|p| p.range().start);
    out
}

fn fenced_math(b: Fenced, offset: &impl Fn(usize) -> usize) -> MathBlock {
    let (_, end) = fence_end(&b, offset);
    MathBlock {
        source: b.code,
        kind: MathKind::Fenced,
        line: b.open + 2,
        range: b.runs.0..end.max(b.runs.0),
        strips: b.strips,
        indent: b.indent,
    }
}

/// A line of a paragraph.
struct Line<'a> {
    /// The line after its container's markers and indentation.
    text: &'a str,
    /// Where `text` starts in the Markdown.
    at: usize,
    /// The characters before `text` on its Markdown line.
    strip: usize,
    /// The Markdown line, from 1.
    line: usize,
}

/// Finds the formulas of the paragraphs outside the `covered` lines.
fn text(lines: &[(usize, &str)], covered: &[bool], out: &mut Vec<Part>) {
    let mut para: Vec<Line> = Vec::new();
    // The content columns of the open list items, and the blockquote depth they are in.
    let mut items: Vec<usize> = Vec::new();
    let mut depth = 0;
    // The end of the open HTML block, whose lines are not read.
    let mut html: Option<HtmlEnd> = None;
    for (i, &(at, line)) in lines.iter().enumerate() {
        if covered.get(i).copied().unwrap_or(false) {
            flush(&mut para, out);
            html = None;
            continue;
        }
        let (q, qlen) = quotes(line, usize::MAX);
        if q != depth {
            items.clear();
            depth = q;
            flush(&mut para, out);
            html = None;
        }
        let rest = &line[qlen..];
        if rest.trim().is_empty() {
            flush(&mut para, out);
            if html == Some(HtmlEnd::Blank) {
                html = None;
            }
            continue;
        }
        if let Some(end) = html {
            if end.ends(rest) {
                html = None;
            }
            continue;
        }
        let mut pos = spaces(rest);
        while items.last().is_some_and(|col| pos < *col) {
            items.pop();
        }
        let mut base = items.last().copied().unwrap_or(0);
        while pos - base <= 3
            && let Some(col) = list_item(&rest[pos..])
        {
            flush(&mut para, out);
            base = pos + col;
            items.push(base);
            pos = base + spaces(&rest[base..]);
        }
        let t = rest[pos..].trim_end();
        // Indented code, unless it continues a paragraph.
        if pos - base >= 4 && para.is_empty() {
            continue;
        }
        if pos - base <= 3
            && let Some(end) = html_start(t, para.is_empty())
        {
            flush(&mut para, out);
            if !end.ends(t) {
                html = Some(end);
            }
            continue;
        }
        if is_break(t) {
            flush(&mut para, out);
            continue;
        }
        let heading = heading(t);
        if heading {
            flush(&mut para, out);
        }
        para.push(Line {
            text: t,
            at: at + qlen + pos,
            strip: line[..qlen + pos].chars().count(),
            line: i + 1,
        });
        if heading {
            flush(&mut para, out);
        }
    }
    flush(&mut para, out);
}

/// How a CommonMark HTML block ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HtmlEnd {
    /// On a line that holds this text (lowercase, matched without case).
    Contains(&'static str),
    /// Before a blank line (types 6 and 7).
    Blank,
}

impl HtmlEnd {
    /// Whether the line `t` ends the block (and is its last line).
    fn ends(self, t: &str) -> bool {
        match self {
            HtmlEnd::Contains(end) => t.to_ascii_lowercase().contains(end),
            HtmlEnd::Blank => false,
        }
    }
}

/// The tag names of HTML block type 6.
const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// The end of the CommonMark HTML block that the line `t` (its indentation taken off) starts,
/// if it starts one. Type 7 (any other tag alone on its line) does not interrupt a paragraph, so
/// it is tried only when `para_empty`.
fn html_start(t: &str, para_empty: bool) -> Option<HtmlEnd> {
    let rest = t.strip_prefix('<')?;
    if rest.starts_with("!--") {
        return Some(HtmlEnd::Contains("-->"));
    }
    if rest.starts_with('?') {
        return Some(HtmlEnd::Contains("?>"));
    }
    if rest.starts_with("![CDATA[") {
        return Some(HtmlEnd::Contains("]]>"));
    }
    if rest
        .strip_prefix('!')
        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphabetic()))
    {
        return Some(HtmlEnd::Contains(">"));
    }
    let (closing, name_at) = match rest.strip_prefix('/') {
        Some(r) => (true, r),
        None => (false, rest),
    };
    let len = name_at
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    let name = name_at[..len].to_ascii_lowercase();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let after = &name_at[len..];
    let ends_name = |a: &str| a.is_empty() || a.starts_with([' ', '\t', '>']);
    if !closing {
        let end = match name.as_str() {
            "script" => Some("</script>"),
            "pre" => Some("</pre>"),
            "style" => Some("</style>"),
            "textarea" => Some("</textarea>"),
            _ => None,
        };
        if let Some(end) = end
            && ends_name(after)
        {
            return Some(HtmlEnd::Contains(end));
        }
    }
    if BLOCK_TAGS.contains(&name.as_str()) && (ends_name(after) || after.starts_with("/>")) {
        return Some(HtmlEnd::Blank);
    }
    let raw = matches!(name.as_str(), "script" | "pre" | "style" | "textarea");
    if para_empty && !raw && tag_alone(after, closing) {
        return Some(HtmlEnd::Blank);
    }
    None
}

/// Whether `after`, the text after a tag name, completes an open tag (attributes, an optional
/// `/`, and `>`) or, when `closing`, a closing tag, followed only by whitespace.
fn tag_alone(after: &str, closing: bool) -> bool {
    let b = after.as_bytes();
    let ws = |b: &[u8], p: usize| {
        b[p.min(b.len())..]
            .iter()
            .take_while(|c| matches!(c, b' ' | b'\t'))
            .count()
    };
    let mut p = 0;
    if !closing {
        loop {
            let w = ws(b, p);
            let q = p + w;
            let name = b
                .get(q)
                .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, b'_' | b':'));
            if w == 0 || !name {
                break;
            }
            p = q + b[q..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b':' | b'-'))
                .count();
            let q = p + ws(b, p);
            if b.get(q) != Some(&b'=') {
                continue;
            }
            let v = q + 1 + ws(b, q + 1);
            p = match b.get(v) {
                Some(&quote @ (b'"' | b'\'')) => {
                    match b[v + 1..].iter().position(|c| *c == quote) {
                        Some(n) => v + 1 + n + 1,
                        None => return false,
                    }
                }
                Some(_) => {
                    let n = b[v..]
                        .iter()
                        .take_while(|c| {
                            !matches!(c, b' ' | b'\t' | b'"' | b'\'' | b'=' | b'<' | b'>' | b'`')
                        })
                        .count();
                    if n == 0 {
                        return false;
                    }
                    v + n
                }
                None => return false,
            };
        }
    }
    p += ws(b, p);
    if !closing && b.get(p) == Some(&b'/') {
        p += 1;
    }
    b.get(p) == Some(&b'>') && b[p + 1..].iter().all(|c| matches!(c, b' ' | b'\t'))
}

/// Whether `t` is a thematic break or a setext heading's underline.
fn is_break(t: &str) -> bool {
    let t = t.trim();
    let Some(c) = t
        .chars()
        .next()
        .filter(|c| matches!(c, '-' | '*' | '_' | '='))
    else {
        return false;
    };
    let marks = t.chars().filter(|x| *x == c).count();
    t.chars().all(|x| x == c || x == ' ' || x == '\t') && (marks >= 3 || (c == '=' && marks >= 1))
}

/// Whether `t` is an ATX heading (one to six `#` and a space).
fn heading(t: &str) -> bool {
    let hashes = t.len() - t.trim_start_matches('#').len();
    (1..=6).contains(&hashes) && (t.len() == hashes || t[hashes..].starts_with([' ', '\t']))
}

fn flush(para: &mut Vec<Line>, out: &mut Vec<Part>) {
    if !para.is_empty() {
        scan(para, out);
        para.clear();
    }
}

/// The number of `c` bytes at `at`.
fn run(b: &[u8], at: usize, c: u8) -> usize {
    b[at..].iter().take_while(|x| **x == c).count()
}

/// Finds the code spans, `$$...$$`, and `$...$` of one paragraph, in order.
fn scan(para: &[Line], out: &mut Vec<Part>) {
    let mut text = String::new();
    let mut starts = Vec::with_capacity(para.len());
    for (k, l) in para.iter().enumerate() {
        if k > 0 {
            text.push('\n');
        }
        starts.push(text.len());
        text.push_str(l.text);
    }
    let b = text.as_bytes();
    let ticks = Ticks::new(b);
    let mut p = 0;
    // The byte before which no inline formula opens: a scan for a closer ended there.
    let mut dead = 0;
    while p < b.len() {
        match b[p] {
            b'\\' => p += if escapes(b, p) { 2 } else { 1 },
            b'`' => p = ticks.skip_code(b, p),
            b'$' => {
                let n = run(b, p, b'$');
                if n == 2
                    && let Some(q) = display_close(b, &ticks, p + 2)
                    && !text[p + 2..q].trim().is_empty()
                {
                    emit(
                        MathKind::Display,
                        para,
                        &starts,
                        &text,
                        p..q + 2,
                        p + 2..q,
                        out,
                    );
                    p = q + 2;
                } else if n == 1 && p >= dead {
                    match inline_close(&text, &ticks, p) {
                        Ok(q) => {
                            emit(
                                MathKind::Inline,
                                para,
                                &starts,
                                &text,
                                p..q + 1,
                                p + 1..q,
                                out,
                            );
                            p = q + 1;
                        }
                        Err(scanned) => {
                            // A closer valid for a later `$` is valid for this one, so no `$`
                            // before where this scan ended has one (a scan per `$` is quadratic).
                            dead = scanned.unwrap_or(dead);
                            p += n;
                        }
                    }
                } else {
                    p += n;
                }
            }
            _ => p += 1,
        }
    }
}

/// Whether the backslash at `at` escapes the (ASCII punctuation) byte after it.
fn escapes(b: &[u8], at: usize) -> bool {
    b.get(at + 1).is_some_and(u8::is_ascii_punctuation)
}

/// The backtick runs of a paragraph: the starts of its whole runs, by length, in order. A code
/// span's closer is found in it by a binary search, not a scan to the paragraph's end (LANGS-8).
struct Ticks(std::collections::HashMap<usize, Vec<usize>>);

impl Ticks {
    fn new(b: &[u8]) -> Ticks {
        let mut runs: std::collections::HashMap<usize, Vec<usize>> = Default::default();
        let mut q = 0;
        while q < b.len() {
            let m = run(b, q, b'`');
            if m > 0 {
                runs.entry(m).or_default().push(q);
                q += m;
            } else {
                q += 1;
            }
        }
        Ticks(runs)
    }

    /// Where the backticks at `at` leave off: after the code span they open, or after the run
    /// when no run of the same length closes it.
    fn skip_code(&self, b: &[u8], at: usize) -> usize {
        let n = run(b, at, b'`');
        self.code_span_end(at + n, n).unwrap_or(at + n)
    }

    /// Where a code span opened by a run of `n` backticks ends, searching from `from` (just after
    /// a whole run): just after the next run of exactly `n`.
    fn code_span_end(&self, from: usize, n: usize) -> Option<usize> {
        let starts = self.0.get(&n)?;
        let k = starts.partition_point(|s| *s < from);
        starts.get(k).map(|s| s + n)
    }
}

/// The start of the `$$` that closes a display formula whose body starts at `from`.
fn display_close(b: &[u8], ticks: &Ticks, from: usize) -> Option<usize> {
    let mut q = from;
    while q < b.len() {
        match b[q] {
            b'\\' => q += if escapes(b, q) { 2 } else { 1 },
            b'`' => q = ticks.skip_code(b, q),
            b'$' if b.get(q + 1) == Some(&b'$') => return Some(q),
            _ => q += 1,
        }
    }
    None
}

/// The position of the `$` that closes the inline formula opened by the one at `open`, by
/// GitHub's rules: the opening `$` is not followed by whitespace, the closing one is not
/// preceded by whitespace nor followed by a digit, and the formula stays on one line.
///
/// An error is `None` when `open` cannot open a formula, and otherwise the byte the search ended at
/// (the end of the line) without finding a closer.
fn inline_close(text: &str, ticks: &Ticks, open: usize) -> Result<usize, Option<usize>> {
    let b = text.as_bytes();
    if text[open + 1..]
        .chars()
        .next()
        .is_none_or(char::is_whitespace)
    {
        return Err(None);
    }
    let mut q = open + 1;
    while q < b.len() {
        match b[q] {
            b'\\' => q += if escapes(b, q) { 2 } else { 1 },
            b'`' => q = ticks.skip_code(b, q),
            b'\n' => return Err(Some(q)),
            b'$' => {
                let before = text[..q]
                    .chars()
                    .next_back()
                    .is_some_and(|c| !c.is_whitespace());
                let digit = b.get(q + 1).is_some_and(u8::is_ascii_digit);
                if before && !digit {
                    return Ok(q);
                }
                q += 1;
            }
            _ => q += 1,
        }
    }
    Err(Some(b.len()))
}

/// The paragraph line that holds byte `at` of the joined text.
fn line_of(starts: &[usize], at: usize) -> usize {
    starts.partition_point(|s| *s <= at).saturating_sub(1)
}

/// Adds the formula whose body is `text[body]` and whose delimiters end at `outer`.
fn emit(
    kind: MathKind,
    para: &[Line],
    starts: &[usize],
    text: &str,
    outer: Range<usize>,
    body: Range<usize>,
    out: &mut Vec<Part>,
) {
    let source = &text[body.clone()];
    let k = line_of(starts, body.start);
    let Some(first) = para.get(k) else {
        return;
    };
    let md = |at: usize| {
        let k = line_of(starts, at);
        para.get(k).map_or(0, |l| l.at + at - starts[k])
    };
    let mut strips = vec![first.strip + text[starts[k]..body.start].chars().count()];
    for j in 1..=source.matches('\n').count() {
        strips.push(para.get(k + j).map_or(0, |l| l.strip));
    }
    out.push(Part::Math(MathBlock {
        source: source.to_owned(),
        kind,
        line: first.line,
        range: md(outer.start)..md(outer.end),
        strips,
        indent: 0,
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(src: &str) -> Vec<String> {
        parts(src)
            .into_iter()
            .filter_map(|p| match p {
                Part::Math(m) => Some(m.source),
                Part::Diagram(_) => None,
            })
            .collect()
    }

    #[test]
    fn code_spans_close_on_the_next_run_of_their_length() {
        let ticks = Ticks::new(b"a `` b ``` c `` d");
        assert_eq!(ticks.code_span_end(4, 2), Some(15));
        assert_eq!(ticks.code_span_end(15, 2), None);
        assert_eq!(ticks.code_span_end(0, 1), None);
        // A `$` in a code span is not a formula; an unclosed run is text.
        assert_eq!(sources("`` $a$ `` and ``` $b$"), ["b"]);
        assert_eq!(sources("\\``$a$` $c$"), ["c"]);
    }

    #[test]
    fn html_blocks_are_not_read() {
        // A comment, to its `-->`, across blank lines.
        assert_eq!(
            sources("# Notes\n\n<!--\nOld: $x_1$ per unit.\n\n$y$\n-->\n$z$\n"),
            ["z"]
        );
        assert_eq!(sources("<!-- $a$ -->\n$b$\n"), ["b"]);
        // Types 1, 3, 4, and 5, to their end text.
        assert_eq!(sources("<PRE>\n$a$\n\n$b$\n</pre> $c$\n$d$\n"), ["d"]);
        assert_eq!(sources("<?x\n$a$\n?>\n<!DOCTYPE\n$b$ >\n$c$\n"), ["c"]);
        assert_eq!(sources("<![CDATA[\n$a$\n]]>\n$b$\n"), ["b"]);
        // Type 6 to a blank line; it interrupts a paragraph.
        assert_eq!(
            sources("$a$\n<div class=\"x\">\n$b$\n\n$c$\n</details>\n$d$\n"),
            ["a", "c"]
        );
        // Type 7: a tag alone on its line, not interrupting a paragraph.
        assert_eq!(sources("<span a=1 b='2' c>\n$a$\n\n$b$\n"), ["b"]);
        assert_eq!(sources("$a$\n<span>\n$b$\n"), ["a", "b"]);
        assert_eq!(sources("</custom-tag >\n$a$\n\n$b$\n"), ["b"]);
        // Inline HTML and autolinks open a paragraph; indented tags are code.
        assert_eq!(sources("<b>$a$</b>\n"), ["a"]);
        assert_eq!(sources("<https://x.y>\n$a$\n"), ["a"]);
        assert_eq!(sources("<span a=>\n$a$\n"), ["a"]);
        // In a blockquote and a list item; the quote's end ends the block.
        assert_eq!(sources("> <!--\n> $a$\n$b$\n"), ["b"]);
        assert_eq!(sources("- <div>\n  $a$\n\n- $b$\n"), ["b"]);
    }

    #[test]
    fn html_blocks_keep_later_formulas_in_place() {
        let src = "<!--\n$x_1$\n-->\n\n$$y$$\n";
        let found: Vec<_> = parts(src)
            .into_iter()
            .map(|p| match p {
                Part::Math(m) => Some((m.line, m.kind)),
                Part::Diagram(_) => None,
            })
            .collect();
        assert_eq!(found, [Some((5, MathKind::Display))]);
    }

    #[test]
    fn unmatched_backtick_runs_are_linear() {
        // Runs of distinct lengths never close each other (LANGS-8): one paragraph of 1..1200.
        let mut src = String::new();
        for n in 1..1200 {
            src.push_str(&"`".repeat(n));
            src.push(' ');
        }
        src.push_str("$x$\n");
        let start = cpu_time::ThreadTime::now();
        assert_eq!(sources(&src), ["x"]);
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    }
}
