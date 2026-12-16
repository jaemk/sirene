//! Source edits for changes made on a sequence diagram's drawing (WYSIWY-21).
//!
//! Participants are named by id and messages by their place among the diagram's messages, as
//! [`Sequence::messages`](super::Sequence::messages) lists them.

use std::ops::Range;

use rowan::TextRange;

use crate::edits::{
    append, combine, fresh_id, indent, line_start, newline, span, statement_span, token,
};
use crate::flowchart::edit::TextEdit;
use crate::syntax::SyntaxKind::*;
use crate::syntax::{SyntaxNode, SyntaxToken};

/// Arrow written by [`add_message`].
pub const NEW_ARROW: &str = "->>";

/// A parsed source and what lowering found in it.
struct Doc<'a> {
    src: &'a str,
    root: SyntaxNode,
    /// The statement of each message, in order.
    messages: Vec<TextRange>,
    newline: &'static str,
}

impl<'a> Doc<'a> {
    fn new(src: &'a str) -> Self {
        let root = super::parse(src).syntax();
        let (_, messages) = super::lower::lower_with_messages(&root);
        Doc {
            src,
            root,
            messages,
            newline: newline(src),
        }
    }

    fn statements(&self) -> impl Iterator<Item = SyntaxNode> + '_ {
        self.root
            .children()
            .filter(|s| !s.descendants().any(|n| n.kind() == ERROR))
    }

    fn message(&self, n: usize) -> Option<SyntaxNode> {
        let range = *self.messages.get(n)?;
        self.root.children().find(|s| s.text_range() == range)
    }

    /// Adds `line` at the end, indented as the statements are.
    fn append(&self, line: &str) -> TextEdit {
        append(self.src, self.statements().last().as_ref(), line)
    }

    /// A participant id not yet in use: `P1`, `P2`, ...
    fn fresh_id(&self) -> String {
        let names: Vec<SyntaxToken> = self.statements().flat_map(|s| names(&s)).collect();
        fresh_id("P", names.iter().map(|t| t.text().trim()))
    }
}

/// The participant names a statement mentions.
fn names(stmt: &SyntaxNode) -> Vec<SyntaxToken> {
    stmt.descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == IDENT)
        .collect()
}

/// Source text for a participant alias or message text: lines joined with `<br>`, and the
/// characters that would end or change the statement written as entity codes.
pub fn text_source(text: &str) -> String {
    let mut out = String::new();
    for (i, line) in text.trim().lines().enumerate() {
        if i > 0 {
            out.push_str("<br>");
        }
        for c in line.trim().chars() {
            match c {
                ';' => out.push_str("#59;"),
                '#' => out.push_str("#35;"),
                '<' => out.push_str("#lt;"),
                c if c.is_control() => out.push(' '),
                c => out.push(c),
            }
        }
    }
    out
}

/// The source of message `n`: its statement.
pub fn message_range(src: &str, n: usize) -> Option<Range<usize>> {
    Doc::new(src).messages.get(n).map(|r| span(*r))
}

/// The source of participant `id`: its name in its first mention.
pub fn participant_range(src: &str, id: &str) -> Option<Range<usize>> {
    let doc = Doc::new(src);
    doc.statements()
        .flat_map(|s| names(&s))
        .find(|t| t.text().trim() == id)
        .map(|t| span(t.text_range()))
}

/// Adds a participant shown as `label` (just its id when `label` is empty). Returns its id and
/// the edit.
pub fn add_participant(src: &str, label: &str) -> (String, TextEdit) {
    let doc = Doc::new(src);
    let id = doc.fresh_id();
    let text = text_source(label);
    let line = if text.is_empty() || text == id {
        format!("participant {id}")
    } else {
        format!("participant {id} as {text}")
    };
    (id, doc.append(&line))
}

/// Adds a message from `from` to `to` with `text`, after the last statement.
pub fn add_message(src: &str, from: &str, to: &str, text: &str) -> TextEdit {
    let text = text_source(text);
    // A message without text still takes the colon, so the line reads as Mermaid writes it.
    Doc::new(src).append(format!("{from}{NEW_ARROW}{to}: {text}").trim_end())
}

/// Shows participant `id` as `label`: the alias of its last declaration, or a new declaration
/// before its first mention. A label equal to the id (or empty) drops the alias from every
/// declaration. `None` when there is no such participant or nothing changes.
pub fn set_participant_label(src: &str, id: &str, label: &str) -> Option<TextEdit> {
    let doc = Doc::new(src);
    let text = text_source(label);
    let mentions: Vec<SyntaxNode> = doc
        .statements()
        .filter(|s| names(s).iter().any(|t| t.text().trim() == id))
        .collect();
    let first = mentions.first()?;
    let declarations: Vec<&SyntaxNode> = mentions
        .iter()
        .filter(|s| {
            s.kind() == PARTICIPANT_STMT && names(s).first().is_some_and(|t| t.text().trim() == id)
        })
        .collect();
    if text.is_empty() || text == id {
        let edits = (declarations.iter())
            .flat_map(|d| drop_alias(doc.src, d))
            .collect();
        return combine(src, edits);
    }
    let Some(decl) = declarations.last() else {
        return declare(&doc, first, id, &text);
    };
    let edit = match token(decl, TEXT) {
        Some(alias) => TextEdit {
            range: span(alias.text_range()),
            text,
        },
        None => {
            let alias = format!(" as {text}");
            after_statement(doc.src, decl, &alias, doc.newline)?
        }
    };
    (edit.apply(src) != src).then_some(edit)
}

/// A new declaration of `id` as `text`, just before statement `first` (its first mention), so
/// the participants keep their order. `None` when they would not.
fn declare(doc: &Doc, first: &SyntaxNode, id: &str, text: &str) -> Option<TextEdit> {
    let src = doc.src;
    let start = usize::from(first.text_range().start());
    let line = line_start(src, start);
    let edit = if src[line..start].trim().is_empty() {
        TextEdit {
            range: line..line,
            text: format!(
                "{}participant {id} as {text}{}",
                indent(src, line),
                doc.newline
            ),
        }
    } else {
        // After an earlier statement on the line: the declaration goes between them.
        TextEdit {
            range: start..start,
            text: format!("participant {id} as {text}; "),
        }
    };
    let ids = |s: &str| -> Vec<String> {
        let seq = super::parse(s).lower().0;
        seq.participants.into_iter().map(|p| p.id).collect()
    };
    (ids(&edit.apply(src)) == ids(src)).then_some(edit)
}

/// The edits dropping the alias of declaration `decl`: `as` and its text, and an `alias` entry
/// of its metadata (the whole `@{...}` when nothing else is in it).
fn drop_alias(src: &str, decl: &SyntaxNode) -> Vec<(Range<usize>, String)> {
    let mut edits = Vec::new();
    if let Some(alias) = token(decl, TEXT) {
        let from = token(decl, AS_KW).map_or(alias.text_range(), |a| a.text_range());
        // Back over the space before `as`.
        let start = src[..usize::from(from.start())].trim_end().len();
        edits.push((start..usize::from(alias.text_range().end()), String::new()));
    }
    let Some(body) = token(decl, META_BODY) else {
        return edits;
    };
    let text = body.text();
    let entries = crate::flowchart::text::metadata_entries(text);
    let alias = |key: &str| key.trim_matches('"') == "alias";
    if !entries.iter().any(|e| alias(&e.key)) {
        return edits;
    }
    let kept: Vec<&str> = (entries.iter())
        .filter(|e| !alias(&e.key))
        .map(|e| &text[e.entry.clone()])
        .collect();
    if kept.is_empty() {
        let (Some(open), Some(close)) = (token(decl, META_OPEN), token(decl, META_CLOSE)) else {
            return edits;
        };
        let start = src[..usize::from(open.text_range().start())]
            .trim_end()
            .len();
        edits.push((start..usize::from(close.text_range().end()), String::new()));
    } else {
        let lead = &text[..text.len() - text.trim_start().len()];
        let trail = &text[text.trim_end().len()..];
        edits.push((
            span(body.text_range()),
            format!("{lead}{}{trail}", kept.join(", ")),
        ));
    }
    edits
}

/// Adds `text` to the end of `stmt`, after its last token. A trailing `%%` comment would read
/// as part of an alias, so it moves to its own line after the statement.
fn after_statement(src: &str, stmt: &SyntaxNode, text: &str, newline: &str) -> Option<TextEdit> {
    let tokens: Vec<SyntaxToken> = stmt
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .collect();
    let last = tokens.iter().rfind(|t| !t.kind().is_trivia())?;
    let end = usize::from(last.text_range().end());
    let comment = tokens
        .iter()
        .find(|t| t.kind() == COMMENT && usize::from(t.text_range().start()) >= end);
    Some(match comment {
        Some(c) => TextEdit {
            range: end..usize::from(c.text_range().end()),
            text: format!("{text}{newline}{}{}", indent(src, end), c.text()),
        },
        None => TextEdit {
            range: end..end,
            text: text.to_owned(),
        },
    })
}

/// Sets the text of message `n`. `None` when there is no such message or nothing changes.
pub fn set_message_text(src: &str, n: usize, text: &str) -> Option<TextEdit> {
    let doc = Doc::new(src);
    let stmt = doc.message(n)?;
    let text = text_source(text);
    let edit = match (token(&stmt, COLON), token(&stmt, TEXT)) {
        (_, Some(t)) => TextEdit {
            range: span(t.text_range()),
            text,
        },
        (Some(colon), None) => {
            let end = usize::from(colon.text_range().end());
            TextEdit {
                range: end..end,
                text: format!(" {text}"),
            }
        }
        (None, None) => {
            let to = names(&stmt).get(1)?.text_range().end();
            let end = usize::from(to);
            TextEdit {
                range: end..end,
                text: format!(": {text}"),
            }
        }
    };
    (edit.apply(src) != src).then_some(edit)
}

/// Removes messages `messages` and participants `participants`, with every statement naming one
/// of them. `None` when nothing is removed.
pub fn delete(src: &str, participants: &[&str], messages: &[usize]) -> Option<TextEdit> {
    let doc = Doc::new(src);
    let mut doomed: Vec<TextRange> = messages
        .iter()
        .filter_map(|&n| doc.messages.get(n).copied())
        .collect();
    doomed.extend(
        doc.statements()
            .filter(|s| {
                names(s)
                    .iter()
                    .any(|t| participants.contains(&t.text().trim()))
            })
            .map(|s| s.text_range()),
    );
    if doomed.is_empty() {
        return None;
    }
    doomed.sort_by_key(|r| r.start());
    doomed.dedup();
    let (statements, signs) = orphan_closers(&doc, &doomed);
    doomed.extend(statements);
    let mut spans: Vec<Range<usize>> = doomed
        .into_iter()
        .map(|r| statement_span(src, r))
        .chain(signs)
        .collect();
    // Spans of statements sharing a line can overlap: removing their union removes both.
    spans.sort_by_key(|r| r.start);
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for r in spans {
        match edits.last_mut() {
            Some((last, _)) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => edits.push((r, String::new())),
        }
    }
    for (r, _) in &mut edits {
        *r = whole_line(src, r.clone());
    }
    combine(src, edits)
}

/// `r`, or its whole line with the line break when nothing but whitespace would be left on it.
fn whole_line(src: &str, r: Range<usize>) -> Range<usize> {
    if src[..r.end].ends_with('\n') {
        return r;
    }
    let line = line_start(src, r.start);
    let rest = &src[r.end..];
    let eol = rest.find('\n').map_or(src.len(), |n| r.end + n + 1);
    let left = src[line..r.start].trim().is_empty() && src[r.end..eol].trim().is_empty();
    if left { line..eol } else { r }
}

/// What closes an activation opened by a statement in `doomed` and is kept, which would
/// otherwise close nothing (an error): `deactivate` statements, and the `-` of messages.
fn orphan_closers(doc: &Doc, doomed: &[TextRange]) -> (Vec<TextRange>, Vec<Range<usize>>) {
    // Per participant, whether each open activation was opened by a doomed statement.
    let mut open: std::collections::HashMap<String, Vec<bool>> = Default::default();
    let (mut statements, mut signs) = (Vec::new(), Vec::new());
    for s in doc.statements() {
        let gone = doomed.contains(&s.text_range());
        let ids: Vec<String> = names(&s)
            .iter()
            .map(|t| t.text().trim().to_owned())
            .collect();
        let (opens, closes, sign) = match s.kind() {
            MESSAGE_STMT => {
                let act = token(&s, ACTIVATION);
                let text = act.as_ref().map(|a| a.text().to_owned());
                let opens = (text.as_deref() == Some("+")).then(|| ids.get(1).cloned());
                let closes = (text.as_deref() == Some("-")).then(|| ids.first().cloned());
                (opens.flatten(), closes.flatten(), act)
            }
            SEQ_STMT => {
                let kw = token(&s, SEQ_KW).map(|k| k.text().to_ascii_lowercase());
                let id = ids.first().cloned();
                match kw.as_deref() {
                    Some("activate") => (id, None, None),
                    Some("deactivate") => (None, id, None),
                    _ => (None, None, None),
                }
            }
            _ => (None, None, None),
        };
        // A message closes its sender's activation before it opens its receiver's.
        if let Some(id) = closes
            && open.get_mut(&id).and_then(Vec::pop) == Some(true)
            && !gone
        {
            match sign {
                Some(a) => signs.push(span(a.text_range())),
                None => statements.push(s.text_range()),
            }
        }
        if let Some(id) = opens {
            open.entry(id).or_default().push(gone);
        }
    }
    (statements, signs)
}

/// The message arrows, for menus: `(title, arrow)`.
pub const ARROWS: &[(&str, &str)] = &[
    ("Solid Arrow", "->>"),
    ("Dotted Arrow", "-->>"),
    ("Solid Line", "->"),
    ("Dotted Line", "-->"),
    ("Solid Cross", "-x"),
    ("Dotted Cross", "--x"),
    ("Solid Async", "-)"),
    ("Dotted Async", "--)"),
    ("Solid Both Ways", "<<->>"),
    ("Dotted Both Ways", "<<-->>"),
];

/// The arrow of message `n`, as written.
pub fn message_arrow(src: &str, n: usize) -> Option<String> {
    let doc = Doc::new(src);
    Some(token(&doc.message(n)?, ARROW)?.text().to_owned())
}

/// Sets the arrow of message `n` to `arrow`, one of [`ARROWS`]. `None` when there is no such
/// message or arrow, or nothing changes.
pub fn set_message_arrow(src: &str, n: usize, arrow: &str) -> Option<TextEdit> {
    if !ARROWS.iter().any(|&(_, a)| a == arrow) {
        return None;
    }
    let doc = Doc::new(src);
    let t = token(&doc.message(n)?, ARROW)?;
    (t.text() != arrow).then(|| TextEdit {
        range: span(t.text_range()),
        text: arrow.to_owned(),
    })
}

/// Swaps participant `id` with the one before it (or, with `later`, after it): the later one's
/// declaration moves, or a new `participant` declaration goes, before the earlier one's first
/// mention. `None` when there is no such neighbor, or the swap would change anything else (a
/// `box`, `create`, the messages, or the diagnostics).
pub fn move_participant(src: &str, id: &str, later: bool) -> Option<TextEdit> {
    let doc = Doc::new(src);
    let (seq, diagnostics) = super::parse(src).lower();
    let order: Vec<&str> = seq.participants.iter().map(|p| p.id.as_str()).collect();
    let i = order.iter().position(|p| *p == id)?;
    let j = if later { i + 1 } else { i.checked_sub(1)? };
    let (a, b) = (order[i.min(j)], *order.get(i.max(j))?);
    let first = |p: &str| {
        doc.statements()
            .find(|s| names(s).iter().any(|t| t.text().trim() == p))
    };
    let (fa, fb) = (first(a)?, first(b)?);
    let start = usize::from(fa.text_range().start());
    let at = line_start(src, start);
    let mut edits = Vec::new();
    let declared = fb != fa
        && fb.kind() == PARTICIPANT_STMT
        && names(&fb).first().is_some_and(|t| t.text().trim() == b)
        && !fb.text().to_string().contains('\n');
    let line = if declared {
        edits.push((statement_span(src, fb.text_range()), String::new()));
        fb.text().to_string().trim().to_owned()
    } else {
        format!("participant {b}")
    };
    edits.push((at..at, format!("{}{line}{}", indent(src, at), doc.newline)));
    let edit = combine(src, edits)?;
    let (after, problems) = super::parse(&edit.apply(src)).lower();
    let mut swapped = order.clone();
    swapped.swap(i, j);
    let same = after.participants.len() == seq.participants.len()
        && after.participants.iter().zip(&swapped).all(|(p, id)| {
            let old = &seq.participants[order.iter().position(|o| o == id).unwrap_or(0)];
            p.id == *id && p.label == old.label && p.kind == old.kind && p.group == old.group
        })
        && after.messages().count() == seq.messages().count()
        && problems.len() <= diagnostics.len();
    same.then_some(edit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seq(src: &str) -> super::super::Sequence {
        super::super::parse(src).lower().0
    }

    fn apply(src: &str, e: Option<TextEdit>) -> String {
        e.expect("an edit").apply(src)
    }

    const SRC: &str = "sequenceDiagram\n    participant A as Alice\n    A->>B: hi\n    note over B: n\n    B-->>A: back; A->>A: self\n";

    #[test]
    fn sets_message_arrows() {
        assert_eq!(message_arrow(SRC, 1).as_deref(), Some("-->>"));
        let out = apply(SRC, set_message_arrow(SRC, 1, "--x"));
        assert!(out.contains("B--xA: back; A->>A: self"), "{out}");
        let out = apply(SRC, set_message_arrow(SRC, 2, "<<->>"));
        assert!(out.contains("A<<->>A: self"), "{out}");
        assert!(seq(&out).messages().nth(2).unwrap().arrow.both);
        assert!(set_message_arrow(SRC, 1, "-->>").is_none());
        assert!(set_message_arrow(SRC, 1, "~>").is_none());
        assert!(set_message_arrow(SRC, 9, "->").is_none());
    }

    #[test]
    fn moves_participants() {
        let order = |src: &str| -> Vec<String> {
            seq(src).participants.into_iter().map(|p| p.id).collect()
        };
        // B has no declaration: one goes before A's.
        let out = apply(SRC, move_participant(SRC, "B", false));
        assert!(
            out.starts_with("sequenceDiagram\n    participant B\n    participant A as Alice\n"),
            "{out}"
        );
        assert_eq!(order(&out), ["B", "A"]);
        assert_eq!(
            move_participant(SRC, "A", true),
            move_participant(SRC, "B", false)
        );
        // A declaration moves.
        let decl = "sequenceDiagram\n    participant A\n    participant B as Bob\n    A->>B: hi\n";
        assert_eq!(
            apply(decl, move_participant(decl, "B", false)),
            "sequenceDiagram\n    participant B as Bob\n    participant A\n    A->>B: hi\n"
        );
        // Both first named by one message.
        let msg = "sequenceDiagram\n    A->>B: hi\n";
        assert_eq!(
            apply(msg, move_participant(msg, "B", false)),
            "sequenceDiagram\n    participant B\n    A->>B: hi\n"
        );
        assert!(move_participant(SRC, "A", false).is_none());
        assert!(move_participant(SRC, "B", true).is_none());
        // Out of a box would change it.
        let boxed =
            "sequenceDiagram\n    box Team\n    participant A\n    end\n    participant B\n";
        assert!(move_participant(boxed, "B", false).is_none());
    }

    #[test]
    fn adds_participants_and_messages() {
        let (id, e) = add_participant(SRC, "New; one");
        assert_eq!(id, "P1");
        let out = e.apply(SRC);
        assert!(
            out.ends_with("    participant P1 as New#59; one\n"),
            "{out}"
        );
        let s = seq(&out);
        assert_eq!(s.participants[2].label, ["New; one"]);

        let out = add_message(&out, "A", "P1", "two\nlines").apply(&out);
        assert!(out.ends_with("    A->>P1: two<br>lines\n"), "{out}");
        let s = seq(&out);
        assert_eq!(s.messages().last().unwrap().text, ["two", "lines"]);
        let out = add_message("sequenceDiagram", "A", "B", "").apply("sequenceDiagram");
        assert_eq!(out, "sequenceDiagram\n    A->>B:\n");
        assert_eq!(seq(&out).messages().count(), 1);
    }

    #[test]
    fn labels_participants() {
        // The alias of the declaration.
        let out = apply(SRC, set_participant_label(SRC, "A", "Ann"));
        assert!(out.contains("participant A as Ann\n"), "{out}");
        // Back to the id drops `as`.
        let out = apply(SRC, set_participant_label(SRC, "A", "A"));
        assert!(out.contains("participant A\n"), "{out}");
        assert_eq!(seq(&out).participants[0].label, ["A"]);
        // Undeclared: a declaration before its first mention, keeping its place.
        let out = apply(SRC, set_participant_label(SRC, "B", "Bob"));
        assert!(
            out.contains("    participant B as Bob\n    A->>B: hi\n"),
            "{out}"
        );
        let s = seq(&out);
        assert_eq!(s.participants[1].id, "B");
        assert_eq!(s.participants[1].label, ["Bob"]);
        assert_eq!(set_participant_label(SRC, "B", "B"), None);
        assert_eq!(set_participant_label(SRC, "Z", "Zed"), None);
        assert_eq!(set_participant_label(SRC, "A", "Alice"), None);
    }

    #[test]
    fn declares_a_participant_where_it_is_first_named() {
        let order = |src: &str| -> Vec<String> {
            seq(src).participants.into_iter().map(|p| p.id).collect()
        };
        let src = "sequenceDiagram\n    A->>C: hi; C->>B: yo\n";
        let out = apply(src, set_participant_label(src, "B", "Bob"));
        assert_eq!(
            out,
            "sequenceDiagram\n    A->>C: hi; participant B as Bob; C->>B: yo\n"
        );
        assert_eq!(order(&out), ["A", "C", "B"]);
        assert_eq!(seq(&out).participants[2].label, ["Bob"]);
        assert_eq!(seq(&out).messages().count(), 2);
    }

    #[test]
    fn drops_the_alias_of_every_declaration() {
        let src = "sequenceDiagram\n    participant A as Alice\n    participant A\n    A->>A: hi\n";
        let out = apply(src, set_participant_label(src, "A", "A"));
        assert_eq!(
            out,
            "sequenceDiagram\n    participant A\n    participant A\n    A->>A: hi\n"
        );
        assert_eq!(seq(&out).participants[0].label, ["A"]);
        let src = "sequenceDiagram\n    participant A@{ \"alias\": \"Bob\" }\n    A->>A: hi\n";
        let out = apply(src, set_participant_label(src, "A", ""));
        assert_eq!(out, "sequenceDiagram\n    participant A\n    A->>A: hi\n");
        let src =
            "sequenceDiagram\n    participant A@{ \"type\": \"database\", \"alias\": \"Bob\" }\n";
        let out = apply(src, set_participant_label(src, "A", "A"));
        assert_eq!(
            out,
            "sequenceDiagram\n    participant A@{ \"type\": \"database\" }\n"
        );
        assert_eq!(seq(&out).participants[0].label, ["A"]);
    }

    #[test]
    fn deletes_the_close_of_a_deleted_activation() {
        let check = |src: &str, out: &str| {
            assert_eq!(apply(src, delete(src, &[], &[0])), out);
            let (_, problems) = super::super::parse(out).lower();
            assert!(problems.is_empty(), "{problems:?}");
        };
        check(
            "sequenceDiagram\n    A->>+B: hi\n    B-->>-A: bye\n",
            "sequenceDiagram\n    B-->>A: bye\n",
        );
        check(
            "sequenceDiagram\n    A->>+B: hi\n    deactivate B\n    A->>B: x\n",
            "sequenceDiagram\n    A->>B: x\n",
        );
        // Nested: the outer close goes, the inner pair stays.
        check(
            "sequenceDiagram\n    A->>+B: a\n    A->>+B: b\n    B-->>-A: c\n    B-->>-A: d\n",
            "sequenceDiagram\n    A->>+B: b\n    B-->>-A: c\n    B-->>A: d\n",
        );
        // Both deleted: nothing else changes.
        let src = "sequenceDiagram\n    A->>+B: hi\n    B-->>-A: bye\n    A->>B: x\n";
        assert_eq!(
            apply(src, delete(src, &[], &[0, 1])),
            "sequenceDiagram\n    A->>B: x\n"
        );
        // Statements sharing a line both go.
        let src = "sequenceDiagram\n    A->>+B: hi; deactivate B\n    A->>B: x\n";
        assert_eq!(
            apply(src, delete(src, &[], &[0])),
            "sequenceDiagram\n    A->>B: x\n"
        );
    }

    #[test]
    fn labels_a_participant_ahead_of_a_comment() {
        let src =
            "sequenceDiagram\n    participant A@{ \"type\": \"database\" } %% db\n    A->>A: hi\n";
        let out = apply(src, set_participant_label(src, "A", "Ann"));
        // A comment after the alias would be part of it: it moves to its own line.
        assert!(
            out.contains("participant A@{ \"type\": \"database\" } as Ann\n    %% db\n    A->>A"),
            "{out}"
        );
        assert_eq!(seq(&out).participants[0].label, ["Ann"]);
        let plain = "sequenceDiagram\n    participant A\n    A->>A: hi\n";
        let out = apply(plain, set_participant_label(plain, "A", "Ann"));
        assert!(out.contains("    participant A as Ann\n    A->>A"), "{out}");
    }

    #[test]
    fn sets_message_text() {
        let out = apply(SRC, set_message_text(SRC, 1, "again"));
        assert!(out.contains("B-->>A: again; A->>A: self"), "{out}");
        let out = apply(SRC, set_message_text(SRC, 2, "me"));
        assert!(out.contains("A->>A: me\n"), "{out}");
        let src = "sequenceDiagram\nA->>B\nA->>B:\n";
        let out = apply(src, set_message_text(src, 0, "x"));
        let out = apply(&out, set_message_text(&out, 1, "y"));
        assert_eq!(out, "sequenceDiagram\nA->>B: x\nA->>B: y\n");
        assert_eq!(set_message_text(SRC, 3, "x"), None);
        assert_eq!(set_message_text(SRC, 0, "hi"), None);
    }

    #[test]
    fn ranges() {
        let at = |r: Option<Range<usize>>| &SRC[r.unwrap()];
        assert_eq!(at(message_range(SRC, 0)), "A->>B: hi");
        assert_eq!(at(message_range(SRC, 2)), "A->>A: self");
        assert_eq!(message_range(SRC, 3), None);
        assert_eq!(at(participant_range(SRC, "B")), "B");
        let r = participant_range(SRC, "A").unwrap();
        assert_eq!(r.start, SRC.find("A as").unwrap());
        assert_eq!(participant_range(SRC, "Z"), None);
    }

    #[test]
    fn messages_count_as_lowering_does() {
        // A message the parser could not read is not one of the diagram's messages.
        let src = "sequenceDiagram\n->>B: broken\nA->>B: one\n";
        assert_eq!(seq(src).messages().count(), 1);
        let out = apply(src, set_message_text(src, 0, "first"));
        assert!(out.ends_with("A->>B: first\n"), "{out}");
    }

    #[test]
    fn deletes() {
        let out = apply(SRC, delete(SRC, &[], &[0]));
        assert_eq!(
            out,
            "sequenceDiagram\n    participant A as Alice\n    note over B: n\n    B-->>A: back; A->>A: self\n"
        );
        let out = apply(SRC, delete(SRC, &[], &[1]));
        assert!(out.ends_with("    A->>A: self\n"), "{out}");
        let out = apply(SRC, delete(SRC, &[], &[2]));
        assert!(out.ends_with("    B-->>A: back\n"), "{out}");
        // A participant takes every statement naming it.
        let out = apply(SRC, delete(SRC, &["B"], &[]));
        assert_eq!(
            out,
            "sequenceDiagram\n    participant A as Alice\n    A->>A: self\n"
        );
        let s = seq(&out);
        assert_eq!(s.participants.len(), 1);
        assert_eq!(delete(SRC, &["Z"], &[9]), None);
    }
}
