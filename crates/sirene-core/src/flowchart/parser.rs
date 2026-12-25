//! Scannerless recursive-descent parser producing a lossless rowan tree.
//!
//! Every byte of input is emitted as exactly one token, so the tree's text always equals the
//! input (FLOWCH-1). Errors are recorded as diagnostics and confined to the statement they occur
//! in (FLOWCH-2).

use rowan::{GreenNode, TextRange, TextSize};

use super::scan::{self, Opener, Stroke};
use crate::diagnostic::Diagnostic;
use crate::diagram::Kind;
use crate::green::Builder;
use crate::lines::{DirectiveEnd, MAX_DEPTH, MetaClose, Next, end_block_len, too_deep};
use crate::syntax::SyntaxKind::{self, *};

pub(crate) fn parse(src: &str) -> (GreenNode, Vec<Diagnostic>) {
    if let Some(rejected) = crate::lines::oversized(src) {
        return rejected;
    }
    let mut p = Parser {
        src,
        pos: 0,
        builder: Builder::new(),
        diagnostics: Vec::new(),
        agentflow: false,
        stop: None,
        closers: Closers::default(),
    };
    p.root();
    (p.builder.finish(), p.diagnostics)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    builder: Builder,
    diagnostics: Vec<Diagnostic>,
    /// An `agentflow-beta` diagram (MAGF-1): `flow` containers, `global` blocks,
    /// `connector` declarations, and only `-->`, `--x`, and `-.-` edges.
    agentflow: bool,
    /// `(from, at)`: the first label stop character at or after `from` is at `at`, so labels
    /// starting in between need not scan again (a stop may be far ahead of many labels).
    stop: Option<(usize, usize)>,
    /// The next closer of each opener that may span lines, so unclosed openers on many lines
    /// do not each rescan the rest.
    closers: Closers,
}

#[derive(Default)]
struct Closers {
    quote: Next,
    md_quote: Next,
    brace: Next,
    meta: MetaClose,
    directive: DirectiveEnd,
}

/// Mermaid's other diagram types, by the keyword that starts them.
const OTHER_DIAGRAMS: &[&str] = &[
    "architecture",
    "architecture-beta",
    "block",
    "block-beta",
    "C4Component",
    "C4Container",
    "C4Context",
    "C4Deployment",
    "C4Dynamic",
    "classDiagram",
    "classDiagram-v2",
    "erDiagram",
    "gantt",
    "gitGraph",
    "journey",
    "kanban",
    "mindmap",
    "packet",
    "packet-beta",
    "pie",
    "quadrantChart",
    "radar-beta",
    "requirementDiagram",
    "sankey",
    "sankey-beta",
    "sequenceDiagram",
    "stateDiagram",
    "stateDiagram-v2",
    "timeline",
    "treemap",
    "treemap-beta",
    "xychart",
    "xychart-beta",
    "zenuml",
];

/// The other diagram type `r` starts with, if any (FLOWCH-16).
pub(super) fn other_diagram(r: &str) -> Option<&str> {
    let end = r
        .find(|c: char| c.is_whitespace() || c == ';' || c == ':')
        .unwrap_or(r.len());
    let word = &r[..end];
    OTHER_DIAGRAMS.contains(&word).then_some(word)
}

/// The message for `r` after a node, which is neither an edge nor the end of the statement.
fn after_node(r: &str) -> &'static str {
    match r.as_bytes() {
        [b'-', b'>', ..] => "`->` is not an edge; write `-->`",
        [b'=', b'>', ..] => "`=>` is not an edge; write `==>`",
        [b'<', b'-' | b'=', ..] => "an edge has no head only at its start; swap its ends",
        [b'-', ..] => "`-` is not an edge; write `---` or `-->`",
        _ => "expected an edge such as `-->`, `&`, a new line, or `;`",
    }
}

/// What a source without a known header is not read as.
enum Skipped {
    Nothing,
    /// Its first statement, a misspelled flowchart header.
    Statement,
    /// All of it, as it is no flowchart.
    All,
}

/// The message for a source `r` that starts with no diagram type (FLOWCH-4), and what to skip.
fn no_header(r: &str) -> (String, Skipped) {
    if r.is_empty() {
        let message = "there is no diagram; one starts with its type, such as `flowchart LR`";
        return (message.to_owned(), Skipped::Nothing);
    }
    if r.starts_with("```") || r.starts_with("~~~") {
        let message = "a diagram has no Markdown fence; leave this line and the closing one out";
        return (message.to_owned(), Skipped::All);
    }
    if r.lines().any(|l| l.trim_start().starts_with("@end")) {
        let message = "a PlantUML diagram starts with `@startuml` or another `@start` line";
        return (message.to_owned(), Skipped::All);
    }
    let end = r
        .find(|c: char| c.is_whitespace() || matches!(c, ';' | ':'))
        .unwrap_or(r.len());
    let (word, rest) = r.split_at(end);
    // A node with an edge or shape is a flowchart without its header.
    let node = scan::edge_start(&rest[crate::lines::ws_len(rest)..]);
    if let Some((header, kind)) = (!node).then(|| similar_header(word)).flatten() {
        let skipped = match kind {
            Kind::Flowchart => Skipped::Statement,
            _ => Skipped::All,
        };
        let message = if header == word {
            "a DOT graph starts with `digraph {` or `digraph name {`".to_owned()
        } else {
            format!("unknown diagram type `{word}`; did you mean `{header}`?")
        };
        return (message, skipped);
    }
    let message = "expected a diagram type first, such as `flowchart LR` or `sequenceDiagram`";
    (message.to_owned(), Skipped::Nothing)
}

/// The header `word` is a misspelling or the start of: the same but for case, else the fewest
/// edits away.
fn similar_header(word: &str) -> Option<(&'static str, Kind)> {
    let lower = word.to_ascii_lowercase();
    // Longer than any header.
    if !(3..=40).contains(&word.len()) {
        return None;
    }
    let most = if word.len() < 5 { 1 } else { 2 };
    Kind::mermaid_headers()
        .into_iter()
        .chain([("digraph", Kind::Dot)])
        .filter_map(|(header, kind)| {
            let known = header.to_ascii_lowercase();
            let edits = crate::words::edits(&lower, &known);
            let begins = known.starts_with(&lower) && lower.len() > 3;
            let far = if begins || stem(&known) == stem(&lower) {
                1
            } else {
                edits
            };
            (far <= most).then_some((far, edits, header, kind))
        })
        .min_by_key(|&(far, edits, ..)| (far, edits))
        .map(|(_, _, header, kind)| (header, kind))
}

/// A lower case header without what some have after the type's name, so `pieChart` and
/// `usecaseDiagram` are like `pie` and `usecase-beta`.
fn stem(header: &str) -> &str {
    let mut s = header;
    for end in ["-beta", "-v2", "diagram", "chart", "graph"] {
        s = s.strip_suffix(end).filter(|s| !s.is_empty()).unwrap_or(s);
    }
    s
}

/// Whether `s` is an agentflow edge without a label: `-->` or `--x` (any length), or `-.-`
/// with any number of dots (MAGF-3).
fn agentflow_stroke(s: &str) -> bool {
    agentflow_arrow(s)
        || (s.len() >= 3
            && s.starts_with('-')
            && s.ends_with('-')
            && s[1..s.len() - 1].bytes().all(|b| b == b'.'))
}

/// Whether `s` is `-->` or `--x` with any number of dashes.
fn agentflow_arrow(s: &str) -> bool {
    let s = s.trim();
    s.len() >= 3
        && matches!(s.as_bytes()[s.len() - 1], b'>' | b'x')
        && s[..s.len() - 1].bytes().all(|b| b == b'-')
}

fn offset(n: usize) -> TextSize {
    TextSize::new(n.min(u32::MAX as usize) as u32)
}

impl<'a> Parser<'a> {
    // ---- primitives ----

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn at_eof(&self) -> bool {
        self.pos == self.src.len()
    }

    fn token(&mut self, kind: SyntaxKind, len: usize) {
        if len == 0 {
            return;
        }
        let text = &self.src[self.pos..self.pos + len];
        self.builder.token(kind.into(), text);
        self.pos += len;
    }

    fn start(&mut self, kind: SyntaxKind) {
        self.builder.start_node(kind.into());
    }

    fn finish(&mut self) {
        self.builder.finish_node();
    }

    fn error(&mut self, start: usize, end: usize, message: impl Into<String>) {
        let range = TextRange::new(offset(start), offset(end));
        self.diagnostics.push(Diagnostic::new(range, message));
    }

    /// Eats inline whitespace.
    fn ws(&mut self) {
        let n = crate::lines::ws_len(self.rest());
        if n > 0 {
            self.token(WHITESPACE, n);
        }
    }

    /// Eats inline whitespace only if `pred` holds for the text after it. Returns whether
    /// `pred` held.
    fn ws_then(&mut self, pred: impl FnOnce(&str) -> bool) -> bool {
        let n = crate::lines::ws_len(self.rest());
        if !pred(&self.rest()[n..]) {
            return false;
        }
        if n > 0 {
            self.token(WHITESPACE, n);
        }
        true
    }

    /// Whether only inline whitespace precedes the cursor on its line.
    fn at_line_start(&self) -> bool {
        crate::lines::only_space_before(self.src, self.pos)
    }

    /// Wraps the rest of the statement in an `ERROR` node and reports `message`.
    fn error_rest(&mut self, message: &str) {
        let start = self.pos;
        let len = crate::lines::stmt_len(self.rest());
        self.start(ERROR);
        if len > 0 {
            self.token(ERROR_TOKEN, len);
        }
        self.finish();
        self.error(start, start + len, message);
    }

    /// Reports `message` for whatever follows: a zero-width error at a statement end, or the
    /// remaining statement text wrapped in an `ERROR` node.
    fn fail(&mut self, message: &str) {
        if self.ws_then(|r| !crate::lines::is_stmt_end(r)) {
            self.error_rest(message);
        } else {
            self.error(self.pos, self.pos, message);
        }
    }

    /// Requires the statement to end here (after optional whitespace, which is left in place).
    fn end_of_statement(&mut self) {
        let n = crate::lines::ws_len(self.rest());
        if !crate::lines::is_stmt_end(&self.rest()[n..]) {
            self.fail("expected newline or `;`");
        }
    }

    // ---- document structure ----

    fn root(&mut self) {
        self.start(ROOT);
        self.frontmatter();
        self.trivia();
        let r = self.rest();
        if ["flowchart-elk", "flowchart", "graph", super::SWIMLANE]
            .iter()
            .any(|kw| scan::keyword(r, kw))
        {
            self.header();
        } else if scan::keyword(r, super::AGENTFLOW) {
            self.agentflow = true;
            self.header();
        } else if let Some(kind) = other_diagram(r) {
            // FLOWCH-16: the whole document is another diagram type; draw nothing of it.
            let start = self.pos;
            self.start(ERROR);
            self.token(ERROR_TOKEN, r.len());
            self.finish();
            self.error(
                start,
                start + kind.len(),
                format!(
                    "`{kind}` diagrams are not supported; sirene draws {}",
                    crate::diagram::DRAWN
                ),
            );
            self.finish();
            return;
        } else {
            let (message, skipped) = no_header(r);
            let end = self.pos + crate::lines::stmt_len(r);
            self.error(self.pos, end, message);
            let len = match skipped {
                Skipped::Nothing => 0,
                Skipped::Statement => crate::lines::stmt_len(r),
                Skipped::All => r.len(),
            };
            if len > 0 {
                self.start(ERROR);
                self.token(ERROR_TOKEN, len);
                self.finish();
            }
        }
        self.statements(0);
        self.finish();
    }

    /// FLOWCH-3: frontmatter block at the start of the source, after a byte order mark
    /// (LANGS-9).
    fn frontmatter(&mut self) {
        let bom = crate::lines::bom_len(self.src);
        if bom > 0 {
            self.token(WHITESPACE, bom);
        }
        let start = self.pos;
        let Some((len, closed)) = crate::lines::frontmatter_len(self.rest()) else {
            return;
        };
        if closed {
            self.token(FRONTMATTER, len);
        } else {
            self.start(ERROR);
            self.token(ERROR_TOKEN, len);
            self.finish();
            self.error(
                start,
                start + len,
                "unclosed frontmatter: expected a closing `---` line",
            );
        }
    }

    /// Whitespace, newlines, `;`, comments, and directives between statements (FLOWCH-3).
    fn trivia(&mut self) {
        loop {
            let r = self.rest();
            let ws = crate::lines::ws_len(r);
            let nl = crate::lines::newline_len(r);
            if ws > 0 {
                self.token(WHITESPACE, ws);
            } else if nl > 0 {
                self.token(NEWLINE, nl);
            } else if r.starts_with(';') {
                self.token(SEMI, 1);
            } else if r.starts_with("%%{") {
                self.directive();
            } else if r.starts_with("%%") && self.at_line_start() {
                self.token(COMMENT, crate::lines::line_len(r));
            } else {
                return;
            }
        }
    }

    fn directive(&mut self) {
        let start = self.pos;
        let (len, closed) = self.closers.directive.len(self.src, start);
        if closed {
            self.token(DIRECTIVE, len);
        } else {
            self.start(ERROR);
            self.token(ERROR_TOKEN, len);
            self.finish();
            self.error(start, start + 3, "unclosed directive: expected `}%%`");
        }
    }

    /// FLOWCH-4.
    fn header(&mut self) {
        self.start(HEADER);
        self.token(GRAPH_KW, scan::id_len(self.rest()));
        if self.ws_then(|r| !crate::lines::is_stmt_end(r)) {
            let n = scan::header_dir_len(self.rest());
            if n > 0 {
                self.token(DIR, n);
            } else {
                self.error_rest("expected a direction: TB, TD, BT, RL, or LR");
            }
        }
        self.finish();
        self.end_of_statement();
    }

    /// Parses statements until end of input or, when nested, an `end` keyword. Returns whether
    /// it stopped at `end`.
    fn statements(&mut self, depth: usize) -> bool {
        loop {
            self.trivia();
            if self.at_eof() {
                return false;
            }
            if depth > 0 && scan::keyword(self.rest(), "end") {
                return true;
            }
            self.statement(depth);
        }
    }

    /// FLOWCH-5.
    fn statement(&mut self, depth: usize) {
        let r = self.rest();
        let after_kw = |kw: &str| {
            let tail = &r[kw.len()..];
            tail[crate::lines::ws_len(tail)..].chars().next()
        };
        let container = if self.agentflow { "flow" } else { "subgraph" };
        if scan::keyword(r, container) {
            self.subgraph(depth, container);
        } else if self.agentflow && scan::keyword(r, "global") {
            self.global(depth);
        } else if self.agentflow && scan::keyword(r, "connector") {
            self.connector();
        } else if self.agentflow && scan::keyword(r, "subgraph") {
            self.error_rest("agentflow has no `subgraph`; use `flow`");
            return;
        } else if scan::keyword(r, "end") {
            let start = self.pos;
            self.start(ERROR);
            self.token(END_KW, 3);
            self.finish();
            let message = if self.agentflow {
                "`end` without a matching `flow` or `global`"
            } else {
                "`end` without a matching `subgraph`"
            };
            self.error(start, start + 3, message);
        } else if scan::keyword(r, "direction") {
            self.direction_stmt();
        } else if scan::keyword(r, "classDef") {
            self.class_def_stmt();
        } else if scan::keyword(r, "class") {
            self.class_stmt();
        } else if scan::keyword(r, "style") {
            self.style_stmt();
        } else if scan::keyword(r, "linkStyle") {
            self.link_style_stmt();
        } else if scan::keyword(r, "click") {
            self.click_stmt();
        } else if scan::keyword(r, "accTitle") && after_kw("accTitle") == Some(':') {
            self.acc_stmt(ACC_TITLE_STMT, ACC_TITLE_KW);
        } else if scan::keyword(r, "accDescr") && matches!(after_kw("accDescr"), Some(':' | '{')) {
            self.acc_stmt(ACC_DESCR_STMT, ACC_DESCR_KW);
        } else if scan::id_len(r) > 0 {
            self.vertex_stmt();
            let r = self.rest();
            let r = &r[crate::lines::ws_len(r)..];
            if !crate::lines::is_stmt_end(r) {
                let message = after_node(r);
                self.fail(message);
            }
            return;
        } else {
            self.error_rest("expected a statement");
            return;
        }
        self.end_of_statement();
    }

    // ---- vertex statements ----

    /// FLOWCH-6.
    fn vertex_stmt(&mut self) {
        self.start(VERTEX_STMT);
        self.group();
        while self.ws_then(scan::edge_start) {
            self.edge();
            if self.ws_then(|r| scan::id_len(r) > 0) {
                self.group();
            } else {
                self.fail("expected a node after the edge");
                break;
            }
        }
        self.finish();
    }

    fn group(&mut self) {
        self.start(NODE_GROUP);
        self.node();
        while self.ws_then(|r| r.starts_with('&')) {
            self.token(AMP, 1);
            if self.ws_then(|r| scan::id_len(r) > 0) {
                self.node();
            } else {
                self.fail("expected a node after `&`");
                break;
            }
        }
        self.finish();
    }

    /// FLOWCH-7.
    fn node(&mut self) {
        self.start(NODE);
        let start = self.pos;
        let n = scan::id_len(self.rest());
        self.token(IDENT, n);
        if &self.src[start..self.pos] == "end" {
            self.error(start, self.pos, "`end` is reserved and cannot be a node id");
        }
        if let Some((len, opener)) = scan::shape_open(self.rest()) {
            self.shape(len, opener);
        }
        if self.rest().starts_with(":::") {
            self.start(CLASS_SHORTHAND);
            self.token(TRIPLE_COLON, 3);
            let n = scan::id_len(self.rest());
            if n > 0 {
                self.token(IDENT, n);
            } else {
                self.error(self.pos, self.pos, "expected a class name after `:::`");
            }
            self.finish();
        }
        // Mermaid allows whitespace before shape data (`node SPACE shapeData`).
        if self.ws_then(|r| r.starts_with("@{")) {
            self.metadata();
        }
        self.finish();
    }

    /// Where the first label stop character at or after the cursor is, or the end of input.
    fn next_stop(&mut self) -> usize {
        if let Some((from, at)) = self.stop
            && (from..=at).contains(&self.pos)
        {
            return at;
        }
        let at = self.pos
            + self.src[self.pos..]
                .bytes()
                .position(scan::is_label_stop)
                .unwrap_or(self.src.len() - self.pos);
        self.stop = Some((self.pos, at));
        at
    }

    fn shape(&mut self, open_len: usize, opener: Opener) {
        self.start(SHAPE);
        let open = self.pos;
        self.token(SHAPE_OPEN, open_len);
        self.label(
            |r, stop| scan::shape_text_len_at(r, stop, opener),
            |r| scan::shape_close(r, opener).is_some(),
            [&self.src[open..open + open_len], scan::closers(opener)[0]],
        );
        match scan::shape_close(self.rest(), opener) {
            Some(n) => self.token(SHAPE_CLOSE, n),
            None => {
                let message = format!(
                    "unclosed `{}`: expected `{}`",
                    &self.src[open..open + open_len],
                    scan::closers(opener)[0]
                );
                self.error(open, open + open_len, message);
            }
        }
        self.finish();
    }

    /// FLOWCH-8. A quoted label is a string with optional surrounding whitespace; an unquoted
    /// label is a single `TEXT` token of `text_len` bytes, cut at the end of its line when
    /// `closes` does not hold where it stops.
    ///
    /// `text_len` gets the rest and the offset in it of the first `scan::is_label_stop`. Text
    /// with brackets that `closes` after them is read whole, with an error that shows it quoted
    /// in `around`.
    fn label(
        &mut self,
        text_len: impl Fn(&str, usize) -> usize,
        closes: impl Fn(&str) -> bool,
        around: [&str; 2],
    ) {
        self.start(LABEL);
        let r = self.rest();
        if r[crate::lines::ws_len(r)..].starts_with('"') {
            self.ws();
            self.string();
            self.ws();
        } else {
            let stop = self.next_stop() - self.pos;
            let r = self.rest();
            let mut len = text_len(r, stop);
            if !closes(&r[len..]) {
                let line = crate::lines::line_len(&r[..len]);
                let whole = (line == len).then(|| scan::bracketed_text_len(r, len, &closes));
                if let Some(whole) = whole.flatten()
                    && let Some(c) = r[len..].chars().next()
                {
                    let [open, close] = around;
                    let quoted = format!("needs quotes: `{open}\"...\"{close}`");
                    let message = match c {
                        '"' => format!("text with `\"` in it {quoted}, and `#quot;` for the `\"`"),
                        _ => format!("text with `{c}` in it {quoted}"),
                    };
                    let at = self.pos + len;
                    len = whole;
                    self.error(at, at + c.len_utf8(), message);
                } else {
                    len = line;
                }
            }
            if len > 0 {
                self.token(TEXT, len);
            }
        }
        self.finish();
    }

    /// A `"..."` or `` "`...`" `` string at the cursor; unclosed strings end at end of line.
    fn string(&mut self) {
        let r = self.rest();
        // As `scan::string_len` reads it.
        let (kind, len) = if r.starts_with("\"`") {
            let from = self.pos + 2;
            let at = self.closers.md_quote.find(self.src, from, "`\"");
            (MD_STRING, at.map(|at| at - from + 4))
        } else {
            let from = self.pos + 1;
            let at = self.closers.quote.find(self.src, from, "\"");
            (STRING, at.map(|at| at - from + 2))
        };
        match len {
            Some(n) => self.token(kind, n),
            None => {
                let start = self.pos;
                self.token(kind, crate::lines::line_len(r));
                self.error(start, start + 1, "unclosed string: expected `\"`");
            }
        }
    }

    /// FLOWCH-15.
    fn metadata(&mut self) {
        self.start(METADATA);
        let open = self.pos;
        self.token(META_OPEN, 2);
        let from = self.pos;
        match self.closers.meta.find(self.src, from).map(|at| at - from) {
            Some(n) => {
                if n > 0 {
                    self.token(META_BODY, n);
                }
                self.token(META_CLOSE, 1);
            }
            None => {
                let n = crate::lines::line_len(self.rest());
                if n > 0 {
                    self.token(META_BODY, n);
                }
                self.error(open, open + 2, "unclosed `@{`: expected `}`");
            }
        }
        self.finish();
    }

    /// FLOWCH-9.
    fn edge(&mut self) {
        self.start(EDGE);
        if let Some(n) = scan::edge_id_len(self.rest()) {
            self.start(EDGE_ID);
            self.token(IDENT, n);
            self.token(AT, 1);
            self.finish();
        }
        let start = self.pos;
        match scan::stroke(self.rest()) {
            Some(Stroke::Full(n)) => {
                self.token(STROKE, n);
                if self.agentflow && !agentflow_stroke(&self.src[start..self.pos]) {
                    self.agentflow_edge_error(start, self.pos);
                }
                if self.ws_then(|r| r.starts_with('|')) {
                    self.start(EDGE_LABEL);
                    let open = self.pos;
                    self.token(PIPE, 1);
                    self.label(|_, stop| stop, |r| r.starts_with('|'), ["|"; 2]);
                    if self.rest().starts_with('|') {
                        self.token(PIPE, 1);
                    } else {
                        self.error(open, open + 1, "unclosed `|`: expected `|`");
                    }
                    self.finish();
                }
            }
            Some(Stroke::Open(n, kind)) => {
                let open = self.pos;
                self.token(STROKE_OPEN, n);
                self.start(EDGE_LABEL);
                self.label(
                    |r, _| scan::inline_edge_text_len(r, kind),
                    |r| scan::closing_stroke(r, kind).is_some(),
                    ["-- ", " -->"],
                );
                self.finish();
                match scan::closing_stroke(self.rest(), kind) {
                    Some(m) => {
                        let close = self.pos;
                        self.token(STROKE, m);
                        let opened = self.src[open..open + n].trim_end();
                        if self.agentflow
                            && (opened != "--" || !agentflow_arrow(&self.src[close..self.pos]))
                        {
                            self.agentflow_edge_error(open, self.pos);
                        }
                    }
                    None => self.error(
                        open,
                        open + n,
                        "unclosed edge label: expected a closing stroke such as `-->`",
                    ),
                }
            }
            None => self.error(self.pos, self.pos, "expected an edge"),
        }
        self.finish();
    }

    /// MAGF-3: agentflow has only `-->`, `--x`, and `-.-` edges.
    fn agentflow_edge_error(&mut self, start: usize, end: usize) {
        let text: String = self.src[start..end]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        self.error(
            start,
            end,
            format!("`{text}` is not an agentflow edge; use `-->`, `--x`, or `-.-`"),
        );
    }

    // ---- other statements ----

    /// FLOWCH-10.
    fn subgraph(&mut self, depth: usize, keyword: &str) {
        let kw_start = self.pos;
        self.start(SUBGRAPH);
        self.start(SUBGRAPH_HEADER);
        self.token(SUBGRAPH_KW, keyword.len());
        if self.ws_then(|r| !crate::lines::is_stmt_end(r)) {
            let r = self.rest();
            let n = scan::id_len(r);
            let after = &r[n..];
            let after = &after[crate::lines::ws_len(after)..];
            if r.starts_with('"') {
                self.start(LABEL);
                self.string();
                self.finish();
            } else if n > 0 && after.starts_with('[') {
                self.token(IDENT, n);
                self.ws();
                self.shape(1, Opener::Rect);
                if self.agentflow && self.ws_then(|r| r.starts_with("@{")) {
                    self.metadata();
                }
            } else if n > 0 && crate::lines::is_stmt_end(after) {
                self.token(IDENT, n);
            } else if self.agentflow && n > 0 && after.starts_with("@{") {
                // MAGF-2: `flow id@{ ... }`.
                self.token(IDENT, n);
                self.ws();
                self.metadata();
            } else {
                let len = crate::lines::trim_end_len(r, crate::lines::stmt_len(r));
                self.start(LABEL);
                self.token(TEXT, len);
                self.finish();
            }
        }
        self.finish();
        self.end_of_statement();
        self.body(depth, kw_start, keyword);
        self.finish();
    }

    /// MAGF-2: `global` ... `end`; its nodes belong to no `flow`.
    fn global(&mut self, depth: usize) {
        let kw_start = self.pos;
        self.start(GLOBAL);
        self.token(GLOBAL_KW, "global".len());
        self.end_of_statement();
        self.body(depth, kw_start, "global");
        self.finish();
    }

    /// The statements of a container opened by `keyword` at `kw_start`, and its `end`. A
    /// container nested more than `MAX_DEPTH` deep is not read: its content is one `ERROR` node
    /// (LANGS-8).
    fn body(&mut self, depth: usize, kw_start: usize, keyword: &str) {
        let closed = if depth < MAX_DEPTH {
            self.statements(depth + 1)
        } else {
            self.trivia();
            let (openers, what): (&[&str], _) = if self.agentflow {
                (&["flow", "global"], "flows")
            } else {
                (&["subgraph"], "subgraphs")
            };
            let end = end_block_len(self.rest(), openers);
            let start = self.pos;
            let len = end.unwrap_or(self.rest().len());
            let line = crate::lines::line_len(self.rest()).min(len);
            self.error(start, start + line, too_deep(what, MAX_DEPTH));
            if len > 0 {
                self.start(ERROR);
                self.token(ERROR_TOKEN, len);
                self.finish();
            }
            end.is_some()
        };
        if closed {
            self.token(END_KW, "end".len());
        } else {
            self.error(
                kw_start,
                kw_start + keyword.len(),
                format!("unclosed `{keyword}`: expected `end`"),
            );
        }
    }

    /// MAGF-2: `connector id["Title"]`, with optional metadata.
    fn connector(&mut self) {
        self.start(CONNECTOR_STMT);
        self.token(CONNECTOR_KW, "connector".len());
        if self.ws_then(|r| scan::id_len(r) > 0) {
            self.node();
        } else {
            self.fail("expected a connector id after `connector`");
        }
        self.finish();
    }

    /// FLOWCH-11.
    fn direction_stmt(&mut self) {
        self.start(DIRECTION_STMT);
        self.token(DIRECTION_KW, "direction".len());
        if self.ws_then(|r| scan::dir_len(r) > 0) {
            self.token(DIR, 2);
        } else {
            self.fail("expected a direction: TB, TD, BT, RL, or LR");
        }
        self.finish();
    }

    /// Comma-separated ids (or numbers when `numbers` is set) as an `ID_LIST` node.
    fn id_list(&mut self, numbers: bool) {
        let (kind, len): (SyntaxKind, fn(&str) -> usize) = if numbers {
            (NUMBER, scan::number_len)
        } else {
            (IDENT, scan::id_len)
        };
        self.start(ID_LIST);
        self.token(kind, len(self.rest()));
        while self.rest().starts_with(',') && len(&self.rest()[1..]) > 0 {
            self.token(COMMA, 1);
            self.token(kind, len(self.rest()));
        }
        self.finish();
    }

    /// Raw style declarations to the end of the statement (FLOWCH-12).
    fn style_text(&mut self) {
        let r = self.rest();
        self.token(
            STYLE_TEXT,
            crate::lines::trim_end_len(r, crate::lines::stmt_len(r)),
        );
    }

    /// FLOWCH-12: `classDef <names> <styles>`.
    fn class_def_stmt(&mut self) {
        self.start(CLASSDEF_STMT);
        self.token(CLASSDEF_KW, "classDef".len());
        if !self.ws_then(|r| scan::id_len(r) > 0) {
            self.fail("expected a class name");
        } else {
            self.id_list(false);
            if self.ws_then(|r| !crate::lines::is_stmt_end(r)) {
                self.style_text();
            } else {
                self.fail("expected style declarations");
            }
        }
        self.finish();
    }

    /// FLOWCH-12: `class <ids> <className>`.
    fn class_stmt(&mut self) {
        self.start(CLASS_STMT);
        self.token(CLASS_KW, "class".len());
        if !self.ws_then(|r| scan::id_len(r) > 0) {
            self.fail("expected a node id");
        } else {
            self.id_list(false);
            if self.ws_then(|r| scan::id_len(r) > 0) {
                self.token(IDENT, scan::id_len(self.rest()));
            } else {
                self.fail("expected a class name");
            }
        }
        self.finish();
    }

    /// FLOWCH-12: `style <id> <styles>`.
    fn style_stmt(&mut self) {
        self.start(STYLE_STMT);
        self.token(STYLE_KW, "style".len());
        if !self.ws_then(|r| scan::id_len(r) > 0) {
            self.fail("expected a node id");
        } else {
            self.token(IDENT, scan::id_len(self.rest()));
            if self.ws_then(|r| !crate::lines::is_stmt_end(r)) {
                self.style_text();
            } else {
                self.fail("expected style declarations");
            }
        }
        self.finish();
    }

    /// FLOWCH-12: `linkStyle <default | n,m,...> [interpolate <curve>] [<styles>]`.
    fn link_style_stmt(&mut self) {
        self.start(LINKSTYLE_STMT);
        self.token(LINKSTYLE_KW, "linkStyle".len());
        if self.ws_then(|r| scan::keyword(r, "default")) {
            self.token(DEFAULT_KW, "default".len());
        } else if self.ws_then(|r| scan::number_len(r) > 0) {
            self.id_list(true);
        } else {
            self.fail("expected `default` or link indexes");
            self.finish();
            return;
        }
        if self.ws_then(|r| scan::keyword(r, "interpolate")) {
            self.token(INTERPOLATE_KW, "interpolate".len());
            if self.ws_then(|r| scan::id_len(r) > 0) {
                self.token(IDENT, scan::id_len(self.rest()));
            } else {
                self.fail("expected a curve name");
                self.finish();
                return;
            }
        }
        if self.ws_then(|r| !crate::lines::is_stmt_end(r)) {
            self.style_text();
        }
        self.finish();
    }

    /// FLOWCH-13.
    fn click_stmt(&mut self) {
        self.start(CLICK_STMT);
        self.token(CLICK_KW, "click".len());
        if !self.ws_then(|r| scan::id_len(r) > 0) {
            self.fail("expected a node id");
            self.finish();
            return;
        }
        self.token(IDENT, scan::id_len(self.rest()));
        if !self.ws_then(|r| !crate::lines::is_stmt_end(r)) {
            self.fail("expected a callback, `call`, `href`, or a URL string");
            self.finish();
            return;
        }
        let r = self.rest();
        if scan::keyword(r, "href") {
            self.token(HREF_KW, "href".len());
            if self.ws_then(|r| r.starts_with('"')) {
                self.string();
                self.click_tail(true);
            } else {
                self.fail("expected a URL string");
            }
        } else if scan::keyword(r, "call") {
            self.token(CALL_KW, "call".len());
            if self.ws_then(|r| scan::id_len(r) > 0) {
                self.token(IDENT, scan::id_len(self.rest()));
                if self.rest().starts_with('(') {
                    self.callback_args();
                }
                self.click_tail(false);
            } else {
                self.fail("expected a callback name");
            }
        } else if r.starts_with('"') {
            self.string();
            self.click_tail(true);
        } else if scan::id_len(r) > 0 {
            self.token(IDENT, scan::id_len(r));
            self.click_tail(false);
        } else {
            self.error_rest("expected a callback, `call`, `href`, or a URL string");
        }
        self.finish();
    }

    fn callback_args(&mut self) {
        let open = self.pos;
        self.token(L_PAREN, 1);
        let r = self.rest();
        match r.find([')', '\n']) {
            Some(n) if r.as_bytes()[n] == b')' => {
                if n > 0 {
                    self.token(CALLBACK_ARGS, n);
                }
                self.token(R_PAREN, 1);
            }
            _ => {
                let line = crate::lines::line_len(r);
                if line > 0 {
                    self.token(CALLBACK_ARGS, line);
                }
                self.error(open, open + 1, "unclosed `(`: expected `)`");
            }
        }
    }

    /// Optional tooltip string and, for links, an optional target.
    fn click_tail(&mut self, link: bool) {
        if self.ws_then(|r| r.starts_with('"')) {
            self.string();
        }
        if link && self.ws_then(|r| scan::link_target_len(r) > 0) {
            self.token(LINK_TARGET, scan::link_target_len(self.rest()));
        }
    }

    /// FLOWCH-14.
    fn acc_stmt(&mut self, node: SyntaxKind, kw: SyntaxKind) {
        self.start(node);
        self.token(kw, "accTitle".len());
        self.ws();
        if self.rest().starts_with(':') {
            self.token(COLON, 1);
            self.ws();
            let r = self.rest();
            let n = crate::lines::trim_end_len(r, crate::lines::line_len(r));
            if n > 0 {
                self.token(ACC_TEXT, n);
            }
        } else {
            let open = self.pos;
            self.token(L_BRACE, 1);
            let r = self.rest();
            let from = self.pos;
            match self
                .closers
                .brace
                .find(self.src, from, "}")
                .map(|at| at - from)
            {
                Some(n) => {
                    if n > 0 {
                        self.token(ACC_TEXT, n);
                    }
                    self.token(R_BRACE, 1);
                }
                None => {
                    let n = crate::lines::line_len(r);
                    if n > 0 {
                        self.token(ACC_TEXT, n);
                    }
                    self.error(open, open + 1, "unclosed `{`: expected `}`");
                }
            }
        }
        self.finish();
    }
}
