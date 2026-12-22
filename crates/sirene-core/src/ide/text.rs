//! Where the free text of a source is (LSP-4): titles, notes, frame labels, and style definitions,
//! whose words are not mentions of the names a diagram defines.

use std::ops::Range;

use super::is_word;
use crate::diagram::{Kind, Lang};

/// Mermaid statements whose rest is text, in every type.
const MERMAID_TEXT: &[&str] = &["title", "acctitle", "accdescr", "classdef", "linkstyle"];

/// Sequence diagram statements whose rest is text, in Mermaid and PlantUML.
const FRAMES: &[&str] = &[
    "alt", "else", "opt", "loop", "par", "and", "critical", "option", "break", "box", "rect",
];

/// PlantUML statements whose rest is text.
const PLANTUML_TEXT: &[&str] = &[
    "title",
    "header",
    "footer",
    "caption",
    "legend",
    "mainframe",
    "skinparam",
    "group",
    "partition",
];

/// PlantUML blocks of text, when they hold no text on their first line.
const PLANTUML_BLOCKS: &[&str] = &[
    "title", "header", "footer", "caption", "legend", "note", "hnote", "rnote", "ref",
];

/// The ranges of `src` that are text, in order and apart.
pub(super) fn ranges(src: &str, kind: Kind) -> Vec<Range<usize>> {
    match kind.lang() {
        Lang::Mermaid => mermaid(src, kind),
        Lang::PlantUml => plantuml(src),
        _ => Vec::new(),
    }
}

/// The lines of `src`, trimmed, each with the offset it starts at.
fn lines(src: &str) -> impl Iterator<Item = (usize, &str)> {
    src.split_inclusive('\n').scan(0, |at, line| {
        let start = *at + (line.len() - line.trim_start().len());
        *at += line.len();
        Some((start, line.trim()))
    })
}

/// The first word of `line`, in lower case, and where what follows it starts.
fn first_word(line: &str) -> (String, usize) {
    let end = line.find(|c: char| !is_word(c)).unwrap_or(line.len());
    let rest = line[end..].trim_start();
    (line[..end].to_ascii_lowercase(), line.len() - rest.len())
}

fn mermaid(src: &str, kind: Kind) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    // Up to the diagram's first statement: front matter, and the header line.
    let mut front = false;
    let mut header = 0;
    for (i, (at, line)) in lines(src).enumerate() {
        if line == "---" && (i == 0 || front) {
            front = !front;
        } else if !(front || line.is_empty() || line.starts_with("%%")) {
            header = at + line.len();
            break;
        }
    }
    out.push(0..header);
    let mut description = false;
    for (at, line) in lines(src).filter(|&(at, _)| at >= header) {
        let end = at + line.len();
        if description {
            description = !line.contains('}');
            out.push(at..end);
            continue;
        }
        let (word, rest) = first_word(line);
        let word = word.as_str();
        if MERMAID_TEXT.contains(&word) || (kind == Kind::Sequence && FRAMES.contains(&word)) {
            description = word == "accdescr" && line.contains('{') && !line.contains('}');
            out.push(at + rest..end);
        } else if matches!(word, "click" | "link" | "links" | "callback" | "style") {
            // The names, then what applies to them.
            let names = line[rest..]
                .find(char::is_whitespace)
                .map_or(line.len(), |i| rest + i);
            out.push(at + names..end);
        } else if word == "class" && kind != Kind::Class {
            // `class a,b name`: the last word names a class.
            let line = line.trim_end_matches(';').trim_end();
            if let Some(i) = line.rfind(char::is_whitespace).filter(|&i| i >= rest) {
                out.push(at + i..end);
            }
        }
    }
    out
}

fn plantuml(src: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut block: Option<String> = None;
    for (at, line) in lines(src) {
        let end = at + line.len();
        let (word, rest) = first_word(line);
        if let Some(open) = &block {
            // `end note` or `endnote`.
            let lower = line.to_ascii_lowercase();
            if lower.strip_prefix("end").map(str::trim) == Some(open) {
                block = None;
            }
            out.push(at..end);
            continue;
        }
        let word = word.as_str();
        // A note's text follows a `:`, or is the string in `note "text" as N`.
        let after = &line[rest..];
        let opens = match word {
            "note" | "hnote" | "rnote" | "ref" => !after.contains([':', '"']),
            "legend" => true,
            _ => after.is_empty(),
        };
        if opens && PLANTUML_BLOCKS.contains(&word) {
            block = Some(word.to_owned());
        }
        if PLANTUML_TEXT.contains(&word)
            || FRAMES.contains(&word)
            || line.starts_with("==")
            || line.starts_with("...")
        {
            out.push(at + rest..end);
        }
    }
    out
}
