//! PlantUML activity diagrams (PACT-*), in the newer syntax, lowered to the graph model: each
//! statement adds a node joined to the open ends of the flow before it.

use std::collections::{HashMap, HashSet};

use rowan::TextRange;

use super::inline;
use super::lines::{self, Common, Cursor, Line, NoteBody, keyword, parens};
use super::link::{self, split_url};
use crate::diagnostic::Diagnostic;
use crate::flowchart::{
    Edge, Flowchart, Label, Node, Note, NoteSide, Shape, Stroke, Style, Subgraph,
};
use crate::lines::MAX_DEPTH;
use crate::syntax::SyntaxNode;

pub(crate) const STATEMENT: &str = "expected an activity statement such as `:action;`, `start`, \
                                    `if (...) then`, or `while (...)`";

/// The most edges an activity diagram draws; past it the rest are dropped with one error.
const MAX_EDGES: usize = 100_000;

/// The most bytes of arrows' text gathered on one edge. Past it the last arrow's text replaces the
/// rest, so arrows with no activity between them are read in linear time.
const MAX_LABEL: usize = 4096;

/// An open end of the flow: the next node is joined to it, with the label of the branch and
/// the arrow statement that ended its branch.
#[derive(Debug, Clone)]
struct Tail {
    node: String,
    label: Option<String>,
    arrow: Option<Arrow>,
    /// Whether this is where a branch of an `if` or a `switch` starts: the text of an arrow
    /// there replaces the branch's label, as in PlantUML.
    starts: bool,
}

impl Tail {
    fn plain(node: &str) -> Self {
        Self::labeled(node, None)
    }

    fn labeled(node: &str, label: Option<String>) -> Self {
        Self {
            node: node.to_owned(),
            label,
            arrow: None,
            starts: false,
        }
    }

    /// The start of a branch of an `if` or a `switch`.
    fn branch(node: &str, label: Option<String>) -> Self {
        Self {
            starts: true,
            ..Self::labeled(node, label)
        }
    }
}

/// Drops repeated tails (same node and label), keeping the first.
fn dedupe(tails: &mut Vec<Tail>) {
    let mut seen = std::collections::HashSet::new();
    tails.retain(|t| seen.insert((t.node.clone(), t.label.clone())));
}

/// A statement that is open until its closer.
enum Open {
    If {
        decision: String,
        ends: Vec<Tail>,
        otherwise: bool,
        range: TextRange,
    },
    Switch {
        decision: String,
        ends: Vec<Tail>,
        cases: usize,
        range: TextRange,
    },
    While {
        decision: String,
        backward: Option<Backward>,
        breaks: Vec<Tail>,
        range: TextRange,
    },
    Repeat {
        start: String,
        backward: Option<Backward>,
        breaks: Vec<Tail>,
        range: TextRange,
    },
    /// `fork` (with its bar) or `split` (without one), and the ends of its finished branches.
    Fork {
        bar: Option<String>,
        from: Vec<Tail>,
        ends: Vec<Tail>,
        range: TextRange,
    },
    /// A `partition` or other grouping, closed by `}` or `end group`.
    Group {
        subgraph: usize,
        brace: bool,
        range: TextRange,
    },
}

impl Open {
    fn range(&self) -> TextRange {
        match self {
            Open::If { range, .. }
            | Open::Switch { range, .. }
            | Open::While { range, .. }
            | Open::Repeat { range, .. }
            | Open::Fork { range, .. }
            | Open::Group { range, .. } => *range,
        }
    }

    /// The keyword and closer, for messages.
    fn names(&self) -> (&'static str, &'static str) {
        match self {
            Open::If { .. } => ("if", "endif"),
            Open::Switch { .. } => ("switch", "endswitch"),
            Open::While { .. } => ("while", "endwhile"),
            Open::Repeat { .. } => ("repeat", "repeat while"),
            Open::Fork { bar: Some(_), .. } => ("fork", "end fork"),
            Open::Fork { bar: None, .. } => ("split", "end split"),
            Open::Group { brace: true, .. } => ("partition", "}"),
            Open::Group { brace: false, .. } => ("group", "end group"),
        }
    }
}

/// A statement of fixed words, or one that starts with a pair of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fixed {
    Start,
    Stop,
    End,
    Kill,
    Break,
    Fork,
    Split,
    /// `fork again` or `split again`.
    Again,
    EndIf,
    EndSwitch,
    EndGroup,
    EndFork,
    EndMerge,
    EndSplit,
    EndWhile,
    RepeatWhile,
}

impl Fixed {
    /// The statement at the start of `t`, and the text after it, which only a pair may have. A
    /// pair may be written as one word (`endfork`).
    fn read(t: &str) -> Option<(Self, &str)> {
        const WORDS: &[(&str, Fixed)] = &[
            ("start", Fixed::Start),
            ("stop", Fixed::Stop),
            ("end", Fixed::End),
            ("kill", Fixed::Kill),
            ("detach", Fixed::Kill),
            ("break", Fixed::Break),
            ("fork", Fixed::Fork),
            ("split", Fixed::Split),
        ];
        const PAIRS: &[(&str, &str, Fixed)] = &[
            ("fork", "again", Fixed::Again),
            ("split", "again", Fixed::Again),
            ("end", "if", Fixed::EndIf),
            ("end", "switch", Fixed::EndSwitch),
            ("end", "group", Fixed::EndGroup),
            ("group", "end", Fixed::EndGroup),
            ("end", "fork", Fixed::EndFork),
            ("fork", "end", Fixed::EndFork),
            ("end", "merge", Fixed::EndMerge),
            ("end", "split", Fixed::EndSplit),
            ("split", "end", Fixed::EndSplit),
            ("end", "while", Fixed::EndWhile),
            ("while", "end", Fixed::EndWhile),
            ("repeat", "while", Fixed::RepeatWhile),
        ];
        let w = lines::word(t);
        let rest = t[w.len()..].trim_start();
        let pair = PAIRS.iter().find_map(|&(a, b, statement)| {
            if w.eq_ignore_ascii_case(a) {
                return keyword(rest, b).map(|rest| (statement, rest));
            }
            let (x, y) = w.split_at_checked(a.len())?;
            (x.eq_ignore_ascii_case(a) && y.eq_ignore_ascii_case(b)).then_some((statement, rest))
        });
        pair.or_else(|| {
            let word = WORDS.iter().find(|(s, _)| w.eq_ignore_ascii_case(s));
            word.filter(|_| rest.is_empty())
                .map(|&(_, statement)| (statement, rest))
        })
    }

    /// Whether it opens (`Some(true)`) or closes (`Some(false)`) a block.
    fn nesting(self) -> Option<bool> {
        match self {
            Fixed::Fork | Fixed::Split => Some(true),
            Fixed::EndIf
            | Fixed::EndSwitch
            | Fixed::EndGroup
            | Fixed::EndFork
            | Fixed::EndMerge
            | Fixed::EndSplit
            | Fixed::EndWhile
            | Fixed::RepeatWhile => Some(false),
            Fixed::Start | Fixed::Stop | Fixed::End | Fixed::Kill | Fixed::Break | Fixed::Again => {
                None
            }
        }
    }
}

/// Whether `line` is a statement and not more of the text before it, which may start with a word
/// such as `if` or `end` too.
fn starts_statement(line: &Line) -> bool {
    if (line.text).starts_with([':', '#', '|', '(', '-', '{', '}', '@', '!'])
        || Fixed::read(&line.text).is_some()
    {
        return true;
    }
    let rest = line.after_word();
    match line.word().as_str() {
        "partition" | "group" | "package" | "rectangle" | "card" | "folder" | "frame" => {
            !line.text.ends_with(';')
        }
        "if" | "else" | "elseif" | "endif" | "while" | "endwhile" | "repeat" | "backward"
        | "fork" | "split" | "end" | "start" | "stop" | "kill" | "detach" | "break" | "switch"
        | "case" | "endswitch" | "note" | "floating" => {
            let next = lines::word(rest).to_ascii_lowercase();
            rest.is_empty()
                || rest.starts_with(['(', ':', '"'])
                || [
                    "again", "while", "if", "fork", "split", "merge", "switch", "group", "note",
                    "left", "right",
                ]
                .contains(&next.as_str())
        }
        _ => false,
    }
}

/// The style of the next edges, from an arrow statement (`-> text;`, `-[#red,dashed]->`).
#[derive(Debug, Clone, Default)]
struct Arrow {
    label: Option<String>,
    stroke: Option<Stroke>,
    styles: Vec<Style>,
}

impl Arrow {
    fn is_empty(&self) -> bool {
        self.label.is_none() && self.stroke.is_none() && self.styles.is_empty()
    }

    /// This arrow and `next`, which goes on from it, as one: both labels, and the style of `next`,
    /// or this one's where it has none.
    fn then(self, next: Arrow) -> Arrow {
        let short = |l: &String| next.label.is_none() || l.len() <= MAX_LABEL;
        let label = self.label.filter(short);
        Arrow {
            label: stacked([label, next.label]),
            stroke: next.stroke.or(self.stroke),
            styles: match next.styles.is_empty() {
                true => self.styles,
                false => next.styles,
            },
        }
    }
}

/// The labels of one edge, from its start to its end, one above the other.
fn stacked<const N: usize>(labels: [Option<String>; N]) -> Option<String> {
    let labels = labels.into_iter().flatten().filter(|l| !l.is_empty());
    let label = labels.collect::<Vec<_>>().join("\n");
    (!label.is_empty()).then_some(label)
}

/// A `backward` action, on the way back to its loop's start, and the arrows to and from it.
struct Backward {
    node: String,
    before: Arrow,
    after: Arrow,
}

/// The parts of `(label) backward :text; (label)`: the text of the arrow to the action, the
/// action, and the text of the arrow from it. A label left out is empty.
fn backward_parts(t: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = parens(t).unwrap_or(("", t));
    let action = keyword(rest, "backward")?;
    let labeled = action.strip_suffix(')').and_then(|body| {
        let mut depth = 1;
        let open = body.rfind(|c| {
            match c {
                ')' => depth += 1,
                '(' => depth -= 1,
                _ => {}
            }
            depth == 0
        })?;
        let action = body[..open].trim_end();
        // The `;` of the action, or the stereotypes after it.
        action
            .ends_with([';', '>'])
            .then_some((action, &body[open + 1..]))
    });
    let (action, after) = labeled.unwrap_or((action, ""));
    Some((before, action, after))
}

struct Lower {
    chart: Flowchart,
    d: Vec<Diagnostic>,
    tails: Vec<Tail>,
    arrow: Arrow,
    stack: Vec<Open>,
    count: usize,
    /// The current swimlane's subgraph.
    lane: Option<usize>,
    lanes: HashMap<String, usize>,
    /// The last node added, which notes attach to.
    last: Option<String>,
    /// Whether the `MAX_EDGES` error was reported.
    capped: bool,
    /// How many blocks deep the skipped text of a block past `MAX_DEPTH` is; 0 outside one.
    skip: usize,
    /// Whether the `MAX_DEPTH` error was reported.
    deep: bool,
}

/// Whether a line opens (`Some(true)`) or closes (`Some(false)`) a block, as `statement`
/// reads it.
fn nesting(line: &Line) -> Option<bool> {
    if line.text == "}" {
        return Some(false);
    }
    if let Some((statement, _)) = Fixed::read(&line.text) {
        return statement.nesting();
    }
    match line.word().as_str() {
        "if" | "switch" | "while" => parens(line.after_word()).map(|_| true),
        "repeat" | "partition" | "group" | "package" | "rectangle" | "card" | "folder"
        | "frame" => Some(true),
        _ => None,
    }
}

/// Reads past the rest of a skipped statement that runs over several lines: an action to its
/// closing `;` (or other end), or a note block to `end note`.
fn skip_rest(line: &Line, cursor: &mut Cursor) {
    let t = line.text.as_str();
    let w = line.word();
    let body = match (w.as_str(), backward_parts(t)) {
        (_, Some((_, action, _))) => action,
        ("repeat", _) => line.after_word(),
        _ => t,
    };
    let action = body.starts_with(':') || (body.starts_with('#') && body.contains(':'));
    if action {
        let Some(colon) = body.find(':') else {
            return;
        };
        if action_end(&body[colon + 1..]).is_some() {
            return;
        }
        while let Some(next) = cursor.next() {
            if action_end(&next.text).is_some() {
                return;
            }
        }
    } else if let Some(note) = keyword(keyword(t, "floating").unwrap_or(t), "note") {
        NoteBody::of(note).skip(cursor);
    }
}

/// A test or loop without the `#color:` before it, and that color. `#color:text;` is an action,
/// not one of these.
fn uncolored(line: Line) -> (Line, Option<(String, TextRange)>) {
    let t = line.text.as_str();
    let Some((color, rest)) = t.split_once(':').filter(|_| t.starts_with('#')) else {
        return (line, None);
    };
    let rest = rest.trim_start();
    let after = rest[lines::word(rest).len()..].trim_start();
    let test = |s: &str| parens(s).is_some() && action_end(rest).is_none();
    let statement = match lines::word(rest).to_ascii_lowercase().as_str() {
        "if" | "elseif" | "switch" | "while" => test(after),
        "repeat" => {
            after.is_empty()
                || after.starts_with([':', '#'])
                || keyword(after, "while").is_some_and(test)
        }
        _ => false,
    };
    if !statement {
        return (line, None);
    }
    let color = (color.to_owned(), line.range_of(color));
    let rest = Line {
        text: rest.to_owned(),
        range: line.range_of(rest),
    };
    (rest, Some(color))
}

/// A `<<stereotype>>` and where it is.
type Stereotype = (String, TextRange);

/// `s` without the `<<stereotypes>>` at its end, and what is in each.
fn stereotypes(s: &str) -> (&str, Vec<&str>) {
    let mut rest = s.trim_end();
    let mut names = Vec::new();
    while let Some(body) = rest.strip_suffix(">>")
        && let Some(at) = body.rfind("<<")
        && let name = body[at + 2..].trim()
        && !name.is_empty()
        && !name.contains(['<', '>'])
    {
        names.push(name);
        rest = rest[..at].trim_end();
    }
    names.reverse();
    (rest, names)
}

/// The end of an action's line, split after its `;`: what may follow are stereotypes and a
/// `[[url]]`.
fn after_action(line: &str) -> (&str, Vec<&str>, &str) {
    let (rest, url) = split_url(line);
    match stereotypes(rest) {
        (before, names) if before.ends_with(';') => (before, names, url),
        _ => (line.trim_end(), Vec::new(), ""),
    }
}

/// The names in `names`, which are part of `line`, each with its range.
fn placed(line: &Line, names: &[&str]) -> Vec<Stereotype> {
    (names.iter())
        .map(|&n| (n.to_owned(), line.range_of(n)))
        .collect()
}

/// How many more `(` than `)` are in `s`, or `None` at a `)` that closes none, when `depth` are
/// open before it.
fn open_parens(s: &str, mut depth: usize) -> Option<usize> {
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    Some(depth)
}

/// `line` with the lines after it, up to the one that closes the text in parentheses it leaves
/// open: a test and the label of a branch may run over lines. The line alone when a statement or
/// too many lines come before that.
fn joined(line: Line, cursor: &mut Cursor) -> Line {
    /// The most lines a text runs over, so texts that are never closed are read in linear time.
    const MAX_LINES: usize = 50;
    let t = line.text.as_str();
    // `#color:if (...)`.
    let t = match t.split_once(':') {
        Some((_, rest)) if t.starts_with('#') => rest.trim_start(),
        _ => t,
    };
    let test = match lines::word(t).to_ascii_lowercase().as_str() {
        "if" | "else" | "elseif" | "switch" | "case" | "while" | "repeat" | "end" | "endwhile"
        | "whileend" | "repeatwhile" => {
            let after = t[lines::word(t).len()..].trim_start();
            !after.starts_with([':', '#'])
        }
        word => word.is_empty() && t.starts_with('('),
    };
    let Some(mut open) = open_parens(t, 0).filter(|&open| test && open > 0) else {
        return line;
    };
    if backward_parts(t).is_some() {
        return line;
    }
    let mut n = 0;
    while let Some(next) = cursor.peek(n).filter(|_| n < MAX_LINES) {
        // More of the text may start with a parenthesis, a dash, or a color.
        if starts_statement(next) && !next.text.starts_with(['(', '-', '#']) {
            break;
        }
        n += 1;
        let Some(depth) = open_parens(&next.text, open) else {
            break;
        };
        open = depth;
        if open == 0 {
            let mut whole = line;
            for next in (0..n).filter_map(|_| cursor.next()) {
                whole.text.push('\n');
                whole.text.push_str(&next.text);
                whole.range = whole.range.cover(next.range);
            }
            return whole;
        }
    }
    line
}

/// `line` without the `;` PlantUML takes after most statements, nor the stereotypes before it when
/// it is a statement they color: a test, a loop, a bar, or a terminal. Those of an action are read
/// with its text.
fn plain(line: Line) -> (Line, Vec<Stereotype>) {
    const STYLED: &[&str] = &[
        "start",
        "stop",
        "end",
        "if",
        "elseif",
        "else",
        "endif",
        "switch",
        "endswitch",
        "while",
        "endwhile",
        "repeat",
        "fork",
        "split",
    ];
    let t = line.text.as_str();
    let bare = t.strip_suffix(';').unwrap_or(t).trim_end();
    let word = line.word();
    let styled = t.starts_with('(') || STYLED.contains(&word.as_str());
    let statement = styled || word == "case" || Fixed::read(bare).is_some();
    // The `;` of an action is its end.
    let action = line.after_word().starts_with([':', '#']) || backward_parts(t).is_some();
    if action || !statement {
        return (line, Vec::new());
    }
    let (rest, names) = match styled {
        true => stereotypes(bare),
        false => (bare, Vec::new()),
    };
    let names = placed(&line, &names);
    let bare = Line {
        text: rest.to_owned(),
        range: line.range_of(rest),
    };
    (bare, names)
}

/// The shape a stereotype gives an action (PACT-2), read as PlantUML does: in any case, and with
/// any `-` left out.
fn stereotype_shape(name: &str) -> Option<Shape> {
    Some(match name.replace('-', "").to_ascii_lowercase().as_str() {
        "procedure" => Shape::FramedRect,
        "input" | "trigger" | "load" => Shape::LeanLeft,
        "output" | "sendsignal" | "save" => Shape::LeanRight,
        "acceptevent" | "objectsignal" => Shape::Odd,
        "task" | "object" | "continuous" => Shape::Rect,
        _ => return None,
    })
}

pub(crate) fn lower(root: &SyntaxNode) -> (Flowchart, Vec<Diagnostic>) {
    let mut l = Lower::new();
    let mut cursor = Cursor::new(lines::read(root));
    while let Some(line) = cursor.next() {
        let (line, color) = uncolored(joined(line, &mut cursor));
        let (line, names) = plain(line);
        // A block past `MAX_DEPTH` is not read, through its matching closer.
        if l.skip > 0 {
            match nesting(&line) {
                Some(true) => l.skip += 1,
                Some(false) => l.skip -= 1,
                None => {}
            }
            skip_rest(&line, &mut cursor);
            continue;
        }
        if l.stack.len() >= MAX_DEPTH && nesting(&line) == Some(true) {
            l.too_deep(line.range);
            l.skip = 1;
            skip_rest(&line, &mut cursor);
            continue;
        }
        let made = l.chart.nodes.len();
        l.statement(&line, &mut cursor);
        if let Some((color, at)) = color {
            l.fill(made, &color, at);
        }
        l.style(made, &names);
        // The rest of an older-syntax diagram would only add errors after the first one.
        if line.text.starts_with("(*)") {
            break;
        }
    }
    for open in std::mem::take(&mut l.stack) {
        l.d.push(unclosed(&open));
    }
    (l.chart, l.d)
}

fn unclosed(open: &Open) -> Diagnostic {
    let (kw, closer) = open.names();
    Diagnostic::new(
        open.range(),
        format!("unclosed `{kw}`: expected `{closer}`"),
    )
}

/// Whether `body` (an action's last line) ends in `>` as part of a tag such as `</b>` or
/// `<i>`, which does not close the action.
fn ends_in_tag(body: &str) -> bool {
    let Some(b) = body.strip_suffix('>') else {
        return false;
    };
    let name = b.len()
        - b.chars()
            .rev()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .map(char::len_utf8)
            .sum::<usize>();
    let n = b[name..].chars().count();
    if !(1..=5).contains(&n) {
        return false;
    }
    let b = &b[..name];
    let b = b.strip_suffix('/').unwrap_or(b);
    b.ends_with('<')
}

/// Where `line` closes an action: the byte offset of its closing character and the character.
fn action_end(line: &str) -> Option<(usize, char)> {
    let (b, ..) = after_action(line);
    if ends_in_tag(b) {
        return None;
    }
    b.chars()
        .last()
        .filter(|c| ACTION_ENDS.contains(c))
        .map(|c| (b.len() - c.len_utf8(), c))
}

/// The shape an action's closing character gives it (PACT-2).
fn action_shape(end: char) -> Shape {
    match end {
        '|' => Shape::FramedRect,
        '<' => Shape::LeanLeft,
        '>' | '/' => Shape::LeanRight,
        ']' | '}' => Shape::Rect,
        _ => Shape::Rounded,
    }
}

const ACTION_ENDS: &[char] = &[';', '|', '<', '>', '/', ']', '}'];

/// A `(label)` after a keyword such as `then`, `is`, `else`, or `endwhile`.
fn label_after<'a>(s: &'a str, kw: &str) -> (Option<String>, &'a str) {
    match keyword(s, kw) {
        Some(rest) => match parens(rest) {
            Some((label, rest)) => (Some(lines::text(label.trim())), rest),
            None => (None, rest),
        },
        None => (None, s),
    }
}

/// The `(label)` of the yes branch after `is` or, as in PlantUML, `equals` or `equal`.
fn is_label(s: &str) -> (Option<String>, &str) {
    let mut words = ["is", "equals", "equal"].into_iter();
    let word = words.find(|w| keyword(s, w).is_some());
    word.map_or((None, s), |w| label_after(s, w))
}

/// A bare `(label)`, if there is one, and the text after it.
fn label(s: &str) -> (Option<String>, &str) {
    match parens(s) {
        Some((label, rest)) => (Some(lines::text(label.trim())), rest),
        None => (None, s),
    }
}

impl Lower {
    fn new() -> Self {
        Self {
            chart: Flowchart::default(),
            d: Vec::new(),
            tails: Vec::new(),
            arrow: Arrow::default(),
            stack: Vec::new(),
            count: 0,
            lane: None,
            lanes: HashMap::new(),
            last: None,
            capped: false,
            skip: 0,
            deep: false,
        }
    }

    /// Reports the `MAX_DEPTH` error, once per diagram.
    fn too_deep(&mut self, range: TextRange) {
        if !std::mem::replace(&mut self.deep, true) {
            self.error(range, crate::lines::too_deep("blocks", MAX_DEPTH));
        }
    }

    fn error(&mut self, range: TextRange, message: impl Into<String>) {
        self.d.push(Diagnostic::new(range, message));
    }

    fn warn(&mut self, range: TextRange, message: impl Into<String>) {
        self.d.push(Diagnostic::warning(range, message));
    }

    /// Adds `id` to the innermost group, else the current lane.
    fn place(&mut self, id: &str) {
        let group = self.stack.iter().rev().find_map(|o| match o {
            Open::Group { subgraph, .. } => Some(*subgraph),
            _ => None,
        });
        if let Some(i) = group.or(self.lane) {
            self.chart.subgraphs[i].members.push(id.to_owned());
        }
    }

    /// A new node, not yet joined to the flow.
    fn node(&mut self, shape: Shape, text: &str, range: TextRange) -> String {
        self.count += 1;
        let id = format!("a{}", self.count);
        let mut node = Node::new(id.clone(), Label::plain(text), shape);
        node.mentions.push(range);
        self.chart.nodes.push(node);
        self.place(&id);
        id
    }

    /// Adds `edge` unless the diagram has `MAX_EDGES` already, reporting that once.
    fn push_edge(&mut self, edge: Edge) {
        if self.chart.edges.len() < MAX_EDGES {
            self.chart.edges.push(edge);
        } else if !self.capped {
            self.capped = true;
            self.error(
                edge.range,
                format!("more than {MAX_EDGES} edges; dropping the rest"),
            );
        }
    }

    fn edge(&mut self, from: &str, to: &str, label: Option<String>, range: TextRange) {
        let mut edge = Edge::new(from, to, range);
        edge.label = label.map(Label::plain);
        self.push_edge(edge);
    }

    fn styled_edge(&mut self, from: &str, to: &str, arrow: Arrow, range: TextRange) {
        let mut edge = Edge::new(from, to, range);
        edge.label = arrow.label.map(Label::plain);
        edge.stroke = arrow.stroke.unwrap_or(edge.stroke);
        edge.styles = arrow.styles;
        self.push_edge(edge);
    }

    /// Joins every open end to `to`, with the label of its branch and the arrows after it: the one
    /// that ended the branch, and the pending one.
    fn join(&mut self, to: &str, range: TextRange) {
        let pending = std::mem::take(&mut self.arrow);
        for tail in std::mem::take(&mut self.tails) {
            let mut arrow = tail.arrow.unwrap_or_default().then(pending.clone());
            let label = tail.label.filter(|_| !tail.starts || arrow.label.is_none());
            arrow.label = stacked([label, arrow.label]);
            self.styled_edge(&tail.node, to, arrow, range);
        }
    }

    /// Ends a branch: the pending arrow statement styles only this branch's open ends.
    fn bake(&mut self) {
        let arrow = std::mem::take(&mut self.arrow);
        for tail in &mut self.tails {
            tail.starts = false;
            if !arrow.is_empty() {
                let before = tail.arrow.take().unwrap_or_default();
                tail.arrow = Some(before.then(arrow.clone()));
            }
        }
    }

    /// Pops the blocks above the innermost one `is` accepts, reporting each as unclosed and
    /// merging its open ends into the flow. `false`, with an error, when no block matches.
    fn unwind(&mut self, line: &Line, is: fn(&Open) -> bool, missing: &str) -> bool {
        if !self.stack.iter().any(is) {
            self.error(line.range, missing.to_owned());
            return false;
        }
        while let Some(open) = self.stack.pop_if(|o| !is(o)) {
            self.d.push(unclosed(&open));
            let mut ends = match open {
                Open::If { ends, .. } | Open::Switch { ends, .. } | Open::Fork { ends, .. } => ends,
                Open::While { breaks, .. } | Open::Repeat { breaks, .. } => breaks,
                Open::Group { .. } => Vec::new(),
            };
            self.bake();
            ends.append(&mut self.tails);
            dedupe(&mut ends);
            self.tails = ends;
        }
        true
    }

    /// A new node joined to the flow, which becomes its only open end.
    fn add(&mut self, shape: Shape, text: &str, range: TextRange) -> String {
        let id = self.node(shape, text, range);
        self.join(&id, range);
        self.tails = vec![Tail::plain(&id)];
        self.last = Some(id.clone());
        id
    }

    fn push(&mut self, open: Open, range: TextRange) -> bool {
        // `lower` skips deeper blocks before they get here; this is a backstop.
        if self.stack.len() >= MAX_DEPTH {
            self.too_deep(range);
            return false;
        }
        self.stack.push(open);
        true
    }

    fn statement(&mut self, line: &Line, cursor: &mut Cursor) {
        let t = line.text.as_str();
        let w = line.word();
        if t.starts_with(':') || (t.starts_with('#') && t.contains(':') && !t.starts_with("#:")) {
            self.action(line, cursor, false);
            return;
        }
        if t.starts_with("(*)") {
            return self.error(
                line.range,
                "the older activity syntax (`(*) --> \"x\"`) is not supported; use `start` and `:action;`",
            );
        }
        if t.starts_with('|') {
            return self.lane(line);
        }
        if t.starts_with("- ") || t.starts_with("* ") {
            return self.item(line);
        }
        if t.starts_with('-') && t.contains('>') {
            return self.arrow(line, cursor);
        }
        if t == "}" {
            return self.close_group(line, true);
        }
        if t == "{" && matches!(self.stack.last(), Some(Open::Group { .. })) {
            return;
        }
        if let Some((before, action, after)) = backward_parts(t) {
            return self.backward(line, before, action, after, cursor);
        }
        if let Some((name, rest)) = parens(t) {
            if rest.is_empty() {
                // A connector.
                self.add(Shape::Circle, &lines::text(name.trim()), line.range);
                return;
            }
            // `(no) elseif (cond) then (yes)`: the label is on the edge to the new test, which
            // may have a color: `(no) #pink:elseif`.
            let (color, rest) = match rest.split_once(':') {
                Some((c, rest)) if c.starts_with('#') => (Some(c), rest.trim_start()),
                _ => (None, rest),
            };
            let after = keyword(rest, "elseif")
                .or_else(|| keyword(rest, "else").and_then(|r| keyword(r, "if")));
            if let Some(after) = after {
                let made = self.chart.nodes.len();
                self.else_if(line, after, Some(name));
                if let Some(c) = color {
                    self.fill(made, c, line.range_of(c));
                }
                return;
            }
        }
        if let Some((statement, rest)) = Fixed::read(t) {
            return self.fixed(statement, line, rest);
        }
        if let Some(rest) = keyword(t, "else").and_then(|r| keyword(r, "if")) {
            return self.else_if(line, rest, None);
        }
        match w.as_str() {
            "if" => return self.if_(line),
            "elseif" => return self.else_if(line, line.after_word(), None),
            "else" => return self.else_(line),
            "switch" => return self.switch(line),
            "case" => return self.case(line),
            "while" => return self.while_(line),
            "repeat" => return self.repeat(line, cursor),
            "partition" | "group" | "package" | "rectangle" | "card" | "folder" | "frame" => {
                return self.group(line);
            }
            "note" | "floating" => return self.note(line, cursor),
            _ => {}
        }
        match lines::common(line, cursor, &mut self.d) {
            Common::No => self.error(line.range, STATEMENT),
            Common::Done => {}
            Common::Title(title) => self.chart.title = Some(title),
            Common::Direction(d) => self.chart.direction = d,
        }
    }

    /// A statement of fixed words, with the text after it.
    fn fixed(&mut self, statement: Fixed, line: &Line, rest: &str) {
        match statement {
            Fixed::Start => {
                self.add(Shape::SmallCircle, "", line.range);
            }
            Fixed::Stop => {
                self.add(Shape::FramedCircle, "", line.range);
                self.tails.clear();
            }
            Fixed::End => {
                self.add(Shape::CrossedCircle, "", line.range);
                self.tails.clear();
            }
            Fixed::Kill => self.tails.clear(),
            Fixed::Break => self.brk(line),
            Fixed::Fork => self.fork(line, true),
            Fixed::Split => self.fork(line, false),
            Fixed::Again => self.fork_again(line),
            Fixed::EndIf => self.end_if(line),
            Fixed::EndSwitch => self.end_switch(line),
            Fixed::EndGroup => self.close_group(line, false),
            Fixed::EndFork | Fixed::EndMerge => return self.end_fork(statement, line, rest),
            Fixed::EndSplit => self.end_split(line),
            Fixed::EndWhile => return self.end_while(line, rest),
            Fixed::RepeatWhile => return self.repeat_while(line, rest),
        }
        self.leftover(line, rest);
    }

    /// An error for the text of `line` after a statement, `rest`, if there is any.
    fn leftover(&mut self, line: &Line, rest: &str) {
        lines::leftover(line, rest, &mut self.d);
    }

    /// `:text;`, over one or more lines, with an optional `#color` before it. A `backward`
    /// action is returned without joining it to the flow.
    fn action(&mut self, line: &Line, cursor: &mut Cursor, detached: bool) -> Option<String> {
        let t = line.text.as_str();
        let colon = t.find(':')?;
        let color = &t[..colon];
        let mut body = t[colon + 1..].to_owned();
        let mut range = line.range;
        let mut names = placed(line, &after_action(t).1);
        // Only the newest line can close the action.
        let mut end = action_end(&body);
        let mut last = None;
        while end.is_none() {
            let Some(next) = cursor.next() else {
                break;
            };
            range = range.cover(next.range);
            body.push('\n');
            let at = body.len();
            body.push_str(&next.text);
            end = action_end(&next.text).map(|(i, c)| (at + i, c));
            names = placed(&next, &after_action(&next.text).1);
            last = Some(next);
        }
        let last = last.as_ref().unwrap_or(line);
        let (.., url) = after_action(&last.text);
        let (click, tooltip) = link::click(url, last.range_of(url), &mut self.d);
        let Some((at, end)) = end else {
            self.error(line.range, "unclosed action: expected `;` at its end");
            return None;
        };
        let text: Vec<&str> = body[..at].lines().map(str::trim).collect();
        let text = lines::text(&text.join("\n"));
        let shape = (names.iter())
            .find_map(|(n, _)| stereotype_shape(n))
            .unwrap_or_else(|| action_shape(end));
        let made = self.chart.nodes.len();
        let id = if detached {
            self.node(shape, &text, range)
        } else {
            self.add(shape, &text, range)
        };
        if !color.is_empty() {
            self.fill(made, color, line.range_of(color));
        }
        self.style(made, &names);
        if let Some(node) = self.chart.nodes.get_mut(made) {
            (node.click, node.tooltip) = (click, tooltip);
        }
        Some(id)
    }

    /// `- text` or `* text`, an item of a list of actions.
    fn item(&mut self, line: &Line) {
        let (rest, names) = stereotypes(&line.text);
        let names = placed(line, &names);
        let shape = (names.iter())
            .find_map(|(n, _)| stereotype_shape(n))
            .unwrap_or(Shape::Rounded);
        let made = self.chart.nodes.len();
        self.add(shape, &lines::text(rest[1..].trim()), line.range);
        self.style(made, &names);
    }

    /// Styles the node made `i`th, if it was made, as the stereotypes `names` say.
    fn style(&mut self, i: usize, names: &[Stereotype]) {
        let Some(node) = self.chart.nodes.get_mut(i) else {
            return;
        };
        for (name, at) in names {
            if let Some(spec) = inline::stereotype(name) {
                node.styles.extend(inline::element(&spec, *at, &mut self.d));
            } else {
                super::skin::stereotype(name, &node.id, false);
            }
        }
    }

    /// Fills the node made `i`th, if it was made, with `color`, written at `at`.
    fn fill(&mut self, i: usize, color: &str, at: TextRange) {
        if let Some(node) = self.chart.nodes.get_mut(i) {
            node.styles.extend(lines::fill(color, at, &mut self.d));
        }
    }

    /// The lines after an arrow's text with no `;` that go on with it, up to the one with the `;`.
    /// None when a statement comes first: a text of one line may leave its `;` out.
    fn arrow_lines(cursor: &mut Cursor) -> Vec<String> {
        /// The most lines looked at, so arrows with no `;` are read in linear time.
        const MAX_LINES: usize = 100;
        let mut out = Vec::new();
        while let Some(next) = cursor.peek(out.len()).filter(|_| out.len() < MAX_LINES) {
            if starts_statement(next) {
                break;
            }
            out.push(next.text.clone());
            if next.text.ends_with(';') {
                for _ in &out {
                    cursor.next();
                }
                return out;
            }
        }
        Vec::new()
    }

    /// `-> text;` or `-[#color,dashed]->`: the label and style of the next edges. The text may run
    /// over lines.
    fn arrow(&mut self, line: &Line, cursor: &mut Cursor) {
        let t = line.text.as_str();
        let Some(head) = t.find('>') else {
            return self.error(line.range, "expected `>` in an arrow statement");
        };
        let mut arrow = self.shaft(line, &t[..head]);
        let mut rest = t[head + 1..].trim().to_owned();
        if !rest.is_empty() && !rest.ends_with(';') {
            for more in Self::arrow_lines(cursor) {
                rest.push('\n');
                rest.push_str(&more);
            }
        }
        let rest = rest.strip_suffix(';').unwrap_or(&rest).trim();
        if !rest.is_empty() {
            arrow.label = Some(lines::text(rest));
        }
        self.arrow = arrow;
    }

    /// The arrow with a label beside it: `label`, `->label`, or `-[#red]->label`.
    fn side_arrow(&mut self, line: &Line, text: &str) -> Arrow {
        let text = text.trim();
        let (mut arrow, label) = match text.split_once('>') {
            Some((shaft, label)) if shaft == "-" || shaft.starts_with("-[") => {
                (self.shaft(line, shaft), label)
            }
            _ => (Arrow::default(), text),
        };
        let label = label.trim();
        if !label.is_empty() {
            arrow.label = Some(lines::text(label));
        }
        arrow
    }

    /// The style in an arrow's `shaft`, such as `-[#red,dashed]-`, which is part of `line`.
    fn shaft(&mut self, line: &Line, shaft: &str) -> Arrow {
        let mut arrow = Arrow::default();
        if let (Some(open), Some(close)) = (shaft.find('['), shaft.rfind(']'))
            && open < close
        {
            for part in shaft[open + 1..close].split(',').map(str::trim) {
                match part.to_ascii_lowercase().as_str() {
                    "dashed" => arrow.stroke = Some(Stroke::Dotted),
                    "dotted" => arrow.stroke = Some(Stroke::Dotted),
                    "bold" | "thickness=2" | "thickness=3" => arrow.stroke = Some(Stroke::Thick),
                    "hidden" => arrow.stroke = Some(Stroke::Invisible),
                    "" | "plain" => {}
                    p if p.starts_with('#') => match lines::color(p) {
                        Some(c) => arrow.styles.push(Style {
                            property: "stroke".into(),
                            value: c,
                        }),
                        None => self.warn(
                            line.range_of(part),
                            format!("unknown color `{part}`; drawing the default"),
                        ),
                    },
                    _ => self.warn(
                        line.range_of(part),
                        format!("arrow style `{part}` is not drawn; ignoring it"),
                    ),
                }
            }
        }
        arrow
    }

    /// `|Lane|`, `|#color|Lane|`, or `|Lane| title`: the following nodes go in that swimlane
    /// (PACT-7).
    fn lane(&mut self, line: &Line) {
        let mut parts = line.text[1..].split('|').map(str::trim);
        let mut name = parts.next().unwrap_or_default();
        let mut color = None;
        if name.starts_with('#') {
            color = Some(name);
            name = parts.next().unwrap_or_default();
        } else if name.starts_with("[#")
            && let Some((c, rest)) = name[1..].split_once(']')
        {
            // `|[#color]Lane|`
            color = Some(c.trim());
            name = rest.trim();
        }
        if name.is_empty() {
            return self.error(line.range, "expected a swimlane name such as `|Lane|`");
        }
        self.chart.lanes = true;
        let i = match self.lanes.get(name) {
            Some(&i) => i,
            None => {
                let first = self.lanes.is_empty();
                let i = self.subgraph(name, line.range);
                self.lanes.insert(name.to_owned(), i);
                if first {
                    self.adopt_earlier(i);
                }
                i
            }
        };
        // Any statement of the lane may set its color and title.
        if let Some(color) = color {
            let fill = lines::fill(color, line.range_of(color), &mut self.d);
            self.chart.subgraphs[i].styles = fill.into_iter().collect();
        }
        if let Some(title) = parts.next().filter(|t| !t.is_empty()) {
            self.chart.subgraphs[i].title = Label::plain(lines::text(title));
        }
        self.lane = Some(i);
        for rest in parts {
            self.leftover(line, rest);
        }
    }

    /// Moves the nodes and top-level groups made before the first `|Lane|` into that lane, so
    /// every part of a swimlane chart is in a lane.
    fn adopt_earlier(&mut self, lane: usize) {
        let placed: HashSet<&String> = self
            .chart
            .subgraphs
            .iter()
            .flat_map(|s| s.members.iter())
            .collect();
        let mut earlier: Vec<String> = Vec::new();
        for n in &self.chart.nodes {
            if !placed.contains(&n.id) {
                earlier.push(n.id.clone());
            }
        }
        for s in &self.chart.subgraphs[..lane] {
            if !placed.contains(&s.id) {
                earlier.push(s.id.clone());
            }
        }
        self.chart.subgraphs[lane].members = earlier;
    }

    fn subgraph(&mut self, title: &str, range: TextRange) -> usize {
        let i = self.chart.subgraphs.len();
        self.chart.subgraphs.push(Subgraph {
            id: format!("g{}", i + 1),
            title: Label::plain(lines::text(title)),
            direction: None,
            members: Vec::new(),
            classes: Vec::new(),
            styles: Vec::new(),
            click: None,
            tooltip: None,
            metadata: Vec::new(),
            range,
            region: false,
        });
        i
    }

    /// `partition Name {`, `group Name`, and the other groupings: the following nodes go in
    /// a box with the title (PACT-7).
    fn group(&mut self, line: &Line) {
        let rest = line.after_word();
        let (rest, brace) = match rest.strip_suffix('{') {
            Some(r) => (r.trim_end(), true),
            None => (rest, false),
        };
        // A `#color` is before the name or after it; a `<<stereotype>>` is not drawn.
        let mut colored = rest.starts_with('#');
        let (mut styles, rest) = lines::leading_color(line, rest, &mut self.d);
        let quoted = rest.strip_prefix('"').and_then(|r| r.find('"'));
        let end = match quoted {
            Some(i) => i + 2,
            None => [" #", "<<"]
                .iter()
                .filter_map(|p| rest.find(p))
                .min()
                .unwrap_or(rest.len()),
        };
        let (name, after) = rest.split_at(end);
        let mut after = after.trim_start();
        loop {
            if let Some(s) = after.strip_prefix("<<")
                && let Some(close) = s.find(">>")
            {
                after = s[close + 2..].trim_start();
            } else if after.starts_with('#') && !colored {
                colored = true;
                (styles, after) = lines::leading_color(line, after, &mut self.d);
            } else {
                break;
            }
        }
        self.leftover(line, after);
        let i = self.subgraph(lines::unquote(name.trim()), line.range);
        self.chart.subgraphs[i].styles = styles;
        let id = self.chart.subgraphs[i].id.clone();
        self.place(&id);
        // `partition Name` may put its `{` on the next line; `group` closes with `end group`.
        let brace = brace || line.word() != "group";
        self.push(
            Open::Group {
                subgraph: i,
                brace,
                range: line.range,
            },
            line.range,
        );
    }

    /// `}` or `end group`, which each close any grouping.
    fn close_group(&mut self, line: &Line, brace: bool) {
        if matches!(self.stack.last(), Some(Open::Group { .. })) {
            self.stack.pop();
        } else {
            let what = if brace { "`}`" } else { "`end group`" };
            self.error(line.range, format!("{what} without a group to close"));
        }
    }

    fn if_(&mut self, line: &Line) {
        let Some((cond, rest)) = parens(line.after_word()) else {
            return self.error(line.range, "expected `(condition)` after `if`");
        };
        let text = lines::text(cond.trim());
        // `is (red) then`: the `is` label names the branch when `then` has none.
        let (is, rest) = is_label(rest);
        let (yes, rest) = label_after(rest, "then");
        let yes = yes.or(is);
        self.leftover(line, rest);
        let decision = self.add(Shape::Diamond, &text, line.range);
        self.tails = vec![Tail::branch(&decision, yes)];
        self.push(
            Open::If {
                decision,
                ends: Vec::new(),
                otherwise: false,
                range: line.range,
            },
            line.range,
        );
    }

    /// `elseif (cond) then (yes)`, with `no` from a leading `(no)` on the edge to the new test.
    /// Either label may have an arrow's style in front, as in `backward`.
    fn else_if(&mut self, line: &Line, rest: &str, no: Option<&str>) {
        match self.stack.last() {
            Some(Open::If {
                otherwise: false, ..
            }) => {}
            Some(Open::If { .. }) => {
                return self.error(line.range, "`elseif` after `else`; expected `endif`");
            }
            _ => return self.error(line.range, "`elseif` belongs in an `if`"),
        }
        let Some((cond, rest)) = parens(rest) else {
            return self.error(line.range, "expected `(condition)` after `elseif`");
        };
        self.bake();
        let Some(Open::If { decision, ends, .. }) = self.stack.last_mut() else {
            return self.error(line.range, "`elseif` belongs in an `if`");
        };
        ends.append(&mut self.tails);
        let from = decision.clone();
        let (is, rest) = is_label(rest);
        let then = keyword(rest, "then");
        let (yes, rest) = then.and_then(parens).unwrap_or(("", then.unwrap_or(rest)));
        self.leftover(line, rest);
        let next = self.node(Shape::Diamond, &lines::text(cond.trim()), line.range);
        let no = self.side_arrow(line, no.unwrap_or_default());
        self.styled_edge(&from, &next, no, line.range);
        if let Some(Open::If { decision, .. }) = self.stack.last_mut() {
            *decision = next.clone();
        }
        self.last = Some(next.clone());
        let mut yes = self.styled_branch(&next, line, yes);
        yes.label = yes.label.or(is);
        self.tails = vec![yes];
    }

    /// The start of a branch at `node` with the label `text`, with an arrow's style in front of it
    /// if any (`-[#red]->no`).
    fn styled_branch(&mut self, node: &str, line: &Line, text: &str) -> Tail {
        let mut arrow = self.side_arrow(line, text);
        let mut tail = Tail::branch(node, arrow.label.take());
        tail.arrow = Some(arrow).filter(|a| !a.is_empty());
        tail
    }

    fn else_(&mut self, line: &Line) {
        if matches!(
            self.stack.last(),
            Some(Open::If {
                otherwise: false,
                ..
            })
        ) {
            self.bake();
        }
        let Some(Open::If {
            decision,
            ends,
            otherwise,
            ..
        }) = self.stack.last_mut()
        else {
            return self.error(line.range, "`else` belongs in an `if`");
        };
        if *otherwise {
            let range = line.range;
            return self.error(range, "`if` already has an `else`");
        }
        *otherwise = true;
        ends.append(&mut self.tails);
        let node = decision.clone();
        let (no, rest) = parens(line.after_word()).unwrap_or(("", line.after_word()));
        self.leftover(line, rest);
        self.tails = vec![self.styled_branch(&node, line, no)];
    }

    fn end_if(&mut self, line: &Line) {
        let is = |o: &Open| matches!(o, Open::If { .. });
        if !self.unwind(line, is, "`endif` without an `if` to close") {
            return;
        }
        self.bake();
        let Some(Open::If {
            decision,
            mut ends,
            otherwise,
            ..
        }) = self.stack.pop()
        else {
            return self.error(line.range, "`endif` without an `if` to close");
        };
        ends.append(&mut self.tails);
        if !otherwise {
            ends.push(Tail::plain(&decision));
        }
        self.tails = ends;
    }

    fn switch(&mut self, line: &Line) {
        let Some((cond, rest)) = parens(line.after_word()) else {
            return self.error(line.range, "expected `(value)` after `switch`");
        };
        self.leftover(line, rest);
        let decision = self.add(Shape::Diamond, &lines::text(cond.trim()), line.range);
        self.tails.clear();
        self.push(
            Open::Switch {
                decision,
                ends: Vec::new(),
                cases: 0,
                range: line.range,
            },
            line.range,
        );
    }

    fn case(&mut self, line: &Line) {
        if matches!(self.stack.last(), Some(Open::Switch { .. })) {
            self.bake();
        }
        let Some(Open::Switch {
            decision,
            ends,
            cases,
            ..
        }) = self.stack.last_mut()
        else {
            return self.error(line.range, "`case` belongs in a `switch`");
        };
        if *cases > 0 {
            ends.append(&mut self.tails);
        }
        *cases += 1;
        let node = decision.clone();
        let (value, rest) = label(line.after_word());
        self.leftover(line, rest);
        self.tails = vec![Tail::branch(&node, value)];
    }

    fn end_switch(&mut self, line: &Line) {
        let is = |o: &Open| matches!(o, Open::Switch { .. });
        if !self.unwind(line, is, "`endswitch` without a `switch` to close") {
            return;
        }
        self.bake();
        let Some(Open::Switch {
            decision,
            mut ends,
            cases,
            ..
        }) = self.stack.pop()
        else {
            return self.error(line.range, "`endswitch` without a `switch` to close");
        };
        ends.append(&mut self.tails);
        if cases == 0 {
            ends.push(Tail::plain(&decision));
        }
        self.tails = ends;
    }

    fn while_(&mut self, line: &Line) {
        let Some((cond, rest)) = parens(line.after_word()) else {
            return self.error(line.range, "expected `(condition)` after `while`");
        };
        let (yes, rest) = is_label(rest);
        self.leftover(line, rest);
        let decision = self.add(Shape::Diamond, &lines::text(cond.trim()), line.range);
        self.tails = vec![Tail::labeled(&decision, yes)];
        self.push(
            Open::While {
                decision,
                backward: None,
                breaks: Vec::new(),
                range: line.range,
            },
            line.range,
        );
    }

    /// `endwhile (no)`, with the text after the words, `rest`.
    fn end_while(&mut self, line: &Line, rest: &str) {
        let is = |o: &Open| matches!(o, Open::While { .. });
        if !self.unwind(line, is, "`endwhile` without a `while` to close") {
            return;
        }
        let Some(Open::While {
            decision,
            backward,
            mut breaks,
            ..
        }) = self.stack.pop()
        else {
            return self.error(line.range, "`endwhile` without a `while` to close");
        };
        // Back to the test.
        match backward {
            Some(back) => {
                self.arrow = std::mem::take(&mut self.arrow).then(back.before);
                self.join(&back.node, line.range);
                self.styled_edge(&back.node, &decision, back.after, line.range);
            }
            None => self.join(&decision, line.range),
        }
        let (no, rest) = label(rest);
        self.leftover(line, rest);
        let mut tails = vec![Tail::labeled(&decision, no)];
        tails.append(&mut breaks);
        self.tails = tails;
    }

    fn repeat(&mut self, line: &Line, cursor: &mut Cursor) {
        let rest = line.after_word();
        let start = if rest.starts_with([':', '#']) && rest.contains(':') {
            let action = Line {
                text: rest.to_owned(),
                range: line.range_of(rest),
            };
            match self.action(&action, cursor, false) {
                Some(id) => id,
                None => return,
            }
        } else {
            self.leftover(line, rest);
            self.add(Shape::Diamond, "", line.range)
        };
        self.push(
            Open::Repeat {
                start,
                backward: None,
                breaks: Vec::new(),
                range: line.range,
            },
            line.range,
        );
    }

    /// `(before) backward :action; (after)`, an action on the way back to the loop's start, with
    /// the labels of the arrows to and from it.
    fn backward(
        &mut self,
        line: &Line,
        before: &str,
        action: &str,
        after: &str,
        cursor: &mut Cursor,
    ) {
        if !matches!(
            self.stack.last(),
            Some(Open::While { .. } | Open::Repeat { .. })
        ) {
            return self.error(line.range, "`backward` belongs in a `while` or `repeat`");
        }
        if !action.starts_with([':', '#']) {
            return self.error(line.range, "expected `:text;` after `backward`");
        }
        let action = Line {
            text: action.to_owned(),
            range: line.range_of(action),
        };
        let Some(node) = self.action(&action, cursor, true) else {
            return;
        };
        self.last = Some(node.clone());
        let back = Backward {
            node,
            before: self.side_arrow(line, before),
            after: self.side_arrow(line, after),
        };
        if let Some(Open::While { backward, .. } | Open::Repeat { backward, .. }) =
            self.stack.last_mut()
        {
            *backward = Some(back);
        }
    }

    /// `repeat while (cond) is (yes) not (no)`, with the text after the words, `rest`. An arrow
    /// after them is the one that leaves the loop.
    fn repeat_while(&mut self, line: &Line, rest: &str) {
        let is = |o: &Open| matches!(o, Open::Repeat { .. });
        if !self.unwind(line, is, "`repeat while` without a `repeat` to close") {
            return;
        }
        let Some(Open::Repeat {
            start,
            backward,
            mut breaks,
            ..
        }) = self.stack.pop()
        else {
            return self.error(line.range, "`repeat while` without a `repeat` to close");
        };
        let (cond, rest) = parens(rest).unwrap_or(("", rest));
        let (yes, rest) = is_label(rest);
        let (no, rest) = label_after(rest, "not");
        let decision = self.add(Shape::Diamond, &lines::text(cond.trim()), line.range);
        if rest.starts_with("->") || rest.starts_with("-[") {
            self.arrow = self.side_arrow(line, rest);
        } else {
            self.leftover(line, rest);
        }
        match backward {
            Some(mut back) => {
                back.before.label = stacked([yes, back.before.label]);
                self.styled_edge(&decision, &back.node, back.before, line.range);
                self.styled_edge(&back.node, &start, back.after, line.range);
            }
            None => self.edge(&decision, &start, yes, line.range),
        }
        let mut tails = vec![Tail::labeled(&decision, no)];
        tails.append(&mut breaks);
        self.tails = tails;
    }

    fn brk(&mut self, line: &Line) {
        let target = self.stack.iter_mut().rev().find_map(|o| match o {
            Open::While { breaks, .. } | Open::Repeat { breaks, .. } => Some(breaks),
            _ => None,
        });
        // Without a loop the flow goes on as if the `break` were not there.
        match target {
            Some(breaks) => breaks.append(&mut self.tails),
            None => self.error(line.range, "`break` belongs in a `while` or `repeat`"),
        }
    }

    fn fork(&mut self, line: &Line, bar: bool) {
        let (bar, from) = if bar {
            (Some(self.add(Shape::Fork, "", line.range)), Vec::new())
        } else {
            (None, self.tails.clone())
        };
        self.push(
            Open::Fork {
                bar,
                from,
                ends: Vec::new(),
                range: line.range,
            },
            line.range,
        );
    }

    fn fork_again(&mut self, line: &Line) {
        if matches!(self.stack.last(), Some(Open::Fork { .. })) {
            self.bake();
        }
        let Some(Open::Fork {
            bar, from, ends, ..
        }) = self.stack.last_mut()
        else {
            return self.error(line.range, "`fork again` belongs in a `fork` or `split`");
        };
        // Empty `split` branches repeat the same ends; keep one of each.
        ends.append(&mut self.tails);
        dedupe(ends);
        self.tails = match bar {
            Some(bar) => vec![Tail::plain(bar)],
            None => from.clone(),
        };
    }

    /// Closes a `fork` or `split`: `false`, with an error naming `closer` and `opener`, when none
    /// is open. Otherwise its bar, if it has one, is still to be drawn.
    fn join_branches(&mut self, line: &Line, closer: &str, opener: &str) -> bool {
        let is = |o: &Open| matches!(o, Open::Fork { .. });
        let missing = format!("`{closer}` without a `{opener}` to close");
        if !self.unwind(line, is, &missing) {
            return false;
        }
        self.bake();
        let Some(Open::Fork { bar, mut ends, .. }) = self.stack.pop() else {
            self.error(line.range, missing);
            return false;
        };
        ends.append(&mut self.tails);
        dedupe(&mut ends);
        self.tails = ends;
        bar.is_some()
    }

    fn end_split(&mut self, line: &Line) {
        if self.join_branches(line, "end split", "split") {
            self.add(Shape::Fork, "", line.range);
        }
    }

    /// `end fork` or `end merge`, with the text after the words, `rest`: `{and}` is a label beside
    /// the bar, drawn with its braces.
    fn end_fork(&mut self, statement: Fixed, line: &Line, rest: &str) {
        let merge = statement == Fixed::EndMerge;
        let closer = if merge { "end merge" } else { "end fork" };
        let bar = self.join_branches(line, closer, "fork");
        if bar {
            let shape = if merge { Shape::Diamond } else { Shape::Fork };
            self.add(shape, "", line.range);
        }
        let label = rest.len() > 2 && rest.starts_with('{') && rest.ends_with('}');
        if !label {
            return self.leftover(line, rest);
        }
        if let Some(target) = self.last.clone().filter(|_| bar) {
            self.chart.notes.push(Note {
                bare: true,
                target,
                side: NoteSide::After,
                label: Label::plain(lines::text(rest)),
                styles: Vec::new(),
                range: line.range_of(rest),
            });
        }
    }

    /// `note left: text`, `note right` ... `end note`, and `floating note`: beside the last
    /// node (PACT-8).
    fn note(&mut self, line: &Line, cursor: &mut Cursor) {
        let mut rest = line.text.as_str();
        if let Some(r) = keyword(rest, "floating") {
            rest = r;
        }
        let Some(r) = keyword(rest, "note") else {
            return self.error(line.range, STATEMENT);
        };
        let w = lines::word(r).to_ascii_lowercase();
        let (side, r) = match w.as_str() {
            "left" => (NoteSide::Before, r[4..].trim_start()),
            "right" => (NoteSide::After, r[5..].trim_start()),
            _ => (NoteSide::After, r),
        };
        let (decor, r) = lines::note_decor(line, r, &mut self.d);
        let Some((text, range)) = lines::note_text(line, r, true, cursor, &mut self.d) else {
            return;
        };
        let Some(target) = self.last.clone() else {
            return self.warn(
                line.range,
                "a note needs an activity before it; ignoring it",
            );
        };
        decor.tag(&lines::note_key(range));
        self.chart.notes.push(Note {
            bare: false,
            target,
            side,
            label: Label::plain(text),
            styles: decor.styles,
            range,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lower_src(body: &str) -> (Flowchart, Vec<String>) {
        let src = format!("@startuml\n{body}\n@enduml\n");
        let (diagram, d) = super::super::parse(&src).lower();
        let chart = diagram.into_graph();
        (chart, d.into_iter().map(|d| d.message).collect())
    }

    fn edges(c: &Flowchart) -> Vec<String> {
        let name = |id: &str| {
            let n = c.node(id).expect("node");
            if n.label.text.is_empty() {
                format!("{:?}", n.shape)
            } else {
                n.label.text.clone()
            }
        };
        c.edges
            .iter()
            .map(|e| match &e.label {
                Some(l) => format!("{}>{}:{}", name(&e.from), name(&e.to), l.text),
                None => format!("{}>{}", name(&e.from), name(&e.to)),
            })
            .collect()
    }

    #[test]
    fn too_deep_block_is_skipped_to_its_closer() {
        let n = MAX_DEPTH + 3;
        let deep = crate::lines::too_deep("blocks", MAX_DEPTH);
        for (open, middle, close) in [
            ("if (x) then (y)", "else", "endif"),
            ("while (x)", ":w;", "endwhile"),
            ("fork", "fork again", "end fork"),
            ("split", "split again", "end split"),
            ("switch (x)", "case (a)", "endswitch"),
            ("repeat", ":r;", "repeat while (x)"),
            ("partition p {", ":c;", "}"),
            ("group g", ":c;", "end group"),
        ] {
            let mut body = String::from("start\n");
            for _ in 0..n {
                body.push_str(&format!("{open}\n{middle}\n"));
            }
            // Closers inside a skipped action or note do not count.
            body.push_str(":a\nendif\nend group\n}\nnote left\nendwhile\nend note\n");
            for _ in 0..n {
                body.push_str(&format!("{close}\n"));
            }
            body.push_str(":after;\nstop");
            let (c, d) = lower_src(&body);
            assert_eq!(d, std::slice::from_ref(&deep), "{open}");
            assert!(c.nodes.iter().any(|x| x.label.text == "after"), "{open}");
            assert!(
                !c.nodes
                    .iter()
                    .any(|x| x.label.text.starts_with('a') && x.label.text != "after")
            );
        }
    }

    #[test]
    fn flow() {
        let (c, d) = lower_src("start\n:a;\n-> go;\n:b\nc;\nstop");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            edges(&c),
            ["SmallCircle>a", "a>b\nc:go", "b\nc>FramedCircle"]
        );
        // `end` is PlantUML's crossed circle, `stop` its ringed one.
        let (c, d) = lower_src("start\n:a;\nend");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["SmallCircle>a", "a>CrossedCircle"]);
    }

    #[test]
    fn branches() {
        let (c, d) = lower_src(
            "if (x?) then (yes)\n:a;\nelseif (y?) then (ok)\n:b;\nelse (no)\n:c;\nendif\n:d;",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            edges(&c),
            [
                "x?>a:yes", "x?>y?", "y?>b:ok", "y?>c:no", "a>d", "b>d", "c>d"
            ]
        );
        let (c, _) = lower_src("if (x) then\n:a;\nendif\n:b;");
        assert_eq!(edges(&c), ["x>a", "a>b", "x>b"]);
    }

    #[test]
    fn loops() {
        let (c, d) = lower_src("while (more?) is (yes)\n:a;\nendwhile (no)\n:b;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["more?>a:yes", "a>more?", "more?>b:no"]);
        let (c, d) = lower_src(
            "repeat :a;\n:b;\nbackward :c;\nrepeat while (again?) is (yes) not (no)\n:d;",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            edges(&c),
            ["a>b", "b>again?", "again?>c:yes", "c>a", "again?>d:no"]
        );
        let (c, _) = lower_src("while (x)\n:a;\nbreak\nendwhile\n:b;");
        assert_eq!(edges(&c), ["x>a", "x>b", "a>b"]);
    }

    #[test]
    fn backward_actions() {
        let (c, d) = lower_src(
            "while (more?) is (yes)\n:a;\nbackward :c;\nnote right: n\nendwhile (no)\n:b;",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["more?>a:yes", "a>c", "c>more?", "more?>b:no"]);
        // The note is the backward action's.
        let back = c.nodes.iter().find(|n| n.label.text == "c").unwrap();
        assert_eq!(c.notes[0].target, back.id);
        // The labels of its arrows.
        for (open, close, expected) in [
            ("while (x)", "endwhile", ["a>c:in", "c>x:out (2)"]),
            (
                "repeat :s;",
                "repeat while (x) is (y)",
                ["x>c:y\nin", "c>s:out (2)"],
            ),
        ] {
            for line in [
                "(in) backward :c; (out (2))",
                "(->in) backward:c;<<input>>(-[#red,dashed]->out (2))",
                "(-[#blue]-> in ) Backward #pink:c; ( -> out (2))",
            ] {
                let (c, d) = lower_src(&format!("{open}\n:a;\n{line}\n{close}\n:b;"));
                assert!(d.is_empty(), "{line}: {d:?}");
                let edges = edges(&c);
                for e in expected {
                    assert!(edges.iter().any(|x| x == e), "{line}: {e} in {edges:?}");
                }
            }
        }
        let (c, _) = lower_src("while (x)\nbackward :c; (-[#red,dashed]->)\nendwhile");
        let out = &c.edges[1];
        assert_eq!((out.stroke, out.styles.len()), (Stroke::Dotted, 1));
        assert!(out.label.is_none());
        for (body, message) in [
            (
                "start\nbackward :c;",
                "`backward` belongs in a `while` or `repeat`",
            ),
            (
                "while (x)\nbackward c\nendwhile",
                "expected `:text;` after `backward`",
            ),
        ] {
            assert_eq!(lower_src(body).1, [message]);
        }
        // Past the depth limit its text is skipped, with the arrow's label.
        let deep = "while (x)\n".repeat(MAX_DEPTH + 1);
        let close = "endwhile\n".repeat(MAX_DEPTH + 1);
        let (c, d) = lower_src(&format!("{deep}(in) backward :c; (out)\n{close}:after;"));
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(c.nodes.iter().any(|n| n.label.text == "after"));
    }

    #[test]
    fn forks() {
        let (c, d) = lower_src("fork\n:a;\nfork again\n:b;\nend fork\n:c;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            edges(&c),
            ["Fork>a", "Fork>b", "a>Fork", "b>Fork", "Fork>c"]
        );
        let (c, _) = lower_src(":s;\nsplit\n:a;\nsplit again\n:b;\nend split\n:c;");
        assert_eq!(edges(&c), ["s>a", "s>b", "a>c", "b>c"]);
    }

    /// PlantUML takes a `;` after most statements, and its pairs of words as one word or with
    /// `end` last.
    #[test]
    fn statements_have_several_spellings() {
        let same = |plain: &str, others: &[&str]| {
            let (c, d) = lower_src(plain);
            assert!(d.is_empty(), "{plain}: {d:?}");
            for other in others {
                let (o, d) = lower_src(other);
                assert!(d.is_empty(), "{other}: {d:?}");
                assert_eq!(edges(&o), edges(&c), "{other}");
                assert_eq!(o.nodes.len(), c.nodes.len(), "{other}");
            }
        };
        same(
            "start\n:a;\nstop",
            &["start;\n:a;\nstop;", "START ;\n:a;\nStop"],
        );
        same(":a;\nend", &[":a;\nend;"]);
        same(":a;\nkill", &[":a;\nkill;", ":a;\ndetach;"]);
        same(":a;\n(A)\n:b;", &[":a;\n(A);\n:b;"]);
        let forks = ["fork again", "forkagain", "fork again;", "Fork  Again"];
        let ends = ["end fork", "endfork", "fork end", "forkend;", "End Fork"];
        for again in forks {
            for end in ends {
                same(
                    "fork\n:a;\nfork again\n:b;\nend fork\n:c;",
                    &[&format!("fork;\n:a;\n{again}\n:b;\n{end}\n:c;")],
                );
            }
        }
        same(
            "fork\n:a;\nfork again\n:b;\nend merge\n:c;",
            &["fork\n:a;\nforkagain\n:b;\nendmerge;\n:c;"],
        );
        same(
            ":s;\nsplit\n:a;\nsplit again\n:b;\nend split\n:c;",
            &[
                ":s;\nsplit;\n:a;\nsplitagain;\n:b;\nendsplit\n:c;",
                ":s;\nsplit\n:a;\nsplit again;\n:b;\nsplit end;\n:c;",
            ],
        );
        same(
            "while (x) is (y)\n:a;\nbreak\nendwhile (n)\n:b;",
            &[
                "while (x) is (y);\n:a;\nbreak;\nend while (n);\n:b;",
                "while (x) equals (y)\n:a;\nbreak\nwhile end (n)\n:b;",
                "while (x) equal (y)\n:a;\nbreak\nwhileend(n)\n:b;",
            ],
        );
        same(
            "repeat\n:a;\nrepeat while (x) is (y) not (n)\n:b;",
            &[
                "repeat;\n:a;\nrepeat while (x) is (y) not (n);\n:b;",
                "repeat\n:a;\nrepeatwhile (x) equals (y) not (n)\n:b;",
                // The arrow is the one out of the loop.
                "repeat\n:a;\nrepeat while (x) is (y) -> n;\n:b;",
            ],
        );
        same(
            "if (x) then (y)\n:a;\nelse (n)\n:b;\nendif\n:c;",
            &[
                "if (x) then (y);\n:a;\nelse (n);\n:b;\nend if;\n:c;",
                "if (x) is (y) then;\n:a;\nelse (n)\n:b;\nendif;\n:c;",
                "if (x) equals (y) then\n:a;\nelse (->n)\n:b;\nendif\n:c;",
                "if(x)equal(y)then\n:a;\nelse(-[#red]->n)\n:b;\nENDIF\n:c;",
            ],
        );
        same(
            "if (x) then (y)\n:a;\n(n) elseif (z) then (w)\n:b;\nendif\n:c;",
            &[
                "if (x) then (y)\n:a;\n(n) else if (z) equals (w) then;\n:b;\nendif\n:c;",
                "if (x) then (y)\n:a;\n(->n) elseif (z) then (-[dashed]->w);\n:b;\nendif\n:c;",
            ],
        );
        same(
            "switch (x)\ncase (1)\n:a;\nendswitch\n:b;",
            &["switch (x);\ncase (1);\n:a;\nend switch;\n:b;"],
        );
        same(
            "group g\n:a;\nend group\n:b;",
            &[
                "group g\n:a;\nendgroup;\n:b;",
                "group g\n:a;\ngroup end\n:b;",
                "group g\n{\n:a;\n}\n:b;",
                "partition g\n:a;\ngroupend\n:b;",
            ],
        );
        // The colors before a `;`.
        let (c, d) = lower_src("start <<#red>>;\nif (a) then (b) <<#red>>;\nendif");
        assert!(d.is_empty(), "{d:?}");
        assert!(c.nodes.iter().all(|n| !n.styles.is_empty()));
    }

    #[test]
    fn labels_of_branches_have_styles() {
        let (c, d) = lower_src(
            "if (x) then (y)\n:a;\n(-[#red]->n) elseif (z) then (-[dashed]->w)\n:b;\n\
             else (-[#blue,bold]->v)\n:c;\nendif",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["x>a:y", "x>z:n", "z>b:w", "z>c:v"]);
        let styles: Vec<_> = (c.edges.iter())
            .map(|e| (e.stroke, e.styles.len()))
            .collect();
        assert_eq!(
            styles,
            [
                (Stroke::Normal, 0),
                (Stroke::Normal, 1),
                (Stroke::Dotted, 0),
                (Stroke::Thick, 1)
            ]
        );
    }

    #[test]
    fn tests_run_over_lines() {
        let (c, d) = lower_src(
            "if (a\n(b) c) then (d\n- e)\n:x;\n(no\nway) elseif (f\n  g) then (h)\n:y;\nelse (i\nj)\n\
             :z;\nendif\n#red:while (k\nl)\nendwhile (m\nn)\nrepeat\n:r;\nrepeat while (o\np)",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            edges(&c)[..4],
            [
                "a\n(b) c>x:d\n- e",
                "a\n(b) c>f\ng:no\nway",
                "f\ng>y:h",
                "f\ng>z:i\nj"
            ]
        );
        assert!(c.nodes.iter().any(|n| n.label.text == "k\nl"));
        assert!(edges(&c).contains(&"k\nl>Diamond:m\nn".to_owned()));
        // A test that is never closed takes no statement with it.
        let (c, d) = lower_src("if (a\n:x (b);\nstop");
        assert_eq!(d, ["expected `(condition)` after `if`"]);
        assert_eq!(edges(&c), ["x (b)>FramedCircle"]);
        // Nor does it read every line after it.
        let long = format!("{}:x;", "if (a\nb\n".repeat(20_000));
        assert_eq!(lower_src(&long).1.len(), 40_000);
    }

    #[test]
    fn text_after_a_statement_is_an_error() {
        for (body, message) in [
            ("if (x) thne (y)\nendif", "unexpected `thne (y)`"),
            ("if (x) then (y) z\nendif", "unexpected `z`"),
            ("if (x) then\nelse z\nendif", "unexpected `z`"),
            (
                "if (x) then\nelseif (y) than (z)\nendif",
                "unexpected `than (z)`",
            ),
            ("if (x) then\nendif z", "unexpected `z`"),
            ("switch (x) y\ncase (1)\nendswitch", "unexpected `y`"),
            ("switch (x)\ncase (1) y\nendswitch", "unexpected `y`"),
            ("switch (x)\ncase (1)\nendswitch y", "unexpected `y`"),
            ("while (x) si (y)\nendwhile", "unexpected `si (y)`"),
            ("while (x)\nendwhile y", "unexpected `y`"),
            (
                "repeat\nrepeat while (x) is (y) nto (z)",
                "unexpected `nto (z)`",
            ),
            ("fork\nfork again x\nend fork", "unexpected `x`"),
            ("fork\nend fork x", "unexpected `x`"),
            ("fork\nend merge {}", "unexpected `{}`"),
            ("split\nend split {and}", "unexpected `{and}`"),
            ("group g\nend group g", "unexpected `g`"),
            ("|a|b|c|", "unexpected `c`"),
            ("repeat x\nrepeat while (y)", "unexpected `x`"),
            ("repeat #red\nrepeat while (y)", "unexpected `#red`"),
            ("partition \"P\" x {\n}", "unexpected `x`"),
            ("partition #red P #blue {\n}", "unexpected `#blue`"),
            ("partition P <<s>> #blue x {\n}", "unexpected `x`"),
            ("note right of A : x", "unexpected `of A : x`"),
        ] {
            let d = lower_src(&format!("start\n{body}")).1;
            assert_eq!(d, [message], "{body}");
        }
    }

    #[test]
    fn a_join_has_a_label() {
        for (end, shape) in [
            ("end fork {and}", Shape::Fork),
            ("endfork{and};", Shape::Fork),
            ("end merge {and}", Shape::Diamond),
        ] {
            let (c, d) = lower_src(&format!("fork\n:a;\nfork again\n:b;\n{end}\n:c;"));
            assert!(d.is_empty(), "{end}: {d:?}");
            let [note] = &c.notes[..] else {
                panic!("{end}: {:?}", c.notes);
            };
            assert!(note.bare);
            assert_eq!(note.label.text, "{and}");
            let bar = c.node(&note.target).unwrap();
            assert_eq!(bar.shape, shape);
        }
        // Without a fork there is no bar to put it beside.
        let (c, d) = lower_src(":a;\nend fork {and}");
        assert_eq!(d, ["`end fork` without a `fork` to close"]);
        assert!(c.notes.is_empty());
    }

    #[test]
    fn lanes_have_titles_and_colors() {
        let (c, d) = lower_src(
            "|a| Label A\n:x;\n|#red|b| Label B\n:y;\n|a|\n:z;\n|#blue|a|\n:w;\n|[#green]c|\n:v;",
        );
        assert!(d.is_empty(), "{d:?}");
        let lanes: Vec<_> = (c.subgraphs.iter())
            .map(|s| (s.title.text.as_str(), s.members.len(), s.styles.len()))
            .collect();
        assert_eq!(lanes, [("Label A", 3, 1), ("Label B", 1, 1), ("c", 1, 1)]);
        let (c, d) = lower_src("|a|\n:x;\n|a| Later\n:y;\n||");
        assert_eq!(d, ["expected a swimlane name such as `|Lane|`"]);
        assert_eq!(c.subgraphs[0].title.text, "Later");
    }

    #[test]
    fn groups_and_lanes() {
        let (c, d) = lower_src("|A|\nstart\n|B|\n:x;\npartition P {\n:y;\n}\n|A|\nstop");
        assert!(d.is_empty(), "{d:?}");
        assert!(c.lanes);
        let titles: Vec<&str> = c.subgraphs.iter().map(|s| s.title.text.as_str()).collect();
        assert_eq!(titles, ["A", "B", "P"]);
        assert_eq!(c.subgraphs[0].members, ["a1", "a4"]);
        assert_eq!(c.subgraphs[1].members, ["a2", "g3"]);
        assert_eq!(c.subgraphs[2].members, ["a3"]);
    }

    #[test]
    fn errors() {
        let (_, d) = lower_src("if (x) then\n:a;");
        assert_eq!(d, ["unclosed `if`: expected `endif`"]);
        let (_, d) = lower_src("endif\nfoo bar\n:a");
        assert_eq!(
            d,
            [
                "`endif` without an `if` to close",
                STATEMENT,
                "unclosed action: expected `;` at its end"
            ]
        );
        let (_, d) = lower_src("(*) --> \"a\"\nif \"c\" then\n-->[y] \"d\"\nelse\nendif");
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(d[0].contains("older activity syntax"), "{d:?}");
    }

    #[test]
    fn elseif_after_else_is_an_error() {
        let (c, d) = lower_src("if (x) then\n:a;\nelse\n:b;\nelseif (y) then\n:c;\nendif\n:d;");
        assert_eq!(d, ["`elseif` after `else`; expected `endif`"]);
        // The line is skipped; `:c` continues the `else` branch.
        assert_eq!(edges(&c), ["x>a", "x>b", "b>c", "a>d", "c>d"]);
    }

    #[test]
    fn malformed_elseif_keeps_the_flow() {
        let (c, d) = lower_src("if (x) then\n:a;\nelseif y\n:b;\nendif\n:c;");
        assert_eq!(d, ["expected `(condition)` after `elseif`"]);
        assert_eq!(edges(&c), ["x>a", "a>b", "b>c", "x>c"]);
    }

    #[test]
    fn break_outside_a_loop_keeps_the_flow() {
        let (c, d) = lower_src(":a;\nbreak\n:b;");
        assert_eq!(d, ["`break` belongs in a `while` or `repeat`"]);
        assert_eq!(edges(&c), ["a>b"]);
    }

    #[test]
    fn arrow_style_closing_before_opening_does_not_panic() {
        let (c, d) = lower_src(":a;\n-][>\n:b;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["a>b"]);
    }

    #[test]
    fn sequential_empty_splits_stay_bounded() {
        let body = ":s;\n".to_owned() + &"split\nsplit again\nend split\n".repeat(22) + ":e;";
        let started = cpu_time::ThreadTime::now();
        let (c, d) = lower_src(&body);
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["s>e"]);
        assert!(started.elapsed().as_secs() < 5);
    }

    #[test]
    fn edges_are_capped_with_one_error() {
        let mut l = Lower::new();
        let range = TextRange::default();
        let join = |l: &mut Lower, to: &str| {
            l.tails = (0..MAX_EDGES / 2 + 1)
                .map(|i| Tail::plain(&format!("t{i}")))
                .collect();
            l.join(to, range);
        };
        join(&mut l, "x");
        join(&mut l, "y");
        join(&mut l, "z");
        assert_eq!(l.chart.edges.len(), MAX_EDGES);
        assert_eq!(l.d.len(), 1);
        assert!(l.d[0].message.contains("edges"), "{:?}", l.d[0].message);
    }

    #[test]
    fn arrow_text_runs_over_lines() {
        let (c, d) = lower_src(":a;\n-> The text\nif long, **runs** on\nto here;\n:b;");
        assert!(d.is_empty(), "{d:?}");
        let label = c.edges[0].label.as_ref().map(|l| l.text.as_str());
        assert_eq!(label, Some("The text\nif long, **runs** on\nto here"));
        // One line may leave its `;` out.
        for next in [
            ":b;",
            "if (x) then\n:b;\nendif",
            "stop",
            "repeat :b;\nrepeat while (x)",
            "partition P {\n:b;\n}",
            "note left : n;\n:b;",
        ] {
            let (c, d) = lower_src(&format!(":a;\n-> go\n{next}"));
            assert!(d.is_empty(), "{next}: {d:?}");
            let label = c.edges[0].label.as_ref().map(|l| l.text.as_str());
            assert_eq!(label, Some("go"), "{next}");
        }
    }

    #[test]
    fn arrow_before_else_labels_only_its_branch() {
        let (c, d) = lower_src("if (x) then (yes)\n:a;\n-> done;\nelse (no)\n:b;\nendif\n:c;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["x>a:yes", "x>b:no", "a>c:done", "b>c"]);
        let (c, _) = lower_src(
            "if (x) then\n:a;\n-> one;\nelseif (y) then\n:b;\n-> two;\nelse\n:c;\nendif\n:d;",
        );
        assert_eq!(
            edges(&c),
            ["x>a", "x>y", "y>b", "y>c", "a>d:one", "b>d:two", "c>d"]
        );
        let (c, _) = lower_src("switch (v)\ncase (1)\n:a;\n-> one;\ncase (2)\n:b;\nendswitch\n:c;");
        assert_eq!(edges(&c), ["v>a:1", "v>b:2", "a>c:one", "b>c"]);
        let (c, _) = lower_src("fork\n:a;\n-> one;\nfork again\n:b;\nend fork");
        assert_eq!(edges(&c), ["Fork>a", "Fork>b", "a>Fork:one", "b>Fork"]);
    }

    #[test]
    fn arrow_before_endif_styles_one_merging_edge() {
        let (c, d) = lower_src("if (x) then\n:a;\nelse\n:b;\n-[#red,dashed]->\nendif\n:c;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["x>a", "x>b", "a>c", "b>c"]);
        let styled: Vec<bool> = c
            .edges
            .iter()
            .map(|e| e.stroke == Stroke::Dotted && !e.styles.is_empty())
            .collect();
        assert_eq!(styled, [false, false, false, true]);
        // An arrow after the closer still styles every merging edge.
        let (c, _) = lower_src("if (x) then\n:a;\nelse\n:b;\nendif\n-> all;\n:c;");
        assert_eq!(edges(&c), ["x>a", "x>b", "a>c:all", "b>c:all"]);
    }

    #[test]
    fn an_edge_has_the_labels_of_all_its_arrows() {
        // As in PlantUML, an arrow's text replaces the label of the branch it starts.
        let (c, d) = lower_src("if (x) then (yes)\n-> go;\n:a;\nelse (no)\n-[#red]->\n:b;\nendif");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["x>a:go", "x>b:no"]);
        // After the branch, or on a loop's edges, the texts are one above the other.
        let (c, d) = lower_src(
            "if (x) then (yes)\n:a;\n-> one;\nelse (no)\n-> two;\nendif\n-> all;\n:c;\n\
             while (w) is (more)\n-> in;\n:l;\n-> round;\n(back) backward :k;\nendwhile (done)\n-> out;\n:d;",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            edges(&c),
            [
                "x>a:yes",
                "a>c:one\nall",
                "x>c:no\ntwo\nall",
                "c>w",
                "w>l:more\nin",
                "l>k:round\nback",
                "k>w",
                "w>d:done\nout"
            ]
        );
        // The later arrow's style, or the one before where it has none.
        for (one, two, stroke) in [
            ("-[dashed]-> one", "-> two", Stroke::Dotted),
            ("-[dashed]-> one", "-[bold]-> two", Stroke::Thick),
        ] {
            let (c, _) = lower_src(&format!(
                "if (x) then\n:a;\n{one};\nendif\n{two};\n:b;\nstop"
            ));
            let edge = c.edges.iter().find(|e| e.label.is_some()).unwrap();
            assert_eq!(edge.label.as_ref().unwrap().text, "one\ntwo");
            assert_eq!(edge.stroke, stroke);
        }
        // Text gathered without end is cut off, and one long text is not.
        let text = "x".repeat(MAX_LABEL + 1);
        let (c, _) = lower_src(&format!(":a;\n-> {text};\nsplit\nend split\n:b;"));
        assert_eq!(c.edges[0].label.as_ref().unwrap().text, text);
        let many = format!("split\n-> {};\nend split\n", "x".repeat(100)).repeat(200);
        let (c, _) = lower_src(&format!(":a;\n{many}:b;"));
        assert!(c.edges[0].label.as_ref().unwrap().text.len() < 2 * MAX_LABEL);
    }

    #[test]
    fn leading_label_before_elseif() {
        let (c, d) =
            lower_src("if (x) then (yes)\n:a;\n(no) elseif (y) then (ok)\n:b;\nendif\n:c;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            edges(&c),
            ["x>a:yes", "x>y:no", "y>b:ok", "a>c", "b>c", "y>c"]
        );
        let (c, d) = lower_src("if (x) then\n:a;\n(no) else if (y) then\n:b;\nendif");
        assert!(d.is_empty(), "{d:?}");
        assert!(edges(&c).contains(&"x>y:no".to_owned()), "{:?}", edges(&c));
    }

    #[test]
    fn closing_tag_does_not_close_an_action() {
        let (c, d) = lower_src(":This is <b>bold</b>\nand more;\n:b;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["This is <b>bold</b>\nand more>b"]);
        assert_eq!(c.nodes[0].shape, Shape::Rounded);
        let (c, _) = lower_src(":x <i>\ny;");
        assert_eq!(c.nodes[0].shape, Shape::Rounded);
        // A plain trailing `>` still closes.
        let (c, _) = lower_src(":send>");
        assert_eq!(c.nodes[0].shape, Shape::LeanRight);
    }

    #[test]
    fn long_multiline_action_is_linear() {
        let body = ":x\n".to_owned() + &"abcdefghi\n".repeat(50_000) + "done;";
        let started = cpu_time::ThreadTime::now();
        let (c, d) = lower_src(&body);
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(c.nodes.len(), 1);
        // Rescanning the growing body per line took many seconds here.
        assert!(started.elapsed().as_secs() < 2);
    }

    #[test]
    fn closer_reports_the_unclosed_inner_block() {
        let (c, d) = lower_src("start\nif (x) then\nwhile (y)\n:a;\nendif\n:b;");
        assert_eq!(d, ["unclosed `while`: expected `endwhile`"]);
        assert!(edges(&c).contains(&"a>b".to_owned()), "{:?}", edges(&c));
        let (_, d) = lower_src("while (y)\nfork\n:a;\nendwhile");
        assert_eq!(d, ["unclosed `fork`: expected `end fork`"]);
        let (_, d) = lower_src("start\nend split");
        assert_eq!(d, ["`end split` without a `split` to close"]);
        let (_, d) = lower_src("start\nend fork");
        assert_eq!(d, ["`end fork` without a `fork` to close"]);
        let (_, d) = lower_src("if (x) then\nend split\nendif");
        assert_eq!(d, ["`end split` without a `split` to close"]);
    }

    #[test]
    fn closer_reports_unclosed_repeat_switch_and_group() {
        let (_, d) = lower_src("start\nif (x) then\nrepeat\n:a;\nendif\n:b;");
        assert_eq!(d, ["unclosed `repeat`: expected `repeat while`"]);
        let (c, d) = lower_src("if (x) then\nswitch (v)\ncase (1)\n:a;\nendif\n:b;");
        assert_eq!(d, ["unclosed `switch`: expected `endswitch`"]);
        assert!(edges(&c).contains(&"a>b".to_owned()), "{:?}", edges(&c));
        let (c, d) = lower_src("fork\npartition P {\n:a;\nend fork\n:b;");
        assert_eq!(d, ["unclosed `partition`: expected `}`"]);
        assert!(edges(&c).contains(&"a>Fork".to_owned()), "{:?}", edges(&c));
        let (_, d) = lower_src("while (y)\ngroup G\n:a;\nendwhile");
        assert_eq!(d, ["unclosed `group`: expected `end group`"]);
        // A repeat popped by `endwhile` keeps its breaks as open ends.
        let (c, d) = lower_src("while (y)\nrepeat\nbreak\nendwhile\n:z;");
        assert_eq!(d, ["unclosed `repeat`: expected `repeat while`"]);
        assert!(c.edges.len() >= 2);
    }

    #[test]
    fn deduped_tails_with_different_arrows_keep_the_first() {
        let (c, d) = lower_src(":s;\nsplit\n-> one;\nsplit again\n-> two;\nend split\n:c;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["s>c:one"]);
        // Distinct nodes keep their own arrows.
        let (c, _) = lower_src("fork\n:a;\n-> one;\nfork again\n:b;\n-> two;\nend fork");
        assert_eq!(edges(&c), ["Fork>a", "Fork>b", "a>Fork:one", "b>Fork:two"]);
    }

    #[test]
    fn elseif_without_an_if_is_an_error() {
        let (_, d) = lower_src("start\n(no) elseif (y) then\n:a;");
        assert_eq!(d, ["`elseif` belongs in an `if`"]);
        let (_, d) = lower_src("start\n(no) else if (y) then\n:a;");
        assert_eq!(d, ["`elseif` belongs in an `if`"]);
        let (_, d) = lower_src("while (w)\n(no) elseif (y) then\nendwhile");
        assert_eq!(d, ["`elseif` belongs in an `if`"]);
        let (_, d) = lower_src("start\nelseif (y) then");
        assert_eq!(d, ["`elseif` belongs in an `if`"]);
    }

    #[test]
    fn leading_label_without_elseif_is_not_a_connector_or_elseif() {
        let (_, d) = lower_src("start\n(no) foo");
        assert_eq!(d, [STATEMENT]);
        let (_, d) = lower_src("start\n(no) elsewhere");
        assert_eq!(d, [STATEMENT]);
    }

    #[test]
    fn ends_in_tag_edges() {
        assert!(ends_in_tag("x <b>"));
        assert!(ends_in_tag("x </b>"));
        assert!(ends_in_tag("x <abcde>"));
        // Six-character names and empty tags are not tags.
        assert!(!ends_in_tag("x <abcdef>"));
        assert!(!ends_in_tag("x <>"));
        assert!(!ends_in_tag("x </>"));
        assert!(!ends_in_tag("send>"));
        assert!(!ends_in_tag("a < b>"));
        assert!(!ends_in_tag("a/b>"));
        assert!(!ends_in_tag(""));
        assert!(!ends_in_tag(">"));
        // Non-ASCII names count in characters, not bytes.
        assert!(ends_in_tag("x <\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}>"));
        assert!(!ends_in_tag("x <\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}>"));
        assert!(ends_in_tag("x <\u{65e5}\u{672c}>"));
        assert!(!ends_in_tag("\u{65e5}\u{672c}>"));
        let (c, _) = lower_src(":x <abcdef>");
        assert_eq!(c.nodes[0].shape, Shape::LeanRight);
        let (c, _) = lower_src(":x <>");
        assert_eq!(c.nodes[0].shape, Shape::LeanRight);
    }

    #[test]
    fn action_end_handles_stereotypes_and_tags() {
        assert_eq!(action_end("a;"), Some((1, ';')));
        assert_eq!(action_end("a; <<input>>"), Some((1, ';')));
        assert_eq!(action_end("a;<<input>>  "), Some((1, ';')));
        assert_eq!(action_end("a <b>"), None);
        assert_eq!(action_end("a"), None);
        assert_eq!(action_end(""), None);
        assert_eq!(action_end("\u{e9};"), Some((2, ';')));
    }

    #[test]
    fn stereotypes_shape_and_color() {
        let (c, d) = lower_src(
            ":a; <<procedure>>\n:b; <<In-Put>> <<#pink>>\n:c\nd; <<##[dashed]blue>> <<###red>>\n\
             :e; <<my-style>>\n:f; <<FontColor:red;BackGroundColor:blue;>>",
        );
        assert!(d.is_empty(), "{d:?}");
        let nodes: Vec<_> = (c.nodes.iter())
            .map(|n| {
                let styles: Vec<String> = (n.styles.iter())
                    .map(|s| format!("{}:{}", s.property, s.value))
                    .collect();
                (n.label.text.as_str(), n.shape, styles.join(";"))
            })
            .collect();
        let want = [
            ("a", Shape::FramedRect, ""),
            ("b", Shape::LeanLeft, "fill:#ffc0cb"),
            (
                "c\nd",
                Shape::Rounded,
                "stroke:#0000ff;stroke-dasharray:5 5;color:#ff0000",
            ),
            ("e", Shape::Rounded, ""),
            ("f", Shape::Rounded, "color:#ff0000;fill:#0000ff"),
        ];
        assert_eq!(nodes, want.map(|(t, s, c)| (t, s, c.to_owned())));
        let (_, d) = lower_src(":a; <<#nope>>\nstart <<#nope>>");
        assert_eq!(d.len(), 2, "{d:?}");
        assert!(
            d.iter()
                .all(|d| d == "unknown color `#nope`; drawing the default")
        );
    }

    #[test]
    fn stereotypes_color_the_other_statements() {
        let src = "start <<#red>>\nif (a?) then (yes) <<#red>>\n:b;\n\
                   (no) elseif (c?) then (yes) <<#red>>\n:d;\nendif <<#red>>\n\
                   while (e?) is (yes) <<#red>>\n:f;\nendwhile (no)\n\
                   repeat <<#red>>\n:g;\nrepeat while (h?) is (yes) not (no) <<#red>>\n\
                   switch (i?) <<#red>>\ncase (1)\n:j;\nendswitch\n\
                   fork <<#red>>\n:k;\nfork again\n:l;\nend fork\nstop <<#red>>";
        let (c, d) = lower_src(src);
        assert!(d.is_empty(), "{d:?}");
        let bare: String = src.replace(" <<#red>>", "");
        let (plain, _) = lower_src(&bare);
        assert_eq!(edges(&c), edges(&plain));
        let red = |n: &&Node| n.styles.iter().any(|s| s.value == "#ff0000");
        assert_eq!(c.nodes.iter().filter(red).count(), 9);
        assert!(
            c.nodes
                .iter()
                .filter(|n| n.shape == Shape::Rounded)
                .all(|n| !red(&n))
        );
        // Text that looks like one is kept.
        let (c, _) = lower_src("if (a << b) then (c >> d)\n:x;\nendif");
        assert_eq!(c.nodes[0].label.text, "a << b");
    }

    #[test]
    fn a_url_after_an_action_is_its_link() {
        let (c, d) = lower_src(
            ":a; [[https://a.b/c]]\n:b\nc; <<input>> [[https://a.b/c the page]]\n:d]\n:e [[u v]];",
        );
        assert!(d.is_empty(), "{d:?}");
        let nodes: Vec<_> = (c.nodes.iter())
            .map(|n| (n.label.text.as_str(), n.shape))
            .collect();
        assert_eq!(
            nodes,
            [
                ("a", Shape::Rounded),
                ("b\nc", Shape::LeanLeft),
                ("d", Shape::Rect),
                ("e [[u v]]", Shape::Rounded)
            ]
        );
        let urls: Vec<_> = (c.nodes.iter())
            .map(|n| match &n.click {
                Some(crate::flowchart::Click::Link { url, .. }) => url.as_str(),
                _ => "",
            })
            .collect();
        // The last one is in the action's text.
        assert_eq!(urls, ["https://a.b/c", "https://a.b/c", "", "u"]);
    }

    #[test]
    fn list_items_are_actions() {
        let (c, d) = lower_src("- a\n- b > c <<#red>>\n* d; <<input>>");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["a>b > c", "b > c>d;"]);
        assert_eq!(c.nodes[1].styles[0].value, "#ff0000");
        assert_eq!(c.nodes[2].shape, Shape::LeanLeft);
    }

    #[test]
    fn stereotype_on_a_later_action_line() {
        let (c, d) = lower_src(":a\nb; <<input>>\n:c;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(c.nodes.len(), 2);
        assert_eq!(c.nodes[0].label.text, "a\nb");
        assert_eq!(c.nodes[0].shape, Shape::LeanLeft);
        // Only the newest line closes it: a `;` mid-body does not.
        let (c, d) = lower_src(":a;b\nc;");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(c.nodes.len(), 1);
        assert_eq!(c.nodes[0].label.text, "a;b\nc");
    }

    #[test]
    fn arrow_before_the_first_case_is_dropped_not_leaked() {
        let (c, d) = lower_src("switch (v)\n-> early;\ncase (1)\n:a;\ncase (2)\n:b;\nendswitch");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(edges(&c), ["v>a:1", "v>b:2"]);
    }

    #[test]
    fn edge_cap_applies_to_direct_edges() {
        let mut l = Lower::new();
        let range = TextRange::default();
        l.chart.edges = (0..MAX_EDGES).map(|_| Edge::new("p", "q", range)).collect();
        l.edge("a", "b", None, range);
        l.edge("a", "b", Some("x".into()), range);
        assert_eq!(l.chart.edges.len(), MAX_EDGES);
        assert_eq!(l.d.len(), 1);

        // `elseif` still adds its node and tails past the cap.
        let mut l = Lower::new();
        l.chart.edges = (0..MAX_EDGES).map(|_| Edge::new("p", "q", range)).collect();
        let at = |t: &str| Line {
            text: t.to_owned(),
            range,
        };
        l.statement(&at("if (x) then"), &mut Cursor::new(Vec::new()));
        l.statement(&at("elseif (y) then"), &mut Cursor::new(Vec::new()));
        assert_eq!(l.chart.edges.len(), MAX_EDGES);
        assert_eq!(l.chart.nodes.len(), 2);
        assert_eq!(l.tails.len(), 1);
        assert_eq!(l.d.len(), 1);

        // `repeat while` too, without a second error.
        let mut l = Lower::new();
        l.chart.edges = (0..MAX_EDGES).map(|_| Edge::new("p", "q", range)).collect();
        for t in ["repeat", ":a;", "repeat while (c)", ":z;"] {
            l.statement(&at(t), &mut Cursor::new(Vec::new()));
        }
        assert_eq!(l.chart.edges.len(), MAX_EDGES);
        assert_eq!(l.chart.nodes.len(), 4);
        assert_eq!(l.d.len(), 1);
        assert!(l.d[0].message.contains("edges"));
    }
}
