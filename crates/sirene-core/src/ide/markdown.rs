//! Editing support in Markdown (LSP-10): each diagram block and formula (MARKDO-5) is read on its
//! own, in its language, and the answers are moved back into the Markdown. Names belong to the
//! block that defines them.

use std::ops::Range;
use std::path::Path;

use rowan::{TextRange, TextSize};

use super::{Completion, CompletionKind, Hover, Items, Symbol, floor, word_start};
use crate::Error;
use crate::diagnostic::Diagnostic;
use crate::diagram::{self, Lang};
use crate::highlight::{self, Class};
use crate::markdown::{self, Part};

/// The info words a fence can name, for completion after its backticks or tildes.
const INFO: &[(&str, &str)] = &[
    ("mermaid", "A Mermaid diagram"),
    ("dot", "A Graphviz DOT graph"),
    ("graphviz", "A Graphviz DOT graph"),
    ("plantuml", "A PlantUML diagram"),
    ("puml", "A PlantUML diagram"),
    ("math", "A formula, in TeX"),
    ("latex", "A formula, in TeX"),
    ("tex", "A formula, in TeX"),
];

/// A diagram block or formula of a Markdown text.
struct Embed {
    /// The text it is read from.
    code: String,
    /// The language it is read as: a block's, or TeX for a formula.
    lang: Lang,
    /// Its range in the Markdown, fences or delimiters included.
    range: Range<usize>,
    /// For each line of `code`: where it starts in `code`, where in the Markdown, and its length.
    lines: Vec<(usize, usize, usize)>,
    part: Part,
}

impl Embed {
    fn new(md: &str, md_lines: &[usize], part: Part) -> Embed {
        let (code, lang) = match &part {
            Part::Diagram(b) => (b.code.clone(), b.lang),
            Part::Math(m) => (m.source.clone(), Lang::Latex),
        };
        let mut lines = Vec::new();
        let mut at = 0;
        for (k, text) in code.split('\n').enumerate() {
            let (line, col) = match &part {
                Part::Diagram(b) => b.position(k + 1, 1),
                Part::Math(m) => m.position(k + 1, 1),
            };
            // The Markdown line holds the code line after `col - 1` characters of markers.
            let start = md_lines.get(line - 1).map(|&s| {
                let rest = &md[s..];
                let rest_start = s + (rest.len() - rest.trim_start_matches('\u{feff}').len());
                let skip = md[rest_start..]
                    .char_indices()
                    .nth(col - 1)
                    .map_or(md.len() - rest_start, |(i, _)| i);
                rest_start + skip
            });
            if let Some(start) = start
                && md.get(start..start + text.len()) == Some(text)
            {
                lines.push((at, start, text.len()));
            }
            at += text.len() + 1;
        }
        // A last empty line is the closing fence's, or the line that ended the block, unless it
        // is blank: an unclosed block at the end of the text.
        if let Some(&(_, start, 0)) = lines.last() {
            let end = md[start..].find('\n').map_or(md.len(), |i| start + i);
            if !md[start..end].trim().is_empty() {
                lines.pop();
            }
        }
        Embed {
            code,
            lang,
            range: part.range(),
            lines,
            part,
        }
    }

    /// The offset in `code` of the Markdown offset `at`, when the code holds it.
    fn inner(&self, at: usize) -> Option<usize> {
        self.lines
            .iter()
            .find(|(_, start, len)| *start <= at && at <= start + len)
            .map(|(code, start, _)| code + (at - start))
    }

    /// The Markdown offset of the offset `at` in `code`.
    fn outer(&self, at: usize) -> usize {
        let i = self.lines.partition_point(|(code, _, _)| *code <= at);
        match i.checked_sub(1).and_then(|i| self.lines.get(i)) {
            Some((code, start, len)) => start + (at - code).min(*len),
            None => self.range.start,
        }
    }

    fn outer_range(&self, r: Range<usize>) -> Range<usize> {
        self.outer(r.start)..self.outer(r.end)
    }
}

/// The diagram blocks and formulas of `md`.
fn embeds(md: &str) -> Vec<Embed> {
    let mut md_lines = vec![0];
    md_lines.extend(md.match_indices('\n').map(|(i, _)| i + 1));
    markdown::parts(md)
        .into_iter()
        .map(|part| Embed::new(md, &md_lines, part))
        .collect()
}

/// The block or formula holding `offset`, and the offset in its code.
fn at(md: &str, offset: usize) -> Option<(Embed, usize)> {
    let offset = floor(md, offset);
    embeds(md)
        .into_iter()
        .find_map(|e| e.inner(offset).map(|inner| (e, inner)))
}

/// The items that fit at `offset` in the Markdown `md` (LSP-2): in a block or formula, its own;
/// after an opening fence's backticks or tildes, the info words sirene reads.
pub fn complete(md: &str, offset: usize) -> Vec<Completion> {
    let offset = floor(md, offset);
    if let Some(items) = info_words(md, offset) {
        return items;
    }
    let Some((e, inner)) = at(md, offset) else {
        return Vec::new();
    };
    super::complete(&e.code, inner, Some(e.lang))
        .into_iter()
        .map(|c| Completion {
            replace: e.outer_range(c.replace.clone()),
            ..c
        })
        .collect()
}

/// The info words, when `offset` is in the word after an opening fence.
fn info_words(md: &str, offset: usize) -> Option<Vec<Completion>> {
    let line_start = md[..offset].rfind('\n').map_or(0, |i| i + 1);
    let start = word_start(md, offset);
    let before = md[line_start..start].trim_start_matches([' ', '>', '\u{feff}']);
    let fence = before.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let run = before.trim_end().trim_start_matches(fence);
    if before.trim_end().len() - run.len() < 3 || !run.is_empty() {
        return None;
    }
    // Not a closing fence: no block that began on an earlier line holds the line.
    if embeds(md)
        .iter()
        .any(|e| e.range.start < line_start && line_start < e.range.end)
    {
        return None;
    }
    let mut items = Items::new(md, start..offset);
    for (word, detail) in INFO {
        items.add(*word, CompletionKind::Header, Some((*detail).to_owned()));
    }
    Some(items.out)
}

/// What the word at `offset` in the Markdown `md` is (LSP-3).
pub fn hover(md: &str, offset: usize) -> Option<Hover> {
    let (e, inner) = at(md, offset)?;
    let h = super::hover(&e.code, inner, Some(e.lang))?;
    Some(Hover {
        range: e.outer_range(h.range),
        text: h.text,
    })
}

/// The first mention, in its block, of the name at `offset` (LSP-4).
pub fn definition(md: &str, offset: usize) -> Option<Range<usize>> {
    references(md, offset).into_iter().next()
}

/// Every mention, in its block, of the name at `offset` (LSP-4).
pub fn references(md: &str, offset: usize) -> Vec<Range<usize>> {
    let Some((e, inner)) = at(md, offset) else {
        return Vec::new();
    };
    super::references(&e.code, inner, Some(e.lang))
        .into_iter()
        .map(|r| e.outer_range(r))
        .collect()
}

/// The range of the name at `offset`, when there is one to rename (LSP-11).
pub fn renamable(md: &str, offset: usize) -> Option<Range<usize>> {
    let (e, inner) = at(md, offset)?;
    super::renamable(&e.code, inner, Some(e.lang)).map(|r| e.outer_range(r))
}

/// The ranges to replace with `name` to rename the name at `offset` in its block, as
/// [`rename`](super::rename) gives them (LSP-11).
pub fn rename(md: &str, offset: usize, name: &str) -> Result<Vec<Range<usize>>, Error> {
    let Some((e, inner)) = at(md, offset) else {
        return Err(Error::new("there is no diagram here"));
    };
    let ranges = super::rename(&e.code, inner, name, Some(e.lang))?;
    Ok(ranges.into_iter().map(|r| e.outer_range(r)).collect())
}

/// The names each block defines, in order (LSP-5).
pub fn symbols(md: &str) -> Vec<Symbol> {
    embeds(md)
        .into_iter()
        .flat_map(|e| {
            super::symbols(&e.code, Some(e.lang))
                .into_iter()
                .map(move |s| Symbol {
                    range: e.outer_range(s.range.clone()),
                    ..s
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The problems found reading each block and formula, with ranges in the Markdown. A block that
/// only includes a file ([`Block::is_include`](markdown::Block::is_include)) has none.
pub fn diagnostics(md: &str) -> Vec<Diagnostic> {
    problems(md, None)
}

/// [`diagnostics`], reading the files that PlantUML blocks include from `dir`, the directory of the
/// Markdown file (PPRE-6).
pub fn diagnostics_in(md: &str, dir: &Path) -> Vec<Diagnostic> {
    problems(md, Some(dir))
}

fn problems(md: &str, dir: Option<&Path>) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for e in embeds(md) {
        let lowered = match &e.part {
            Part::Diagram(b) if b.is_include() => continue,
            Part::Diagram(b) => match dir {
                Some(dir) => diagram::lower_in(&b.code, Some(b.lang), dir),
                None => diagram::lower_as(&b.code, Some(b.lang)),
            },
            Part::Math(m) => m.lower(),
        };
        for d in lowered.diagnostics {
            let r = e.outer_range(usize::from(d.range.start())..usize::from(d.range.end()));
            let size = |o: usize| TextSize::new(u32::try_from(o).unwrap_or(u32::MAX));
            out.push(Diagnostic {
                range: TextRange::new(size(r.start), size(r.end)),
                ..d
            });
        }
    }
    out
}

/// The highlighting spans of each block and formula, in order, split at line ends so that no
/// span covers a blockquote marker or indentation.
pub fn highlight(md: &str) -> Vec<(Range<usize>, Class)> {
    let mut out = Vec::new();
    for e in embeds(md) {
        for (r, class) in highlight::highlight(&e.code, Some(e.lang)) {
            // Only the lines the span overlaps: from the first that ends past its start, to
            // the last that starts before its end.
            let first = e
                .lines
                .partition_point(|&(code, _, len)| code + len <= r.start);
            let overlapped = e.lines.get(first..).unwrap_or_default();
            for &(code, start, len) in overlapped.iter().take_while(|&&(code, _, _)| code < r.end) {
                let (s, t) = (r.start.max(code), r.end.min(code + len));
                if s < t {
                    out.push((start + (s - code)..start + (t - code), class));
                }
            }
        }
    }
    out
}
