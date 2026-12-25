//! Collects a sequence diagram's participants and events (MSEQ-2).

use rowan::TextRange;

use super::{
    Arrow, Block, BlockKind, Divider, Event, Group, Message, Note, NoteSide, Number, Participant,
    ParticipantKind, Sequence, Text,
};
use crate::diagnostic::Diagnostic;
use crate::flowchart::{Click, Delim, formula, text};
use crate::lines::{MAX_DEPTH, too_deep};
use crate::scene::parse_color;
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{SyntaxNode, SyntaxToken};

pub(crate) fn lower(root: &SyntaxNode) -> (Sequence, Vec<Diagnostic>) {
    lower_with_messages(root).0
}

/// `lower`, and the range of the statement each message came from, in order.
pub(crate) fn lower_with_messages(
    root: &SyntaxNode,
) -> ((Sequence, Vec<Diagnostic>), Vec<TextRange>) {
    let mut l = Lower::default();
    for el in root.children_with_tokens() {
        if el.kind() == FRONTMATTER
            && let Some(tok) = el.as_token()
        {
            l.title = text::frontmatter_title(tok.text());
        }
    }
    for stmt in root.children() {
        // A statement the parser could not read is reported there and skipped here.
        if stmt.descendants().any(|n| n.kind() == ERROR) {
            continue;
        }
        // Inside a block nested too deep, only the statements that open and close blocks count.
        if l.skipped > 0 && stmt.kind() != SEQ_STMT {
            continue;
        }
        if matches!(l.stack.last(), Some(Open::Group(_))) && !in_box(&stmt) {
            l.error(
                stmt.text_range(),
                "a `box` holds only `participant` and `actor` declarations",
            );
        }
        match stmt.kind() {
            PARTICIPANT_STMT => l.participant(&stmt),
            MESSAGE_STMT => l.message(&stmt),
            NOTE_STMT => l.note(&stmt),
            SEQ_STMT => l.keyword(&stmt),
            TITLE_STMT => {
                l.title = text_of(&stmt, TEXT)
                    .map(|t| text::decode_entities(&t))
                    .filter(|s| !s.is_empty());
            }
            ACC_TITLE_STMT => l.seq.acc_title = text_of(&stmt, ACC_TEXT),
            ACC_DESCR_STMT => l.seq.acc_descr = text_of(&stmt, ACC_TEXT),
            _ => {}
        }
    }
    let messages = std::mem::take(&mut l.messages);
    (l.finish(), messages)
}

/// Whether `stmt` may be in a `box`: a declaration without `create`, or the closing `end`. A
/// nested `box` has its own error.
fn in_box(stmt: &SyntaxNode) -> bool {
    let kw = token(stmt, SEQ_KW).map(|k| k.text().to_ascii_lowercase());
    match stmt.kind() {
        PARTICIPANT_STMT => kw.as_deref() != Some("create"),
        SEQ_STMT => matches!(kw.as_deref(), Some("end" | "box")),
        _ => false,
    }
}

/// A `box` or block waiting for its `end`.
enum Open {
    Group(TextRange),
    Block(BlockKind, TextRange),
}

#[derive(Default)]
struct Lower {
    seq: Sequence,
    diagnostics: Vec<Diagnostic>,
    title: Option<String>,
    stack: Vec<Open>,
    /// How many blocks are open past the nesting limit; their content is left out (LANGS-8).
    skipped: usize,
    /// Whether the nesting limit has been reported for blocks, and for activations.
    deep_block: bool,
    deep_activation: bool,
    /// Where each participant's open activations began.
    active: Vec<Vec<TextRange>>,
    /// Whether `autonumber` is on.
    numbering: bool,
    /// The next `autonumber` number and the step; 0 means the default of 1.
    /// Messages advance it even while numbering is off, as Mermaid does.
    counter: (Number, Number),
    /// The index of each participant id.
    ids: std::collections::HashMap<String, usize>,
    /// The statement of each message, in order.
    messages: Vec<TextRange>,
}

fn token(node: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == kind)
}

fn tokens(node: &SyntaxNode, kind: SyntaxKind) -> Vec<SyntaxToken> {
    node.descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == kind)
        .collect()
}

fn text_of(node: &SyntaxNode, kind: SyntaxKind) -> Option<String> {
    token(node, kind).map(|t| t.text().trim().to_owned())
}

/// Display text: entity codes decoded and split at `<br>`.
fn display(s: &str) -> Text {
    crate::lines::split_br(&text::decode_entities(s))
}

/// The color and title of `box TEXT`: a leading CSS color, if any, then the title.
fn group(s: &str) -> Group {
    let s = s.trim();
    let color_len = if s.get(..3).is_some_and(|w| w.eq_ignore_ascii_case("rgb")) {
        s.find(')').map_or(0, |i| i + 1)
    } else {
        let word = s.find(char::is_whitespace).unwrap_or(s.len());
        if parse_color(&s[..word]).is_some() {
            word
        } else {
            0
        }
    };
    let title = display(s[color_len..].trim()).join("\n");
    Group {
        color: (color_len > 0).then(|| s[..color_len].to_owned()),
        title: (!title.is_empty()).then_some(title),
        parent: None,
    }
}

const NUMBERS: &str = "expected `off`, or a start number and a step of at most two decimals";

impl Lower {
    fn error(&mut self, range: TextRange, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, message));
    }

    fn warning(&mut self, range: TextRange, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::warning(range, message));
    }

    /// Reports each `$$...$$` formula in `text` that does not typeset (LEMB-4, LEMB-5). `token`
    /// is the source text it came from, when it has one.
    fn check_math(&mut self, token: Option<&SyntaxToken>, text: &[String], fallback: TextRange) {
        let found = formula::check_text(token, text, fallback, Delim::DollarRaw);
        self.diagnostics.extend(found);
    }

    /// The label of the block or divider `stmt` as the model keeps it, its lines separated by
    /// `\n`, with the formulas in it checked.
    fn label(&mut self, stmt: &SyntaxNode, label: &str) -> String {
        let text = display(label);
        self.check_math(token(stmt, TEXT).as_ref(), &text, stmt.text_range());
        text.join("\n")
    }

    fn find(&self, id: &str) -> Option<usize> {
        self.ids.get(id).copied()
    }

    /// The participant named `id`, added on first mention.
    fn ensure(&mut self, id: &str) -> usize {
        if let Some(i) = self.find(id) {
            return i;
        }
        self.ids.insert(id.to_owned(), self.seq.participants.len());
        self.seq.participants.push(Participant::new(
            id,
            display(id),
            ParticipantKind::Participant,
        ));
        self.active.push(Vec::new());
        self.seq.participants.len() - 1
    }

    fn current_group(&self) -> Option<usize> {
        self.stack
            .iter()
            .any(|o| matches!(o, Open::Group(_)))
            .then(|| self.seq.groups.len() - 1)
    }

    fn participant(&mut self, stmt: &SyntaxNode) {
        let keywords = tokens(stmt, SEQ_KW);
        let create = keywords
            .first()
            .is_some_and(|k| k.text().eq_ignore_ascii_case("create"));
        let actor = keywords
            .last()
            .is_some_and(|k| k.text().eq_ignore_ascii_case("actor"));
        let Some(id) = text_of(stmt, IDENT) else {
            return;
        };
        let mut kind = if actor {
            ParticipantKind::Actor
        } else {
            ParticipantKind::Participant
        };
        let mut label = text_of(stmt, TEXT).filter(|s| !s.is_empty());
        let mut source = token(stmt, TEXT);
        if let Some(body) = token(stmt, META_BODY) {
            let (entries, _) = text::metadata(body.text());
            for (key, value) in entries {
                match key.trim_matches('"') {
                    "type" => match ParticipantKind::from_type(&value) {
                        Some(k) => kind = k,
                        None => self.warning(
                            body.text_range(),
                            format!("unknown participant type `{value}`; drawing a box"),
                        ),
                    },
                    "alias" if label.is_none() => {
                        label = Some(value);
                        source = Some(body.clone());
                    }
                    _ => {}
                }
            }
        }
        if create && self.find(&id).is_some() {
            self.error(
                stmt.text_range(),
                format!("`{id}` already exists; `create` comes before its first mention"),
            );
            return;
        }
        let group = self.current_group();
        let i = self.ensure(&id);
        if let (Some(old), Some(new)) = (self.seq.participants[i].group, group)
            && old != new
        {
            self.error(
                stmt.text_range(),
                format!("`{id}` is already in another `box`"),
            );
            return;
        }
        self.seq.participants[i].kind = kind;
        if let Some(label) = label {
            let text = display(&label);
            self.check_math(source.as_ref(), &text, stmt.text_range());
            self.seq.participants[i].label = text;
        }
        let p = &mut self.seq.participants[i];
        if group.is_some() {
            p.group = group;
        }
        if create {
            self.seq.events.push(Event::Create(i));
        }
    }

    /// Opens an activation of participant `i`; whether it is drawn. One nested more than
    /// `MAX_DEPTH` deep is tracked, so its `deactivate` pairs up, but not drawn (LANGS-8).
    fn activate(&mut self, i: usize, range: TextRange) -> bool {
        let drawn = self.active[i].len() < MAX_DEPTH;
        if !drawn && !std::mem::replace(&mut self.deep_activation, true) {
            self.error(range, too_deep("activations", MAX_DEPTH));
        }
        self.active[i].push(range);
        drawn
    }

    /// Closes participant `i`'s latest activation; whether a drawn one closed. Reports one that
    /// is not open at `range()`.
    fn deactivate(&mut self, i: usize, range: impl FnOnce() -> TextRange) -> bool {
        if self.active[i].pop().is_none() {
            let id = self.seq.participants[i].id.clone();
            self.error(range(), format!("`{id}` is not active"));
            return false;
        }
        self.active[i].len() < MAX_DEPTH
    }

    fn message(&mut self, stmt: &SyntaxNode) {
        let ids = tokens(stmt, IDENT);
        let (Some(from), Some(to), Some(arrow_token)) =
            (ids.first(), ids.get(1), token(stmt, ARROW))
        else {
            return;
        };
        let Some(arrow) = Arrow::parse(arrow_token.text()) else {
            return;
        };
        let from = self.ensure(from.text().trim());
        let to = self.ensure(to.text().trim());
        let circles = {
            let at = arrow_token.text_range().start();
            let circle = |before: bool| {
                (tokens(stmt, CENTRAL).iter()).any(|c| (c.text_range().start() < at) == before)
            };
            [circle(true), circle(false)]
        };
        let activation = token(stmt, ACTIVATION);
        let mut activate = activation.as_ref().is_some_and(|a| a.text() == "+");
        let mut deactivate = activation.as_ref().is_some_and(|a| a.text() == "-");
        if deactivate {
            deactivate = self.deactivate(from, || {
                activation
                    .as_ref()
                    .map_or(stmt.text_range(), |a| a.text_range())
            });
        }
        if activate {
            activate = self.activate(to, stmt.text_range());
        }
        let or_one = |n: Number| if n.0 == 0 { Number::whole(1) } else { n };
        let (n, step) = (or_one(self.counter.0), or_one(self.counter.1));
        self.counter = (Number(n.0.saturating_add(step.0)), step);
        let number = self.numbering.then_some(n);
        let text = text_of(stmt, TEXT).map_or_else(Vec::new, |t| display(&t));
        self.check_math(token(stmt, TEXT).as_ref(), &text, stmt.text_range());
        self.messages.push(stmt.text_range());
        self.seq.events.push(Event::Message(Message {
            activate,
            deactivate,
            circles,
            number,
            ..Message::new(from, to, arrow, text)
        }));
    }

    fn note(&mut self, stmt: &SyntaxNode) {
        let side = match token(stmt, SIDE).map(|s| s.text().to_ascii_lowercase()) {
            Some(s) if s == "left" => NoteSide::Left,
            Some(s) if s == "right" => NoteSide::Right,
            _ => NoteSide::Over,
        };
        let mut names = tokens(stmt, IDENT);
        let most = if side == NoteSide::Over { 2 } else { 1 };
        if names.len() > most {
            let message = if most == 1 {
                "a note beside a participant names one; use `note over A,B` for two"
            } else {
                "a note goes over one or two participants"
            };
            self.error(names[most].text_range(), message);
            names.truncate(most);
        }
        let participants = names.iter().map(|n| self.ensure(n.text())).collect();
        let text = text_of(stmt, TEXT).map_or_else(Vec::new, |t| display(&t));
        self.check_math(token(stmt, TEXT).as_ref(), &text, stmt.text_range());
        self.seq
            .events
            .push(Event::Note(Note::new(side, participants, text)));
    }

    fn keyword(&mut self, stmt: &SyntaxNode) {
        let Some(kw) = token(stmt, SEQ_KW) else {
            return;
        };
        let kw = kw.text().to_ascii_lowercase();
        let range = stmt.text_range();
        let label = text_of(stmt, TEXT).unwrap_or_default();
        let name = text_of(stmt, IDENT);
        let kind = match kw.as_str() {
            "loop" => Some(BlockKind::Loop),
            "alt" => Some(BlockKind::Alt),
            "opt" => Some(BlockKind::Opt),
            "par" | "par_over" => Some(BlockKind::Par),
            "critical" => Some(BlockKind::Critical),
            "break" => Some(BlockKind::Break),
            "rect" => Some(BlockKind::Rect),
            _ => None,
        };
        if self.skipped > 0 {
            if kind.is_some() || kw == "box" {
                self.skipped += 1;
            } else if kw == "end" {
                self.skipped -= 1;
            }
            return;
        }
        if let Some(kind) = kind {
            let open = self.stack.iter().filter(|o| matches!(o, Open::Block(..)));
            if open.count() >= MAX_DEPTH {
                if !std::mem::replace(&mut self.deep_block, true) {
                    self.error(range, too_deep("blocks", MAX_DEPTH));
                }
                self.skipped = 1;
                return;
            }
            self.stack.push(Open::Block(kind, range));
            // A `rect` label is a color, not text.
            let label = match kind {
                BlockKind::Rect => label,
                _ => self.label(stmt, &label),
            };
            self.seq.events.push(Event::Start(Block::new(kind, label)));
            return;
        }
        match kw.as_str() {
            "activate" => {
                let Some(name) = name else { return };
                let i = self.ensure(&name);
                if self.activate(i, range) {
                    self.seq.events.push(Event::Activate(i, None));
                }
            }
            "deactivate" => {
                let Some(name) = name else { return };
                let i = self.ensure(&name);
                if self.deactivate(i, || range) {
                    self.seq.events.push(Event::Deactivate(i));
                }
            }
            "destroy" => {
                let Some(name) = name else { return };
                let i = self.ensure(&name);
                self.seq.events.push(Event::Destroy(i));
            }
            "autonumber" => self.autonumber(&label, range),
            "box" => {
                if self.stack.iter().any(|o| matches!(o, Open::Block(..))) {
                    self.error(range, "a `box` cannot be inside a block");
                } else if self.current_group().is_some() {
                    self.error(range, "a `box` cannot be inside another `box`");
                }
                self.seq.groups.push(group(&label));
                self.stack.push(Open::Group(range));
            }
            "else" | "and" | "option" => {
                let owner = match kw.as_str() {
                    "else" => BlockKind::Alt,
                    "and" => BlockKind::Par,
                    _ => BlockKind::Critical,
                };
                match self.stack.last() {
                    Some(Open::Block(k, _)) if *k == owner => {
                        let label = self.label(stmt, &label);
                        self.seq.events.push(Event::Divider(Divider::new(label)));
                    }
                    _ => self.error(
                        range,
                        format!("`{kw}` belongs in an `{}` block", owner.keyword()),
                    ),
                }
            }
            "link" | "links" => {
                let Some(name) = name else {
                    let form = match kw.as_str() {
                        "link" => "`link NAME: TEXT @ URL`",
                        _ => "`links NAME: {\"TEXT\": \"URL\"}`",
                    };
                    return self.error(range, format!("expected {form}"));
                };
                let i = self.ensure(&name);
                self.links(i, &kw, &label, range);
            }
            "end" => match self.stack.pop() {
                Some(Open::Block(..)) => self.seq.events.push(Event::End),
                Some(Open::Group(_)) => {}
                None => self.error(range, "`end` without a block or `box` to close"),
            },
            _ => self.warning(
                range,
                format!("`{kw}` is not supported in sequence diagrams; ignoring it"),
            ),
        }
    }

    /// `link NAME: TEXT @ URL`, or `links NAME: {"TEXT": "URL", ...}` (MSEQ-6). Mermaid lists the
    /// links in a menu; here the first is the participant's, with its text as the tooltip.
    fn links(&mut self, i: usize, kw: &str, args: &str, range: TextRange) {
        let mut links: Vec<(String, String)> = Vec::new();
        if kw == "link" {
            if let Some((text, url)) = args.split_once('@') {
                links.push((text::decode_entities(text), url.to_owned()));
            }
        } else if let Some(body) = args.strip_prefix('{').and_then(|a| a.strip_suffix('}')) {
            links.extend(text::metadata(body).0);
        }
        let mut links = links.into_iter().filter(|(_, url)| !url.trim().is_empty());
        let Some((text, url)) = links.next() else {
            let form = match kw {
                "link" => "`TEXT @ URL`",
                _ => "`{\"TEXT\": \"URL\"}`",
            };
            return self.warning(
                range,
                format!("expected {form} after the name; ignoring it"),
            );
        };
        let p = &mut self.seq.participants[i];
        let mut left_out = links.next().is_some();
        if p.click.is_some() {
            left_out = true;
        } else {
            let text = text.trim().trim_matches('"').trim();
            let click = Click::Link {
                url: url.trim().to_owned(),
                target: Some("_blank".to_owned()),
            };
            let problem = click.problem();
            p.tooltip = (!text.is_empty()).then(|| text.to_owned());
            p.click = Some(click);
            if let Some(problem) = problem {
                self.warning(range, problem);
            }
        }
        if left_out {
            let id = self.seq.participants[i].id.clone();
            self.warning(
                range,
                format!("only the first link of `{id}` is drawn; ignoring the others"),
            );
        }
    }

    /// `autonumber`, `autonumber off`, `autonumber START`, or `autonumber START STEP`.
    fn autonumber(&mut self, args: &str, range: TextRange) {
        let words: Vec<&str> = args.split_whitespace().collect();
        let number = |i: usize| words.get(i).map_or(Some(Number(0)), |w| Number::parse(w));
        match words.as_slice() {
            [off] if off.eq_ignore_ascii_case("off") => self.numbering = false,
            _ if words.len() <= 2 => match (number(0), number(1)) {
                (Some(start), Some(step)) => {
                    // Mermaid keeps the current number or step when it is
                    // absent or 0; a lone START sets the step to 1.
                    self.numbering = true;
                    if start.0 != 0 {
                        self.counter.0 = start;
                    }
                    let step = if words.len() == 1 {
                        Number::whole(1)
                    } else {
                        step
                    };
                    if step.0 != 0 {
                        self.counter.1 = step;
                    }
                }
                _ => self.error(range, NUMBERS),
            },
            _ => self.error(range, NUMBERS),
        }
    }

    fn finish(mut self) -> (Sequence, Vec<Diagnostic>) {
        while let Some(open) = self.stack.pop() {
            match open {
                Open::Block(kind, range) => {
                    let kw = kind.keyword();
                    self.error(range, format!("unclosed `{kw}`: expected `end`"));
                    self.seq.events.push(Event::End);
                }
                Open::Group(range) => self.error(range, "unclosed `box`: expected `end`"),
            }
        }
        for i in 0..self.active.len() {
            if let Some(&range) = self.active[i].last() {
                let id = self.seq.participants[i].id.clone();
                self.warning(range, format!("`{id}` is still active at the end"));
            }
        }
        self.seq.title = self.title;
        self.seq.math = Some(Delim::DollarRaw);
        (self.seq, self.diagnostics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups() {
        let g = group("Aqua Alice & John");
        assert_eq!(g.color.as_deref(), Some("Aqua"));
        assert_eq!(g.title.as_deref(), Some("Alice & John"));
        let g = group("rgb(33, 66, 99) Team");
        assert_eq!(g.color.as_deref(), Some("rgb(33, 66, 99)"));
        assert_eq!(g.title.as_deref(), Some("Team"));
        let g = group("Backend services");
        assert_eq!(g.color, None);
        assert_eq!(g.title.as_deref(), Some("Backend services"));
        assert_eq!(group(""), Group::default());
    }
}
