//! Syntax highlighting spans for diagram source (GUISHE-13).
//!
//! Mermaid and DOT spans come from the tokens of the lossless syntax trees. PlantUML trees keep
//! most statements as one line of text, and TeX has no tree, so both are also scanned here.

use std::ops::Range;

use crate::diagram::{self, Lang};
use crate::syntax::SyntaxKind::{self, *};

/// What a span of source is, for coloring it.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    Keyword,
    Comment,
    /// A directive or frontmatter.
    Meta,
    String,
    Number,
    /// An arrow, link, or other operator.
    Operator,
    /// Brackets and separators.
    Punctuation,
    /// An identifier or a name.
    Name,
    /// A style or attribute list.
    Attribute,
}

impl Class {
    /// A lowercase name for the class, e.g. for a CSS class.
    pub fn name(self) -> &'static str {
        match self {
            Class::Keyword => "keyword",
            Class::Comment => "comment",
            Class::Meta => "meta",
            Class::String => "string",
            Class::Number => "number",
            Class::Operator => "operator",
            Class::Punctuation => "punctuation",
            Class::Name => "name",
            Class::Attribute => "attribute",
        }
    }
}

/// The classified spans of `src`, read as `lang` when given instead of detecting it, in order and
/// not overlapping. Text in no span is plain.
pub fn highlight(src: &str, lang: Option<Lang>) -> Vec<(Range<usize>, Class)> {
    if src.len() > u32::MAX as usize {
        return Vec::new();
    }
    let mut out = Vec::new();
    match diagram::syntax(src, lang) {
        diagram::Syntax::Tree(root, plantuml) => {
            // A `TEXT` after a `:` is a label, which the parser split off.
            let mut label = false;
            for token in root
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
            {
                let range = token.text_range();
                let (start, end) = (usize::from(range.start()), usize::from(range.end()));
                if plantuml && token.kind() == TEXT {
                    if !label {
                        plantuml_line(token.text(), start, &mut out);
                    }
                } else if let Some(class) = class(token.kind())
                    && !token.text().trim().is_empty()
                {
                    out.push((start..end, class));
                }
                if token.kind() != WHITESPACE {
                    label = token.kind() == COLON;
                }
            }
        }
        diagram::Syntax::Tex => tex(src, &mut out),
        diagram::Syntax::None => {}
    }
    out
}

fn class(kind: SyntaxKind) -> Option<Class> {
    Some(match kind {
        GRAPH_KW | SUBGRAPH_KW | END_KW | DIRECTION_KW | CLASSDEF_KW | CLASS_KW | STYLE_KW
        | LINKSTYLE_KW | CLICK_KW | HREF_KW | CALL_KW | DEFAULT_KW | INTERPOLATE_KW
        | ACC_TITLE_KW | ACC_DESCR_KW | STATE_KW | AS_KW | NOTE_KW | OF_KW | NAMESPACE_KW
        | CSSCLASS_KW | FOR_KW | DIR | SIDE | GIT_KW | TITLE_KW | SECTION_KW | SEQ_KW
        | SHOW_DATA_KW | SETTING_KW | ICON_KW | AXIS_KW | QUADRANT_KW | SERIES_KW | ORIENTATION
        | REQ_KW | ZEN_KW | SHOW_INFO_KW | VENN_KW | WARDLEY_KW | USECASE_KW | RAILROAD_KW
        | CYNEFIN_KW | EM_KW | EM_TYPE | EM_DATA_TYPE | GLOBAL_KW | CONNECTOR_KW | DOT_KW
        | STEREOTYPE | KEYS => Class::Keyword,
        COMMENT => Class::Comment,
        DIRECTIVE | FRONTMATTER => Class::Meta,
        STRING | MD_STRING | HTML_STRING => Class::String,
        NUMBER | RR_REPEAT | RR_NUMVAL => Class::Number,
        ARROW | STROKE | STROKE_OPEN | RELATION | ACTIVATION | CENTRAL | REGION_SEP | RR_OP
        | PLUS | DASH | EQ | PORT => Class::Operator,
        SEMI | COMMA | COLON | AMP | TRIPLE_COLON | AT | SHAPE_OPEN | SHAPE_CLOSE | PIPE
        | META_OPEN | META_CLOSE | L_PAREN | R_PAREN | L_BRACE | R_BRACE | L_BRACKET
        | R_BRACKET | DOT | TREE_BRANCH => Class::Punctuation,
        IDENT | STAR | ATTR_KEY | GENERIC | TASK_NAME => Class::Name,
        STYLE_TEXT | META_BODY | CALLBACK_ARGS | LINK_TARGET | TREE_ICON | JSON_BODY => {
            Class::Attribute
        }
        _ => return None,
    })
}

/// Words that start or join PlantUML statements, in lower case.
pub(crate) const PLANTUML: &[&str] = &[
    "abstract",
    "across",
    "activate",
    "actor",
    "again",
    "agent",
    "allowmixing",
    "also",
    "alt",
    "annotation",
    "archimate",
    "artifact",
    "as",
    "autoactivate",
    "autonumber",
    "backward",
    "bottom",
    "boundary",
    "box",
    "break",
    "caption",
    "card",
    "case",
    "circle",
    "class",
    "cloud",
    "collections",
    "component",
    "concise",
    "control",
    "create",
    "critical",
    "database",
    "deactivate",
    "destroy",
    "detach",
    "diamond",
    "direction",
    "else",
    "elseif",
    "end",
    "endbox",
    "endfork",
    "endgroup",
    "endhnote",
    "endif",
    "endlegend",
    "endnote",
    "endrnote",
    "endsplit",
    "endswitch",
    "endwhile",
    "entity",
    "enum",
    "equals",
    "extends",
    "file",
    "folder",
    "footbox",
    "footer",
    "fork",
    "frame",
    "group",
    "header",
    "hexagon",
    "hide",
    "hnote",
    "if",
    "implements",
    "interface",
    "is",
    "json",
    "kill",
    "label",
    "left",
    "legend",
    "loop",
    "map",
    "merge",
    "namespace",
    "newpage",
    "node",
    "not",
    "note",
    "object",
    "of",
    "opt",
    "over",
    "package",
    "par",
    "par2",
    "participant",
    "partition",
    "person",
    "process",
    "queue",
    "rectangle",
    "ref",
    "remove",
    "repeat",
    "return",
    "right",
    "rnote",
    "robust",
    "scale",
    "show",
    "skinparam",
    "split",
    "sprite",
    "stack",
    "start",
    "state",
    "stereotype",
    "stop",
    "storage",
    "struct",
    "switch",
    "then",
    "title",
    "to",
    "together",
    "top",
    "usecase",
    "while",
];

/// Classifies one line of a PlantUML statement: keywords, `"strings"`, `#colors`, numbers, and
/// arrows. `at` is the line's offset. Text after a `:` is the statement's label and stays plain.
fn plantuml_line(line: &str, at: usize, out: &mut Vec<(Range<usize>, Class)>) {
    let bytes = line.as_bytes();
    let mut i = 0;
    let end_of = |from: usize, f: fn(u8) -> bool| {
        bytes[from..]
            .iter()
            .position(|&b| !f(b))
            .map_or(bytes.len(), |n| from + n)
    };
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'@' || !b.is_ascii();
    while i < bytes.len() {
        let b = bytes[i];
        let (end, class) = if b == b'"' {
            let end = line[i + 1..].find('"').map_or(bytes.len(), |n| i + n + 2);
            (end, Some(Class::String))
        } else if word(b) {
            let end = end_of(i, |b| {
                b.is_ascii_alphanumeric() || b == b'_' || b == b'@' || !b.is_ascii()
            });
            let w = &line[i..end];
            let class = if w.starts_with('@') || PLANTUML.iter().any(|k| w.eq_ignore_ascii_case(k))
            {
                Some(Class::Keyword)
            } else if w.bytes().all(|b| b.is_ascii_digit()) {
                Some(Class::Number)
            } else {
                None
            };
            (end, class)
        } else if b == b'$' && bytes.get(i + 1).is_some_and(|&b| word(b)) {
            // A preprocessor variable.
            (end_of(i + 1, word), Some(Class::Name))
        } else if b == b'#' {
            let end = end_of(i + 1, |b| b.is_ascii_alphanumeric());
            (end, Some(Class::Attribute))
        } else if matches!(b, b'-' | b'.' | b'<' | b'>' | b'=') {
            let end = end_of(i, |b| {
                matches!(b, b'-' | b'.' | b'<' | b'>' | b'=' | b'|' | b'*')
            });
            // A single `.` or `-` is punctuation inside a name, not an arrow.
            (end, (end - i > 1).then_some(Class::Operator))
        } else if b == b':' && !line[i + 1..].starts_with(':') && !line[..i].ends_with(':') {
            out.push((at + i..at + i + 1, Class::Punctuation));
            return;
        } else if matches!(b, b'{' | b'}' | b'[' | b']' | b'(' | b')') {
            (i + 1, Some(Class::Punctuation))
        } else {
            (i + 1, None)
        };
        if let Some(class) = class {
            out.push((at + i..at + end, class));
        }
        i = end;
    }
}

/// Classifies TeX: `\commands`, `%` comments, numbers, and grouping and alignment characters.
fn tex(src: &str, out: &mut Vec<(Range<usize>, Class)>) {
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i..];
        let (len, class) = match rest[0] {
            b'\\' => {
                let letters = rest[1..]
                    .iter()
                    .take_while(|b| b.is_ascii_alphabetic())
                    .count();
                // A control symbol is one character, which may be several bytes.
                let len = if letters > 0 {
                    1 + letters
                } else {
                    1 + src[i + 1..].chars().next().map_or(0, char::len_utf8)
                };
                (len, Some(Class::Keyword))
            }
            b'%' => (
                rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len()),
                Some(Class::Comment),
            ),
            b'0'..=b'9' => (
                rest.iter().take_while(|b| b.is_ascii_digit()).count(),
                Some(Class::Number),
            ),
            b'{' | b'}' | b'[' | b']' | b'(' | b')' | b'&' => (1, Some(Class::Punctuation)),
            b'^' | b'_' | b'=' | b'+' | b'-' | b'<' | b'>' => (1, Some(Class::Operator)),
            _ => (1, None),
        };
        if let Some(class) = class {
            out.push((i..i + len, class));
        }
        i += len;
    }
}
