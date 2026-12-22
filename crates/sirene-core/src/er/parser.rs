//! Line-oriented parser for Mermaid entity relationship diagrams, producing a lossless rowan
//! tree (LANGS-2).

use std::ops::{Deref, DerefMut};

use rowan::GreenNode;

use crate::diagnostic::Diagnostic;
use crate::lines::Base;
use crate::syntax::SyntaxKind::*;

pub(crate) fn parse(src: &str) -> (GreenNode, Vec<Diagnostic>) {
    let mut p = Parser(Base::new(src), 0);
    p.start(ROOT);
    p.header(HEADERS, "erDiagram", id_len);
    Base::block(&mut p, 0, "block", STATEMENT, Parser::statement);
    p.finish();
    p.0.finish_tree()
}

pub(crate) const HEADERS: &[&str] = &["erDiagram"];

const STATEMENT: &str = "expected an entity, relationship, or other statement";

/// The parser, and how many subgraphs are open.
struct Parser<'a>(Base<'a>, usize);

impl<'a> Deref for Parser<'a> {
    type Target = Base<'a>;
    fn deref(&self) -> &Base<'a> {
        &self.0
    }
}

impl DerefMut for Parser<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Length of an entity name at the start of `s`: up to whitespace, punctuation, or a
/// relationship's line.
pub(crate) fn id_len(s: &str) -> usize {
    let mut end = 0;
    for (i, c) in s.char_indices() {
        if c.is_whitespace()
            || matches!(c, ':' | '{' | '}' | '[' | ']' | '"' | '|' | ',' | ';')
            || ["--", "..", ".-", "-."]
                .iter()
                .any(|l| s[i..].starts_with(l))
        {
            break;
        }
        end = i + c.len_utf8();
    }
    end
}

/// Whether `s` starts with the ASCII `prefix`, ignoring ASCII case. A match ends on a char
/// boundary because the matched bytes are ASCII.
fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.as_bytes()
        .get(..prefix.len())
        .is_some_and(|b| b.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn keyword(s: &str, kw: &str) -> bool {
    s.starts_with(kw) && id_len(s) == kw.len()
}

/// The cardinality words, longest first, as `(words, symbol)` with the symbol of the left end.
pub(crate) const WORDS: &[(&str, &str)] = &[
    ("zero or one", "|o"),
    ("one or zero", "|o"),
    ("zero or more", "}o"),
    ("zero or many", "}o"),
    ("one or more", "}|"),
    ("one or many", "}|"),
    ("only one", "||"),
    ("many(0)", "}o"),
    ("many(1)", "}|"),
    ("many", "}o"),
    ("one", "||"),
    ("0+", "}o"),
    ("1+", "}|"),
    ("1", "||"),
];

/// Length of the cardinality words at the start of `s`, with whole-word matching.
fn words_len(s: &str) -> usize {
    WORDS
        .iter()
        .find(|(w, _)| {
            starts_with_ci(s, w)
                && !s[w.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
        .map_or(0, |(w, _)| w.len())
}

/// A relationship's two cardinalities as written, and whether its line is dotted.
pub(crate) struct Relation<'a> {
    pub start: &'a str,
    pub dotted: bool,
    pub end: &'a str,
}

/// The relationship at the start of `s` and its length: a cardinality, a line, and a
/// cardinality, each a symbol or words, such as `||--o{`, `1--0+`, or `one or more to zero or
/// many` (`optionally to` for a non-identifying one).
pub(crate) fn relation(s: &str) -> Option<(Relation<'_>, usize)> {
    let start = cardinality_len(s);
    if start == 0 {
        return None;
    }
    let mut at = start + crate::lines::ws_len(&s[start..]);
    let r = &s[at..];
    let symbol = ["--", "..", ".-", "-."].iter().find(|l| r.starts_with(**l));
    let word = || {
        ["optionally to", "to"].into_iter().find(|c| {
            starts_with_ci(r, c) && (id_len(&r[c.len()..]) == 0 || r[c.len()..].starts_with(' '))
        })
    };
    let (n, dotted) = match symbol {
        Some(l) => (l.len(), *l != "--"),
        None => word().map(|w| (w.len(), w != "to"))?,
    };
    at += n;
    at += crate::lines::ws_len(&s[at..]);
    let end = cardinality_len(&s[at..]);
    if end == 0 {
        return None;
    }
    let relation = Relation {
        start: &s[..start],
        dotted,
        end: &s[at..at + end],
    };
    Some((relation, at + end))
}

/// Length of a cardinality at the start of `s`: a symbol, `u` for a parent, or words.
fn cardinality_len(s: &str) -> usize {
    // Either spelling of a symbol is read on either side (`o{` and `}o`).
    let symbols = ["|o", "o|", "||", "}o", "o{", "}|", "|{"];
    if symbols.iter().any(|c| s.starts_with(c)) {
        return 2;
    }
    if s.starts_with(['u', 'U']) && s[1..].starts_with(['.', '-', '|']) {
        return 1;
    }
    words_len(s)
}

/// Length of a relationship at the start of `s`, or 0.
pub(crate) fn relation_len(s: &str) -> usize {
    relation(s).map_or(0, |(_, n)| n)
}

/// Length of an attribute's type at the start of `s`: a word, one in backticks, or a generic
/// whose `~...~` may hold spaces.
fn type_len(s: &str) -> usize {
    let word = |s: &str| {
        s.find(|c: char| c.is_whitespace() || c == '}')
            .unwrap_or(s.len())
    };
    let line = &s[..crate::lines::line_len(s)];
    if s.starts_with('`')
        && let Some(i) = line[1..].find('`')
    {
        return i + 2;
    }
    let n = word(s);
    if s[..n].matches('~').count() % 2 == 1
        && let Some(i) = line[n..].find('~')
    {
        return n + i + 1 + word(&line[n + i + 1..]);
    }
    n
}

impl Parser<'_> {
    fn statement(&mut self, _depth: usize) {
        let r = self.rest();
        if keyword(r, "direction") {
            self.direction();
        } else if keyword(r, "classDef") {
            self.class_def(id_len);
        } else if keyword(r, "class") {
            self.class_stmt(id_len, "an entity name");
        } else if keyword(r, "style") {
            self.style(id_len, "an entity name");
        } else if keyword(r, "accTitle") || keyword(r, "accDescr") {
            self.acc();
        } else if keyword(r, "subgraph") && self.names_subgraph() {
            self.subgraph();
        } else if self.1 > 0 && starts_with_ci(r, "end") && id_len(r) == "end".len() {
            self.start(SUBGRAPH_END);
            self.token(END_KW, "end".len());
            self.end();
            self.finish();
            self.1 -= 1;
        } else {
            self.entity_stmt();
        }
    }

    /// Whether a name follows the `subgraph` ahead, which is otherwise an entity's name.
    fn names_subgraph(&self) -> bool {
        let r = &self.rest()["subgraph".len()..];
        let ws = crate::lines::ws_len(r);
        let name = &r[ws..];
        ws > 0 && (name.starts_with('"') || id_len(name) > 0) && relation_len(name) == 0
    }

    /// `subgraph name`, `subgraph "name"`, or either with `[title]`; its statements follow, up to
    /// an `end`.
    fn subgraph(&mut self) {
        self.start(SUBGRAPH_HEADER);
        self.token(SUBGRAPH_KW, "subgraph".len());
        self.ws();
        let r = self.rest();
        let (kind, n) = if r.starts_with('"') {
            (STRING, self.string_len().unwrap_or(0))
        } else {
            (IDENT, id_len(r))
        };
        if n == 0 {
            self.fail("unclosed name: expected `\"`");
            self.finish();
            return;
        }
        self.token(kind, n);
        self.1 += 1;
        self.ws();
        if self.rest().starts_with('[') {
            self.token(SHAPE_OPEN, 1);
            let r = self.rest();
            let line = &r[..crate::lines::line_len(r)];
            let (kind, n) = if r.starts_with('"') {
                (STRING, self.string_len().unwrap_or(0))
            } else {
                (TEXT, line.find(']').unwrap_or(0))
            };
            self.token(kind, n);
            if self.rest().starts_with(']') {
                self.token(SHAPE_CLOSE, 1);
            } else {
                self.fail("expected `]` after the title");
                self.finish();
                return;
            }
        }
        self.end();
        self.finish();
    }

    /// The whitespace ahead, when `next` follows it.
    fn ws_before(&mut self, next: &str) {
        let r = self.rest();
        if r[crate::lines::ws_len(r)..].starts_with(next) {
            self.ws();
        }
    }

    /// An entity: a name or `"quoted name"`, an optional `[alias]`, and an optional
    /// `:::name,name`.
    fn reference(&mut self) -> bool {
        let r = self.rest();
        let (kind, n) = if r.starts_with('"') {
            match self.string_len() {
                Some(n) => (STRING, n),
                None => return false,
            }
        } else {
            (IDENT, id_len(r))
        };
        if n == 0 {
            return false;
        }
        self.start(ENTITY_REF);
        self.token(kind, n);
        self.ws_before("[");
        if self.rest().starts_with('[') {
            self.token(SHAPE_OPEN, 1);
            let r = self.rest();
            let (kind, n) = if r.starts_with('"') {
                (STRING, self.string_len().unwrap_or(0))
            } else {
                (IDENT, id_len(r))
            };
            self.token(kind, n);
            if self.rest().starts_with(']') {
                self.token(SHAPE_CLOSE, 1);
            }
        }
        self.ws_before(":::");
        if self.rest().starts_with(":::") {
            self.token(TRIPLE_COLON, 3);
            self.ws();
            self.ids(id_len);
        }
        self.finish();
        true
    }

    /// A relationship, an entity with an attribute block, or a bare entity.
    fn entity_stmt(&mut self) {
        let checkpoint = self.builder.checkpoint();
        if !self.reference() {
            return;
        }
        let n = crate::lines::ws_len(self.rest());
        let after = &self.rest()[n..];
        if relation_len(after) > 0 {
            self.builder.start_node_at(checkpoint, RELATION_STMT.into());
            self.ws();
            let n = relation_len(self.rest());
            self.token(RELATION, n);
            self.ws();
            if !self.reference() {
                self.fail("expected an entity after the relationship");
                self.finish();
                return;
            }
            self.ws();
            if self.rest().starts_with(':') {
                self.token(COLON, 1);
                self.ws();
                self.rest_of_line(TEXT);
            } else {
                self.end();
            }
            self.finish();
        } else if after.starts_with('{') {
            self.builder.start_node_at(checkpoint, ENTITY.into());
            self.ws();
            self.token(L_BRACE, 1);
            self.attributes();
            self.finish();
        } else if after.starts_with(['|', '}', '-', '.']) {
            self.builder.start_node_at(checkpoint, RELATION_STMT.into());
            self.fail("expected a relationship such as `||--o{`");
            self.finish();
        } else {
            self.builder.start_node_at(checkpoint, ENTITY.into());
            self.end_or("expected a relationship such as `||--o{`, `{`, or a new line");
            self.finish();
        }
    }

    /// Attributes, each `type name [PK, FK] ["comment"]`, up to the closing `}`.
    fn attributes(&mut self) {
        loop {
            self.trivia();
            let r = self.rest();
            if r.is_empty() {
                let at = self.pos;
                self.error(at, at, "unclosed attribute block: expected `}`");
                return;
            }
            if r.starts_with('}') {
                self.token(R_BRACE, 1);
                return;
            }
            self.start(ATTRIBUTE);
            let word = |s: &str| {
                s.find(|c: char| c.is_whitespace() || c == '}')
                    .unwrap_or(s.len())
            };
            let n = type_len(r);
            self.token(IDENT, n);
            self.ws();
            let n = word(self.rest());
            if n == 0 || self.rest().starts_with('"') {
                self.fail("expected an attribute name after its type");
                self.finish();
                continue;
            }
            self.token(IDENT, n);
            self.ws();
            let keys = keys_len(self.rest());
            if keys > 0 {
                self.token(KEYS, keys);
                self.ws();
            }
            if self.rest().starts_with('"') {
                match self.string_len() {
                    Some(n) => self.token(STRING, n),
                    None => self.fail("unclosed comment: expected `\"`"),
                }
            }
            self.finish();
        }
    }
}

/// Length of a key list such as `PK, FK` at the start of `s`.
fn keys_len(s: &str) -> usize {
    let mut at = 0;
    let mut end = 0;
    loop {
        let r = &s[at..];
        let Some(k) = ["PK", "FK", "UK"]
            .into_iter()
            .find(|k| starts_with_ci(r, k) && !r[2..].starts_with(|c: char| c.is_alphanumeric()))
        else {
            return end;
        };
        at += k.len();
        end = at;
        let r = &s[at..];
        let ws = crate::lines::ws_len(r);
        if !r[ws..].starts_with(',') {
            return end;
        }
        at += ws + 1;
        at += crate::lines::ws_len(&s[at..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relations() {
        for (s, n) in [
            ("||--o{ B", 6),
            ("}|..|{ B", 6),
            ("|o.-o| B", 6),
            ("||-- B", 0),
            ("1--1 B", 4),
            ("1--o{ B", 5),
            ("1.-1 B", 4),
            ("u--o{ B", 5),
            ("0+ .. one B", 9),
            ("|| -- |{ B", 8),
            ("user B", 0),
            ("u B", 0),
            ("1 B", 0),
            ("1--B", 0),
            ("one or more to zero or many B", 27),
            ("1 to many(1) B", 12),
            ("only one optionally to one B", 26),
            ("zero or one to B", 0),
            ("onex to one", 0),
            ("many to manyx", 0),
            ("日本", 0),
            ("o日本", 0),
        ] {
            assert_eq!(relation_len(s), n, "{s}");
        }
    }

    #[test]
    fn types() {
        assert_eq!(type_len("int id"), 3);
        assert_eq!(type_len("List~int~ xs"), 9);
        assert_eq!(type_len("~str ing~ name"), 9);
        assert_eq!(type_len("~timestamp with time zone~[] at"), 28);
        assert_eq!(type_len("a~b c"), 3);
        assert_eq!(type_len("a~b\n~ c"), 3);
        assert_eq!(type_len("`big int` n"), 9);
        assert_eq!(type_len("`x n"), 2);
    }

    #[test]
    fn keys() {
        assert_eq!(keys_len("PK"), 2);
        assert_eq!(keys_len("PK, FK \"c\""), 6);
        assert_eq!(keys_len("PK,FK,UK"), 8);
        assert_eq!(keys_len("PKX"), 0);
        assert_eq!(keys_len("\"c\""), 0);
        assert_eq!(keys_len("FK ,"), 2);
    }

    #[test]
    fn ids() {
        assert_eq!(id_len("LINE-ITEM ||--o{ X"), 9);
        assert_eq!(id_len("A||--o{B"), 1);
        assert_eq!(id_len("a.b c"), 3);
    }
}
