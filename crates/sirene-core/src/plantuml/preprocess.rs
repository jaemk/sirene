//! The PlantUML preprocessor (PPRE-*): `!define`, `$variables`, `!if`, `!while`, `!function`,
//! `!procedure`, and the `%` builtins, evaluated before the parser reads a document. The result
//! is the expanded text plus a map from it back to the source, so a diagnostic on an expanded line
//! is reported where the user wrote the directive or call that produced it (PPRE-2).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rowan::{TextRange, TextSize};

use super::c4lib;
use super::include::{self, Included, Place};
use crate::diagnostic::Diagnostic;

/// How deep calls, define expansions, includes, and `!while` loops nest in total (PPRE-3).
const MAX_DEPTH: usize = 64;
/// How deep expressions nest in total: each evaluated expression or argument, `(`, and unary
/// operator is a level, across calls (PPRE-3). It keeps the recursion in a small stack.
const MAX_NEST: usize = 64;
const NEST_LIMIT: &str = "expressions nest more than 64 deep";
/// How many `!while` iterations a document runs in total (PPRE-3).
const MAX_ITERATIONS: usize = 10_000;
/// The most function and procedure calls in a document (PPRE-3).
const MAX_CALLS: usize = 100_000;
/// The most define expansions and includes in a document (PPRE-3).
const MAX_EXPANSIONS: usize = 100_000;
/// How long the expanded text may be (PPRE-3).
const MAX_OUTPUT: usize = 16 << 20;
/// How much text variables, arguments, and partial results hold at once (PPRE-3).
const MAX_HELD: usize = 64 << 20;
const HELD_LIMIT: &str = "the preprocessor holds more than 64 MiB of text";
/// How much text `+`, comparisons, and builtins copy or read in total (PPRE-3).
const MAX_WORK: usize = 256 << 20;
const WORK_LIMIT: &str = "the preprocessor copies or compares more than 256 MiB of text";

/// Builtins that read the environment or the clock, which sirene does not evaluate.
const ENVIRONMENT: [&str; 7] = [
    "getenv",
    "load_json",
    "dirpath",
    "filename",
    "file_exists",
    "date",
    "now",
];

/// The builtins sirene evaluates.
const BUILTINS: [&str; 21] = [
    "true",
    "false",
    "newline",
    "n",
    "breakline",
    "strlen",
    "strpos",
    "chr",
    "ord",
    "mod",
    "dec2hex",
    "hex2dec",
    "boolval",
    "upper",
    "lower",
    "string",
    "intval",
    "not",
    "substr",
    "variable_exists",
    "function_exists",
];

/// A document after expansion.
#[derive(Debug, Clone)]
pub(crate) struct Expansion {
    /// The expanded text the parser reads.
    pub text: String,
    /// Problems the preprocessor found, in source positions.
    pub diagnostics: Vec<Diagnostic>,
    /// Whether the document held `@startdef` blocks and nothing else to draw.
    pub only_definitions: bool,
    /// The files included (PPRE-6), and those that could not be read.
    pub files: Vec<Included>,
    segments: Vec<Segment>,
}

/// A run of expanded text and the source it came from.
#[derive(Debug, Clone)]
struct Segment {
    start: usize,
    end: usize,
    source: Range<usize>,
    /// The text is the source's own, so offsets inside it map exactly.
    verbatim: bool,
    /// The included file whose line it is.
    file: Option<Rc<str>>,
}

/// `message`, about a line of the included `file` when there is one.
fn located(file: Option<&Rc<str>>, message: String) -> String {
    match file {
        Some(file) => format!("in `{file}`: {message}"),
        None => message,
    }
}

impl Expansion {
    /// Moves a diagnostic on the expanded text to the source, naming the included file it is in.
    pub fn move_to_source(&self, d: &mut Diagnostic) {
        let at = usize::from(d.range.start());
        let i = self.segments.partition_point(|s| s.start <= at);
        if let Some(s) = i.checked_sub(1).and_then(|i| self.segments.get(i)) {
            d.message = located(s.file.as_ref(), std::mem::take(&mut d.message));
        }
        d.range = self.to_source(d.range);
    }

    /// The source range an expanded range came from. Text the source holds itself keeps its exact
    /// range; text a directive or call produced maps to that directive or call.
    pub fn to_source(&self, range: TextRange) -> TextRange {
        let Some(last) = self.segments.last() else {
            return TextRange::default();
        };
        let start = usize::from(range.start());
        let end = usize::from(range.end()).max(start);
        let from = self.locate(start, false).unwrap_or(last.source.end);
        let to = if end > start {
            self.locate(end - 1, true)
        } else {
            self.locate(start, false)
        }
        .unwrap_or(last.source.end);
        let size = |n: usize| TextSize::new(u32::try_from(n).unwrap_or(u32::MAX));
        TextRange::new(size(from), size(to.max(from)))
    }

    /// The source offset of expanded offset `at`; `after` is the end of the byte there.
    fn locate(&self, at: usize, after: bool) -> Option<usize> {
        let i = self
            .segments
            .partition_point(|s| s.start <= at)
            .checked_sub(1)?;
        let s = &self.segments[i];
        if at >= s.end {
            return None;
        }
        Some(if s.verbatim {
            (s.source.start + (at - s.start) + usize::from(after)).min(s.source.end)
        } else if after {
            s.source.end
        } else {
            s.source.start
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Int(i64),
    /// Shared, so reading a variable or passing an argument does not copy the text.
    Str(Rc<String>),
}

impl Value {
    fn str(s: impl Into<String>) -> Value {
        Value::Str(Rc::new(s.into()))
    }

    fn empty() -> Value {
        Value::str(String::new())
    }

    fn text(&self) -> Cow<'_, str> {
        match self {
            Value::Int(n) => Cow::Owned(n.to_string()),
            Value::Str(s) => Cow::Borrowed(s.as_str()),
        }
    }

    fn into_text(self) -> String {
        match self {
            Value::Int(n) => n.to_string(),
            Value::Str(s) => Rc::unwrap_or_clone(s),
        }
    }

    fn int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            Value::Str(s) => s.trim().parse().ok(),
        }
    }

    fn truthy(&self) -> bool {
        match self {
            Value::Int(n) => *n != 0,
            Value::Str(s) => {
                !(s.is_empty() || s.as_str() == "0" || s.eq_ignore_ascii_case("false"))
            }
        }
    }

    fn flag(b: bool) -> Value {
        Value::Int(i64::from(b))
    }

    /// The bytes of text the value holds (MAX_HELD).
    fn size(&self) -> usize {
        match self {
            Value::Int(_) => 0,
            Value::Str(s) => s.len(),
        }
    }
}

/// An expression that did not evaluate: `Soft` when it does not read as an expression (so a call
/// argument may be plain text), `Hard` when it does and fails, and `Limit` when it passes a
/// bound, which stops the expansion.
enum Failure {
    Soft(String),
    Hard(String),
    Limit(String),
}

type Eval = Result<Value, Failure>;

#[derive(Debug, Clone)]
struct Define {
    params: Option<Vec<String>>,
    body: String,
}

#[derive(Debug, Clone)]
struct Function {
    params: Vec<(String, Option<String>)>,
    body: Vec<Line>,
    procedure: bool,
}

/// A line of the document, or of a file it includes.
#[derive(Debug, Clone)]
pub(super) struct Line {
    pub text: String,
    /// The line with its terminator.
    full: Range<usize>,
    /// The line without surrounding whitespace.
    trimmed: Range<usize>,
    /// The line is in a `/' ... '/` comment, which is not evaluated.
    pub comment: bool,
    /// The line is of an included file, so its ranges are not in the document.
    pub foreign: bool,
}

/// What running a block of lines ended with.
enum Flow {
    Next,
    Return(Value),
}

/// An open `!if`.
struct Branch {
    active: bool,
    /// A branch ran, or the `!if` is inside a skipped one.
    done: bool,
    /// Where the `!if` line is in the document.
    at: Range<usize>,
}

/// Expands the preprocessor lines of `src`; `None` when it has none, or when its only `%name(...)`
/// calls in text leave every line as written with nothing to report. The files it includes are
/// read from `dir`, when it is given (PPRE-6).
pub(crate) fn expand(src: &str, dir: Option<&Path>) -> Option<Expansion> {
    let (lines, sprite) = without_sprites(split(src));
    let directives = lines
        .iter()
        .any(|l| !l.comment && starts_preprocessing(l.text.trim()));
    if !directives && sprite.is_none() && !lines.iter().any(|l| !l.comment && builtin_call(&l.text))
    {
        return None;
    }
    let c4_document = (lines.iter())
        .any(|l| !l.comment && included(l.text.trim()).and_then(c4lib::file).is_some());
    let mut pre = Pre {
        src,
        dir,
        file: None,
        included: HashSet::new(),
        files: Vec::new(),
        c4: None,
        c4_document,
        defines: HashMap::new(),
        functions: HashMap::new(),
        scopes: vec![HashMap::new()],
        blocks: HashMap::new(),
        out: String::new(),
        segments: Vec::new(),
        before: None,
        diagnostics: Vec::new(),
        reported: HashSet::new(),
        depth: 0,
        iterations: 0,
        calls: 0,
        expansions: 0,
        held: 0,
        quiet: 0,
        nest: 0,
        work: 0,
        stopped: false,
        unclosed_if: false,
    };
    if let Some(at) = &sprite {
        pre.diagnostics
            .push(Diagnostic::warning(range(at), "sprites are not drawn"));
    }
    let (main, had_blocks) = pre.take_blocks(lines);
    let only_definitions = had_blocks && main.iter().all(|l| l.text.trim().is_empty());
    pre.exec(&main, None);
    if let Some(mut c4) = pre.c4.take()
        && !pre.stopped
    {
        // A document with no `@end` line.
        for line in c4.finish() {
            pre.emit(&line, &(src.len()..src.len()));
        }
    }
    pre.close_after_stop(&main);
    if !directives
        && sprite.is_none()
        && pre.diagnostics.is_empty()
        && pre.segments.iter().all(|s| s.verbatim)
    {
        return None;
    }
    Some(Expansion {
        text: pre.out,
        diagnostics: pre.diagnostics,
        only_definitions,
        files: pre.files,
        segments: pre.segments,
    })
}

/// `lines` without the ones that define sprites, and where the first definition starts.
fn without_sprites(lines: Vec<Line>) -> (Vec<Line>, Option<Range<usize>>) {
    let mut first = None;
    let mut closer: Option<&str> = None;
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let t = line.text.trim();
        if let Some(end) = closer {
            if (end == "}" && t == end) || (end != "}" && t.contains(end)) {
                closer = None;
            }
            continue;
        }
        let Some(data) = (!line.comment).then(|| sprite(t)).flatten() else {
            out.push(line);
            continue;
        };
        first.get_or_insert(line.trimmed.clone());
        if data.starts_with("<svg") && !data.contains("</svg>") {
            closer = Some("</svg>");
        } else if data.ends_with('{') {
            closer = Some("}");
        }
    }
    (out, first)
}

/// What a `sprite $name DATA` line defines the sprite as: `[48x48/16] {`, `<svg ...>`, or a path.
fn sprite(t: &str) -> Option<&str> {
    let (word, rest) = t.split_once(char::is_whitespace)?;
    if !word.eq_ignore_ascii_case("sprite") {
        return None;
    }
    let rest = rest.trim_start();
    let name = rest.strip_prefix('$').unwrap_or(rest);
    let n = name
        .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .unwrap_or(name.len());
    let data = name[n..].trim_start();
    let defines = data.starts_with(['[', '<', '#'])
        || data.starts_with(|c: char| c == ':' && data[1..].contains(':'))
        || data.ends_with('{')
        || (data.contains(['/', '.']) && !data.contains(char::is_whitespace));
    (n > 0 && name[..n].starts_with(char::is_alphanumeric) && defines).then_some(data)
}

/// Whether a line starts preprocessing: a directive or a `$variable` assignment.
fn starts_preprocessing(t: &str) -> bool {
    t.starts_with('!')
        || (t.starts_with('$') && assignment(t).is_some())
        || definition_id(t).is_some()
}

/// Whether a line holds a `%name(` builtin call, which text expansion evaluates.
fn builtin_call(line: &str) -> bool {
    line.match_indices('%').any(|(i, _)| {
        let rest = &line[i + 1..];
        let n = rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
        n > 0 && rest[n..].starts_with('(')
    })
}

pub(super) fn split(src: &str) -> Vec<Line> {
    let mut at = 0;
    // Inside a `/' ... '/` comment that started on an earlier line.
    let mut in_comment = false;
    src.split_inclusive('\n')
        .map(|raw| {
            let text = raw.trim_end_matches(['\n', '\r']);
            let t = text.trim();
            let comment = if in_comment {
                in_comment = !t.contains("'/");
                true
            } else if let Some(body) = t.strip_prefix("/'") {
                match body.find("'/") {
                    // A one-line comment with code after it is read as code.
                    Some(i) => body[i + 2..].trim().is_empty(),
                    None => {
                        in_comment = true;
                        true
                    }
                }
            } else {
                false
            };
            let lead = text.len() - text.trim_start().len();
            let line = Line {
                text: text.to_owned(),
                full: at..at + raw.len(),
                trimmed: at + lead..at + lead + t.len(),
                comment,
                foreign: false,
            };
            at += raw.len();
            line
        })
        .collect()
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `$name = value`, `$name ?= value`: the name (with its `$`), whether it only sets an unset
/// variable, and the value text.
fn assignment(t: &str) -> Option<(&str, bool, &str)> {
    let rest = t.strip_prefix('$')?;
    let n = rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
    if n == 0 {
        return None;
    }
    let (name, after) = (&t[..=n], rest[n..].trim_start());
    if let Some(value) = after.strip_prefix("?=") {
        Some((name, true, value.trim()))
    } else if let Some(value) = after.strip_prefix('=') {
        (!value.starts_with('=')).then_some((name, false, value.trim()))
    } else {
        None
    }
}

/// The text of `args` (which starts at an opening `(`) split at its top-level commas, and the
/// index just past the closing `)`.
fn parse_args(text: &str, open: usize) -> Option<(Vec<String>, usize)> {
    let mut depth = 0usize;
    let mut quote = None;
    let mut args = Vec::new();
    let mut from = open + 1;
    for (i, c) in text[open..].char_indices() {
        let i = open + i;
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    let last = text[from..i].trim();
                    if !(args.is_empty() && last.is_empty()) {
                        args.push(last.to_owned());
                    }
                    return Some((args, i + 1));
                }
            }
            ',' if depth == 1 => {
                args.push(text[from..i].trim().to_owned());
                from = i + 1;
            }
            _ => {}
        }
    }
    None
}

/// The calls of one text, so that a line of unclosed `name(` openers is read in linear time.
/// After a call fails to close, the scan that found it records where each later `(` it saw
/// outside quotes closes, and later calls are looked up instead of scanned again.
#[derive(Default)]
struct Openers {
    /// The `(` positions after the first unclosed call, and their closing `)`.
    after_unclosed: Option<HashMap<usize, Option<usize>>>,
}

impl Openers {
    /// `parse_args` for the `(` at `open`, scanning the rest of the text at most once in all.
    fn args(&mut self, text: &str, open: usize) -> Option<(Vec<String>, usize)> {
        if let Some(known) = &self.after_unclosed {
            // An opener the failed scan saw inside quotes is left as written.
            known.get(&open).copied().flatten()?;
            return parse_args(text, open);
        }
        let found = parse_args(text, open);
        if found.is_none() {
            self.after_unclosed = Some(closers(text, open));
        }
        found
    }
}

/// Where each `(` from `open` on closes, with `parse_args`'s rules for quotes and brackets.
fn closers(text: &str, open: usize) -> HashMap<usize, Option<usize>> {
    let mut found = HashMap::new();
    let mut stack: Vec<(usize, char)> = Vec::new();
    let mut quote = None;
    let Some(rest) = text.get(open..) else {
        return found;
    };
    for (i, c) in rest.char_indices() {
        let i = open + i;
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' | '{' => {
                stack.push((i, c));
                if c == '(' {
                    found.insert(i, None);
                }
            }
            ')' | ']' | '}' => {
                if let Some((at, '(')) = stack.pop() {
                    found.insert(at, Some(i));
                }
            }
            _ => {}
        }
    }
    found
}

/// The lowercase directive name of a trimmed line (`if` for `!if (x)`).
fn directive(t: &str) -> Option<String> {
    let rest = t.strip_prefix('!')?;
    let n = rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
    (n > 0).then(|| rest[..n].to_ascii_lowercase())
}

/// What an `!include`, `!includeurl`, `!include_once`, or `!include_many` line names.
fn included(t: &str) -> Option<&str> {
    let name = directive(t)?;
    let include = matches!(
        name.as_str(),
        "include" | "includeurl" | "include_once" | "include_many"
    );
    include.then(|| t[1 + name.len()..].trim())
}

/// `@startdef` block ids: `@startdef ID` or `@startdef(id=ID)`.
fn definition_id(t: &str) -> Option<String> {
    let head = t.get(.."@startdef".len())?;
    if !head.eq_ignore_ascii_case("@startdef") {
        return None;
    }
    let rest = t["@startdef".len()..].trim();
    let id = match rest.strip_prefix('(') {
        Some(inner) => inner
            .trim_end_matches(')')
            .split(',')
            .find_map(|p| p.trim().strip_prefix("id="))
            .unwrap_or(""),
        None => rest,
    };
    Some(id.trim().trim_matches('"').to_owned())
}

/// The included file being read: its path, and its name as written.
struct File {
    path: PathBuf,
    name: Rc<str>,
}

struct Pre<'a> {
    src: &'a str,
    /// Where the files are that the document includes, when it may read them (PPRE-6).
    dir: Option<&'a Path>,
    /// The included file whose lines are running; none in a call, which is reported where it is.
    file: Option<File>,
    /// The files included so far, with the part of each.
    included: HashSet<(PathBuf, Option<String>)>,
    /// Every file named, in order.
    files: Vec<Included>,
    /// The C4-PlantUML library, once the document has included it (PPRE-5).
    c4: Option<c4lib::Library>,
    /// Whether some line of the document includes it.
    c4_document: bool,
    defines: HashMap<String, Define>,
    functions: HashMap<String, Function>,
    /// Variable scopes: the globals, then one per call.
    scopes: Vec<HashMap<String, Value>>,
    blocks: HashMap<String, Vec<Line>>,
    out: String,
    segments: Vec<Segment>,
    /// The text written before a procedure call, for the first line that the call outputs.
    before: Option<String>,
    diagnostics: Vec<Diagnostic>,
    /// Diagnostics a loop or a repeated call would report again: range and message.
    reported: HashSet<(usize, usize, String)>,
    /// How deep calls, define expansions, includes, and `!while` loops are (MAX_DEPTH).
    depth: usize,
    iterations: usize,
    calls: usize,
    /// Define expansions and includes so far (MAX_EXPANSIONS).
    expansions: usize,
    /// The bytes of text held by variables and by values being evaluated (MAX_HELD).
    held: usize,
    /// Above zero while a function runs: its text lines are not output.
    quiet: usize,
    /// How deep expressions are (MAX_NEST).
    nest: usize,
    /// The bytes of text copied or compared so far (MAX_WORK).
    work: usize,
    stopped: bool,
    /// The document ended inside an `!if`.
    unclosed_if: bool,
}

fn range(r: &Range<usize>) -> TextRange {
    let size = |n: usize| TextSize::new(u32::try_from(n).unwrap_or(u32::MAX));
    TextRange::new(size(r.start), size(r.end.max(r.start)))
}

impl Pre<'_> {
    /// The name of the included file whose lines are running.
    fn file_name(&self) -> Option<Rc<str>> {
        self.file.as_ref().map(|f| Rc::clone(&f.name))
    }

    fn error(&mut self, at: &Range<usize>, message: impl Into<String>) {
        let message = located(self.file_name().as_ref(), message.into());
        self.diagnostics.push(Diagnostic::new(range(at), message));
    }

    /// Reports a diagnostic once, however often its line runs.
    fn once(&mut self, mut diagnostic: Diagnostic) {
        diagnostic.message = located(self.file_name().as_ref(), diagnostic.message);
        let key = (
            usize::from(diagnostic.range.start()),
            usize::from(diagnostic.range.end()),
            diagnostic.message.clone(),
        );
        if self.reported.insert(key) {
            self.diagnostics.push(diagnostic);
        }
    }

    /// Reports a crossed limit once and stops expanding (PPRE-3).
    fn limit(&mut self, at: &Range<usize>, message: &str) {
        if !self.stopped {
            self.stopped = true;
            self.error(at, message);
        }
    }

    /// Enters a call, define expansion, include, or loop body; false past MAX_DEPTH.
    fn deeper(&mut self, at: &Range<usize>, message: &str) -> bool {
        if self.depth >= MAX_DEPTH {
            self.limit(at, message);
            return false;
        }
        self.depth += 1;
        true
    }

    /// Counts a define expansion or include; false past MAX_EXPANSIONS.
    fn expanded(&mut self, at: &Range<usize>) -> bool {
        self.expansions += 1;
        if self.expansions > MAX_EXPANSIONS {
            self.limit(
                at,
                "defines and includes are expanded more than 100,000 times",
            );
            return false;
        }
        true
    }

    /// Counts `n` more bytes of held text; false past MAX_HELD.
    fn charge(&mut self, n: usize) -> bool {
        if self.held.saturating_add(n) > MAX_HELD {
            return false;
        }
        self.held += n;
        true
    }

    fn release(&mut self, n: usize) {
        self.held = self.held.saturating_sub(n);
    }

    /// Counts `n` more bytes copied or compared; an error past MAX_WORK.
    fn work(&mut self, n: usize) -> Result<(), Failure> {
        self.work = self.work.saturating_add(n);
        if self.work > MAX_WORK {
            return Err(Failure::Limit(WORK_LIMIT.into()));
        }
        Ok(())
    }

    /// Enters an expression level; an error past MAX_NEST.
    fn enter(&mut self) -> Result<(), Failure> {
        if self.nest >= MAX_NEST {
            return Err(Failure::Limit(NEST_LIMIT.into()));
        }
        self.nest += 1;
        Ok(())
    }

    /// Takes the `@startdef` blocks out of `lines`; the rest is the document.
    fn take_blocks(&mut self, lines: Vec<Line>) -> (Vec<Line>, bool) {
        let mut main = Vec::new();
        let mut open: Option<(String, Vec<Line>)> = None;
        let mut had = false;
        for line in lines {
            let t = line.text.trim();
            if line.comment {
                match open.as_mut() {
                    Some((_, body)) => body.push(line),
                    None => main.push(line),
                }
            } else if let Some((id, body)) = open.as_mut() {
                if t.get(.."@enddef".len())
                    .is_some_and(|p| p.eq_ignore_ascii_case("@enddef"))
                {
                    let (id, body) = (std::mem::take(id), std::mem::take(body));
                    self.blocks.insert(id, body);
                    open = None;
                } else {
                    body.push(line);
                }
            } else if let Some(id) = definition_id(t) {
                had = true;
                open = Some((id, Vec::new()));
            } else {
                main.push(line);
            }
        }
        if let Some((id, body)) = open {
            self.blocks.insert(id, body);
        }
        (main, had)
    }

    fn room(&mut self, more: usize, at: &Range<usize>) -> bool {
        if self.out.len() + more > MAX_OUTPUT {
            self.limit(at, "the expanded text is over 16 MiB");
            return false;
        }
        true
    }

    /// Outputs a source line as written.
    fn emit_verbatim(&mut self, line: &Line) {
        let text = &self.src[line.full.clone()];
        if !self.room(text.len() + 1, &line.trimmed) {
            return;
        }
        let start = self.out.len();
        self.out.push_str(text);
        if !text.ends_with('\n') {
            self.out.push('\n');
        }
        self.segments.push(Segment {
            start,
            end: self.out.len(),
            source: line.full.clone(),
            verbatim: true,
            file: None,
        });
    }

    /// After a limit stopped the expansion, or an unclosed `!if` hid the rest, outputs the
    /// document's `@end` line, which the expansion did not reach, so the stop is not also
    /// reported as a missing end.
    fn close_after_stop(&mut self, main: &[Line]) {
        if !(self.stopped || self.unclosed_if) {
            return;
        }
        let Some(end) = main.iter().rev().find(|l| {
            let t = l.text.trim_start();
            t.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("@end"))
        }) else {
            return;
        };
        if self.segments.last().is_some_and(|s| s.source == end.full) {
            return;
        }
        let start = self.out.len();
        let text = &self.src[end.full.clone()];
        self.out.push_str(text);
        if !text.ends_with('\n') {
            self.out.push('\n');
        }
        self.segments.push(Segment {
            start,
            end: self.out.len(),
            source: end.full.clone(),
            verbatim: true,
            file: None,
        });
    }

    /// Outputs a line that a directive or call produced; it maps to `at`.
    fn emit(&mut self, text: &str, at: &Range<usize>) {
        let before = self.before.take().unwrap_or_default();
        if !self.room(before.len() + text.len() + 1, at) {
            return;
        }
        let start = self.out.len();
        self.out.push_str(&before);
        self.out.push_str(text);
        self.out.push('\n');
        self.segments.push(Segment {
            start,
            end: self.out.len(),
            source: at.clone(),
            verbatim: false,
            file: self.file_name(),
        });
    }

    fn var(&self, name: &str) -> Option<Value> {
        let top = self.scopes.last()?;
        top.get(name).or_else(|| self.scopes[0].get(name)).cloned()
    }

    /// Sets a variable, charging its text to MAX_HELD; false past it.
    fn set_var(&mut self, name: &str, value: Value, global: bool) -> bool {
        let scope = if global {
            self.scopes.first()
        } else {
            self.scopes.last()
        };
        let old = scope.and_then(|s| s.get(name)).map_or(0, Value::size);
        self.release(old);
        if !self.charge(value.size()) {
            self.held += old;
            return false;
        }
        let scope = if global {
            self.scopes.first_mut()
        } else {
            self.scopes.last_mut()
        };
        if let Some(scope) = scope {
            scope.insert(name.to_owned(), value);
        }
        true
    }

    /// Evaluates call arguments, holding their text; `None` past MAX_HELD, which is reported.
    /// The caller releases the returned byte count.
    fn values(&mut self, args: &[String], at: &Range<usize>) -> Option<(Vec<Value>, usize)> {
        let mut values = Vec::with_capacity(args.len());
        let mut held = 0;
        for a in args {
            let v = self.arg(a, at);
            if !self.charge(v.size()) {
                self.release(held);
                self.limit(at, HELD_LIMIT);
                return None;
            }
            held += v.size();
            values.push(v);
        }
        Some((values, held))
    }

    /// Whether `name` is a define, a function, or a variable.
    fn defined(&self, name: &str) -> bool {
        self.defines.contains_key(name)
            || self.functions.contains_key(name)
            || self.var(name).is_some()
    }

    /// Runs `lines`. Output lines map to `origin` when given (the call that produced them), else
    /// to their own source line.
    fn exec(&mut self, lines: &[Line], origin: Option<&Range<usize>>) -> Flow {
        let mut branches: Vec<Branch> = Vec::new();
        // How many open branches are inactive, so `active` is O(1) however deep `!if`s nest.
        let mut inactive = 0usize;
        let mut i = 0;
        while i < lines.len() && !self.stopped {
            let line = &lines[i];
            let t = line.text.trim();
            let at = origin.cloned().unwrap_or_else(|| line.trimmed.clone());
            let active = inactive == 0;
            i += 1;
            if line.comment {
                if active && self.quiet == 0 {
                    self.emit_original(line, origin);
                }
                continue;
            }
            let Some(name) = directive(t) else {
                if active {
                    if t.starts_with('!') {
                        self.text_line(line, origin);
                    } else {
                        self.plain_line(line, origin, &at);
                    }
                }
                continue;
            };
            let args = t[1 + name.len()..].trim();
            match name.as_str() {
                "if" | "ifdef" | "ifndef" => {
                    let on = active
                        && match name.as_str() {
                            "if" => self.condition(args, &at),
                            "ifdef" => self.defined(args),
                            _ => !self.defined(args),
                        };
                    inactive += usize::from(!on);
                    branches.push(Branch {
                        active: on,
                        done: on || !active,
                        at: match line.foreign {
                            true => at,
                            false => line.trimmed.clone(),
                        },
                    });
                }
                "elseif" => {
                    let Some(skip) = branches.last().map(|b| b.done) else {
                        self.error(&at, "`!elseif` without `!if`");
                        continue;
                    };
                    let on = !skip && self.condition(args, &at);
                    if let Some(b) = branches.last_mut() {
                        inactive = inactive + usize::from(b.active) - usize::from(on);
                        b.active = on;
                        b.done |= on;
                    }
                }
                "else" => match branches.last_mut() {
                    Some(b) => {
                        let on = !b.done;
                        inactive = inactive + usize::from(b.active) - usize::from(on);
                        b.active = on;
                        b.done = true;
                    }
                    None => self.error(&at, "`!else` without `!if`"),
                },
                "endif" => match branches.pop() {
                    Some(b) => inactive -= usize::from(!b.active),
                    None => self.error(&at, "`!endif` without `!if`"),
                },
                "define" | "definelong" => {
                    let long = name == "definelong";
                    if long {
                        let (body, next) = collect(lines, i, &["!enddefinelong"]);
                        i = next;
                        if active {
                            let body: Vec<&str> = body.iter().map(|l| l.text.as_str()).collect();
                            self.define(args, Some(body.join("\n")), &at);
                        }
                    } else if active {
                        self.define(args, None, &at);
                    }
                }
                "undef" => {
                    if active {
                        self.defines.remove(args);
                    }
                }
                "function" | "procedure" | "unquoted" | "final" => {
                    let (kind, header) = if name == "unquoted" || name == "final" {
                        let n = args.find(|c: char| !is_ident(c)).unwrap_or(args.len());
                        (args[..n].to_ascii_lowercase(), args[n..].trim())
                    } else {
                        (name.clone(), args)
                    };
                    if kind == "function" || kind == "procedure" {
                        // `!function $f($a) !return ...` is a whole function on one line.
                        let (header, body) = match inline_return(header) {
                            Some(n) => {
                                let body = Line {
                                    text: header[n..].to_owned(),
                                    full: line.full.clone(),
                                    trimmed: line.trimmed.clone(),
                                    comment: false,
                                    foreign: line.foreign,
                                };
                                (&header[..n], vec![body])
                            }
                            None => {
                                let end = format!("!end{kind}");
                                let (body, next) = collect(lines, i, &[end.as_str()]);
                                i = next;
                                (header, body)
                            }
                        };
                        if active {
                            self.function(header, body, kind == "procedure", &at);
                        }
                    } else if active {
                        self.text_line(line, origin);
                    }
                }
                "while" => {
                    if !active {
                        continue;
                    }
                    let Some(end) = matching_end(lines, i) else {
                        self.error(&at, "`!while` without `!endwhile`");
                        i = lines.len();
                        continue;
                    };
                    let body = &lines[i..end];
                    i = end + 1;
                    if !self.deeper(&at, "`!while` loops and calls nest more than 64 deep") {
                        continue;
                    }
                    let mut flow = Flow::Next;
                    while self.condition(args, &at) && !self.stopped {
                        self.iterations += 1;
                        if self.iterations > MAX_ITERATIONS {
                            self.limit(&at, "`!while` runs more than 10,000 iterations");
                            break;
                        }
                        if let Flow::Return(v) = self.exec(body, origin) {
                            flow = Flow::Return(v);
                            break;
                        }
                    }
                    self.depth -= 1;
                    if let Flow::Return(v) = flow {
                        return Flow::Return(v);
                    }
                }
                "return" => {
                    if active {
                        if self.scopes.len() <= 1 {
                            self.error(&at, "`!return` is only read inside a function");
                        } else {
                            let v = self.value(args, &at);
                            return Flow::Return(v);
                        }
                    }
                }
                "global" => {
                    if active {
                        if let Some((n, cond, value)) = assignment(args) {
                            self.assign(n, cond, value, true, &at);
                        } else {
                            self.text_line(line, origin);
                        }
                    }
                }
                "includedef" | "include" | "includeurl" | "include_once" | "include_many"
                | "includesub" => {
                    if !active {
                        continue;
                    }
                    let id = match name.as_str() {
                        "includedef" => Some(args),
                        "include" => args.strip_prefix('!'),
                        _ => None,
                    };
                    match id {
                        Some(id) => self.include(id.trim(), &at),
                        None if name != "includesub" && self.library(args) => {}
                        None if self.include_file(&name, args, &at) => {}
                        None => self.text_line(line, origin),
                    }
                }
                _ => {
                    if active {
                        self.text_line(line, origin);
                    }
                }
            }
        }
        if !self.stopped {
            for b in branches {
                self.once(Diagnostic::new(
                    range(&b.at),
                    "unclosed `!if`: expected `!endif`",
                ));
                self.unclosed_if = true;
            }
        }
        Flow::Next
    }

    /// A `!$variable = value` line is an assignment; `!`-lines that are not are kept.
    fn text_line(&mut self, line: &Line, origin: Option<&Range<usize>>) {
        let t = line.text.trim();
        if let Some(rest) = t.strip_prefix('!')
            && let Some((name, cond, value)) = assignment(rest)
        {
            let at = origin.cloned().unwrap_or_else(|| line.trimmed.clone());
            self.assign(name, cond, value, false, &at);
            return;
        }
        // A directive sirene does not evaluate: the parser reports it.
        if self.quiet == 0 {
            match origin {
                None => self.emit_verbatim(line),
                Some(at) => self.emit(&line.text, at),
            }
        }
    }

    /// A line that is not a directive: an assignment, a procedure call, or text to expand.
    fn plain_line(&mut self, line: &Line, origin: Option<&Range<usize>>, at: &Range<usize>) {
        let t = line.text.trim();
        if let Some((name, cond, value)) = assignment(t) {
            self.assign(name, cond, value, false, at);
            return;
        }
        if self.quiet > 0 {
            return;
        }
        if t.starts_with('\'') {
            self.emit_original(line, origin);
            return;
        }
        if let Some(mut c4) = self.c4.take() {
            let done = self.c4_line(&mut c4, t, at);
            self.c4 = Some(c4);
            if done {
                return;
            }
        }
        if let Some((start, name, args, end)) = self.procedure_call(t) {
            if let Some((values, held)) = self.values(&args, at) {
                self.release(held);
                // What is before the call goes before its first line, and what is after it goes
                // after its last.
                let mut before = self.before.take().unwrap_or_default();
                before.push_str(&self.expand_text(&t[..start], at));
                let (lines, last) = match before.rsplit_once('\n') {
                    Some((lines, last)) => (Some(lines), last),
                    None => (None, before.as_str()),
                };
                for line in lines.into_iter().flat_map(|l| l.split('\n')) {
                    self.emit(line, at);
                }
                self.before = (!last.trim().is_empty()).then(|| last.to_owned());
                let from = self.out.len();
                self.call(name, values, at);
                let after = self.expand_text(&t[end..], at);
                self.append(from, &after, at);
            }
            return;
        }
        let expanded = self.expand_text(&line.text, at);
        if origin.is_none() && expanded == line.text {
            self.emit_verbatim(line);
        } else {
            for piece in expanded.split('\n') {
                self.emit(piece, at);
            }
        }
    }

    fn emit_original(&mut self, line: &Line, origin: Option<&Range<usize>>) {
        match origin {
            None => self.emit_verbatim(line),
            Some(at) => self.emit(&line.text, at),
        }
    }

    fn assign(
        &mut self,
        name: &str,
        only_unset: bool,
        value: &str,
        global: bool,
        at: &Range<usize>,
    ) {
        if only_unset && self.var(name).is_some() {
            return;
        }
        let v = if value.starts_with(['{', '[']) {
            Value::str(value)
        } else {
            let v = match self.grow(name, value, global, at) {
                Some(v) => v,
                None => self.eval(value, at),
            };
            match v {
                Ok(v) => v,
                Err(Failure::Soft(_)) => Value::str(value),
                Err(Failure::Hard(m)) => {
                    self.error(at, m);
                    return;
                }
                Err(Failure::Limit(m)) => {
                    self.limit(at, &m);
                    return;
                }
            }
        };
        if !self.set_var(name, v, global) {
            self.limit(at, HELD_LIMIT);
        }
    }

    /// `$name + a + b` assigned to the text variable `$name`: appends to its text in place, so a
    /// line that grows a variable copies what it adds, not what the variable holds. `None` when
    /// `value` is not of that form, for `eval`.
    fn grow(&mut self, name: &str, value: &str, global: bool, at: &Range<usize>) -> Option<Eval> {
        let rest = value.strip_prefix(name)?;
        if !rest.trim_start().starts_with('+') {
            return None;
        }
        let left = self.var(name)?;
        let Value::Str(old) = &left else {
            return None;
        };
        let old = Rc::clone(old);
        if let Err(e) = self.enter() {
            return Some(Err(e));
        }
        let mut p = name.len();
        let mut rights = Vec::new();
        let mut held = 0;
        let mut v = loop {
            let before = p;
            match operator(value, &mut p, 0) {
                Some(("+", prec)) => match self.binary(value, &mut p, at, prec + 1) {
                    Ok(r) => {
                        if !self.charge(r.size()) {
                            break Err(Failure::Limit(HELD_LIMIT.into()));
                        }
                        held += r.size();
                        rights.push(r);
                    }
                    Err(e) => break Err(e),
                },
                _ => {
                    p = before;
                    break Ok(left);
                }
            }
        };
        skip(value, &mut p);
        if v.is_ok() && p == value.len() {
            // The variable lets go of its text, so the append below does not copy it. Every
            // failure from here on is a limit, which stops the expansion.
            let scope = if global {
                self.scopes.first_mut()
            } else {
                self.scopes.last_mut()
            };
            if let Some(scope) = scope
                && scope
                    .get(name)
                    .is_some_and(|s| matches!(s, Value::Str(s) if Rc::ptr_eq(s, &old)))
                && let Some(taken) = scope.remove(name)
            {
                self.release(taken.size());
            }
        }
        drop(old);
        for r in rights {
            v = v.and_then(|l| {
                self.work(cost("+", &l, &r))?;
                apply("+", l, r)
            });
        }
        self.release(held);
        let v = v.and_then(|l| self.climb(value, &mut p, at, 0, l));
        self.nest -= 1;
        Some(v.and_then(|v| {
            skip(value, &mut p);
            if p < value.len() {
                return Err(Failure::Soft(format!("unexpected `{}`", &value[p..])));
            }
            Ok(v)
        }))
    }

    /// `!define NAME value`, `!define NAME(a, b) body`, and the `!definelong` form with a body.
    fn define(&mut self, header: &str, long: Option<String>, at: &Range<usize>) {
        let name_end = header
            .find(|c: char| c.is_whitespace() || c == '(')
            .unwrap_or(header.len());
        let name = &header[..name_end];
        if name.is_empty() {
            self.error(at, "expected a name after `!define`");
            return;
        }
        let rest = &header[name_end..];
        let (params, tail) = if rest.starts_with('(') {
            match parse_args(rest, 0) {
                Some((params, n)) => (Some(params), rest[n..].trim()),
                None => {
                    self.error(at, "unclosed `(` in the `!define` parameters");
                    return;
                }
            }
        } else {
            (None, rest.trim())
        };
        let body = long.unwrap_or_else(|| tail.to_owned());
        self.defines
            .insert(name.to_owned(), Define { params, body });
    }

    fn function(&mut self, header: &str, body: Vec<Line>, procedure: bool, at: &Range<usize>) {
        let name_end = header.find('(').unwrap_or(header.len());
        let name = header[..name_end].trim();
        if !name.starts_with('$') || name.len() < 2 {
            self.error(at, "expected a `$name` after `!function` or `!procedure`");
            return;
        }
        let params = if name_end < header.len() {
            let Some((args, _)) = parse_args(header, name_end) else {
                self.error(at, "unclosed `(` in the parameters");
                return;
            };
            args.iter()
                .map(|a| match a.split_once('=') {
                    Some((n, d)) => (n.trim().to_owned(), Some(d.trim().to_owned())),
                    None => (a.clone(), None),
                })
                .collect()
        } else {
            Vec::new()
        };
        self.functions.insert(
            name.to_owned(),
            Function {
                params,
                body,
                procedure,
            },
        );
    }

    /// `!includedef ID` and `!include !ID`: runs a `@startdef` block of this document.
    fn include(&mut self, id: &str, at: &Range<usize>) {
        let Some(block) = self.blocks.get(id).cloned() else {
            self.error(at, format!("no `@startdef {id}` block in this document"));
            return;
        };
        if !self.expanded(at) || !self.deeper(at, "calls nest more than 64 deep") {
            return;
        }
        self.exec(&block, Some(at));
        self.depth -= 1;
    }

    /// An `!include` of the C4-PlantUML library, whose macros are read from here on (PPRE-5). False
    /// for another file.
    fn library(&mut self, path: &str) -> bool {
        let Some(numbered) = c4lib::file(path) else {
            return false;
        };
        let src = self.src;
        let c4 = self.c4.get_or_insert_with(|| c4lib::Library::new(src));
        c4.numbered |= numbered;
        true
    }

    /// `!include FILE`, `!include_once`, `!include_many`, and `!includesub FILE!NAME`: runs the
    /// lines of a file (PPRE-6). False when it is left for the parser to report.
    fn include_file(&mut self, directive: &str, args: &str, at: &Range<usize>) -> bool {
        let args = self.expand_text(args, at);
        let place = Place::of(&args);
        // In a document that includes the C4 library, the files that cannot be read hold icons.
        let c4_document = self.c4_document || self.c4.is_some();
        let (name, part) = match (place, self.dir) {
            (Place::File(name, part), Some(_)) => (name, part.map(str::to_owned)),
            _ if c4_document => {
                self.once(Diagnostic::warning(
                    range(at),
                    format!(
                        "`!{directive} {args}` is not read; the icons of a C4 diagram are not drawn"
                    ),
                ));
                return true;
            }
            (Place::Library(name), _) => {
                self.error(at, format!("the library file `{name}` is not built in"));
                return true;
            }
            (Place::Url, Some(_)) => {
                self.error(at, "sirene reads no URLs; include a copy of the file");
                return true;
            }
            _ => return false,
        };
        let from = self.file.as_ref().and_then(|f| f.path.parent());
        let path = from.or(self.dir).unwrap_or(Path::new("")).join(name);
        let once = (include::identity(&path), part.clone());
        // `!include` takes a file once, `!include_many` each time, and `!includesub` a part of one.
        if ["include", "include_once"].contains(&directive) && self.included.contains(&once) {
            if directive == "include_once" {
                self.error(at, format!("`{name}` is included already"));
            }
            return true;
        }
        if !self.expanded(at) || !self.deeper(at, "calls nest more than 64 deep") {
            return true;
        }
        if !self.files.iter().any(|f| f.path() == path) {
            self.files.push(Included::new(path.clone()));
        }
        let result = include::read(&path)
            .map_err(|e| format!("cannot read `{name}`: {e}"))
            .and_then(|text| {
                self.work(text.len()).map_err(|_| WORK_LIMIT.to_owned())?;
                self.lines_of(&text, directive, part.as_deref())
                    .ok_or_else(|| match part.as_deref() {
                        Some(part) => format!("`{name}` has no part `{part}`"),
                        None => format!("expected `!includesub {name}!NAME`"),
                    })
            });
        match result {
            Ok(lines) => {
                if directive != "includesub" {
                    self.included.insert(once);
                }
                let file = File {
                    path,
                    name: name.into(),
                };
                let outer = self.file.replace(file);
                self.exec(&lines, Some(at));
                self.file = outer;
            }
            Err(message) if message == WORK_LIMIT => self.limit(at, WORK_LIMIT),
            Err(message) => self.error(at, message),
        }
        self.depth -= 1;
        true
    }

    /// The lines of a file's `text` that an include takes, whose `@startdef` blocks the document can
    /// include from here on.
    fn lines_of(&mut self, text: &str, directive: &str, part: Option<&str>) -> Option<Vec<Line>> {
        let (mut lines, _) = without_sprites(split(text));
        lines.iter_mut().for_each(|l| l.foreign = true);
        if directive == "includesub" {
            return include::sub(lines, part?);
        }
        let (lines, _) = self.take_blocks(lines);
        include::block(lines, part).or_else(|| self.blocks.get(part?).cloned())
    }

    /// Expands the C4 macro call that the line `t` is, and writes the legend before an `@end`
    /// line. Whether the line is done with.
    fn c4_line(&mut self, c4: &mut c4lib::Library, t: &str, at: &Range<usize>) -> bool {
        if t.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("@end")) {
            for line in c4.finish() {
                self.emit(&line, at);
            }
            return false;
        }
        if c4lib::hides_stereotypes(t) {
            return true;
        }
        let n = t.find(|c: char| !is_ident(c)).unwrap_or(t.len());
        let name = &t[..n];
        if !t[n..].starts_with('(') || !c4lib::is_macro(name) || self.defines.contains_key(name) {
            return false;
        }
        let Some((given, end)) = parse_args(t, n) else {
            self.error(at, format!("unclosed `(` in `{name}`"));
            return true;
        };
        let (names, texts): (Vec<_>, Vec<_>) = given
            .into_iter()
            .map(|a| match assignment(&a) {
                Some((name, false, value)) => (Some(name[1..].to_owned()), value.to_owned()),
                _ => (None, a),
            })
            .unzip();
        let Some((values, held)) = self.values(&texts, at) else {
            return true;
        };
        self.release(held);
        let mut args = c4lib::Args::default();
        for (name, value) in names.into_iter().zip(values) {
            match name {
                Some(name) => args.named.push((name, value.into_text())),
                None => args.positional.push(value.into_text()),
            }
        }
        let drawn = c4.call(name, &args);
        let from = self.out.len();
        for line in &drawn.lines {
            self.emit(line, at);
        }
        let rest = t[end..].trim();
        if let Some(message) = drawn.error {
            self.once(Diagnostic::new(range(at), message));
        } else if !rest.is_empty() {
            if drawn.lines.is_empty() {
                self.error(at, format!("unexpected `{rest}` after `{name}(...)`"));
            } else {
                let rest = self.expand_text(rest, at);
                self.append(from, &format!(" {rest}"), at);
            }
        }
        if let Some(message) = drawn.warning {
            self.once(Diagnostic::warning(range(at), message));
        }
        true
    }

    /// The first call of a procedure in `t`: where it starts, its name and arguments, and where it
    /// ends.
    fn procedure_call<'t>(&self, t: &'t str) -> Option<(usize, &'t str, Vec<String>, usize)> {
        let (at, name) = t.match_indices('$').find_map(|(i, _)| {
            let end = t[i + 1..].find(|c: char| !is_ident(c))? + i + 1;
            let name = &t[i..end];
            let call =
                t[end..].starts_with('(') && self.functions.get(name).is_some_and(|f| f.procedure);
            call.then_some((i, name))
        })?;
        let (args, end) = parse_args(t, at + name.len())?;
        Some((at, name, args, end))
    }

    /// Adds `text` to the last line output since the output was `from` long, or outputs it as a
    /// line when there is none.
    fn append(&mut self, from: usize, text: &str, at: &Range<usize>) {
        if self.out.len() == from {
            if self.before.is_some() || !text.trim().is_empty() {
                self.emit(text, at);
            }
        } else if !text.trim().is_empty() && self.room(text.len(), at) {
            self.out.pop();
            self.out.push_str(text);
            self.out.push('\n');
            if let Some(line) = self.segments.last_mut() {
                line.end = self.out.len();
            }
        }
    }

    /// Runs the function or procedure `name` on `args`; a function's value.
    fn call(&mut self, name: &str, args: Vec<Value>, at: &Range<usize>) -> Value {
        // A problem in the body is reported at the call, whichever file has the body.
        let file = self.file.take();
        let value = self.run(name, args, at);
        self.file = file;
        value
    }

    fn run(&mut self, name: &str, args: Vec<Value>, at: &Range<usize>) -> Value {
        let Some(f) = self.functions.get(name).cloned() else {
            return Value::empty();
        };
        if self.depth >= MAX_DEPTH {
            self.limit(at, "calls nest more than 64 deep");
            return Value::empty();
        }
        self.calls += 1;
        if self.calls > MAX_CALLS {
            self.limit(at, "functions are called more than 100,000 times");
            return Value::empty();
        }
        let mut scope = HashMap::new();
        let mut held = 0;
        for (i, (param, default)) in f.params.iter().enumerate() {
            let v = match (args.get(i), default) {
                (Some(v), _) => v.clone(),
                (None, Some(d)) => self.arg(d, at),
                (None, None) => Value::empty(),
            };
            if !self.charge(v.size()) {
                self.release(held);
                self.limit(at, HELD_LIMIT);
                return Value::empty();
            }
            held += v.size();
            if let Some(old) = scope.insert(param.clone(), v) {
                self.release(old.size());
                held -= old.size();
            }
        }
        self.depth += 1;
        self.scopes.push(scope);
        if !f.procedure {
            self.quiet += 1;
        }
        let flow = self.exec(&f.body, Some(at));
        if !f.procedure {
            self.quiet -= 1;
        }
        // The scope's parameters and locals were charged as they were set.
        if let Some(scope) = self.scopes.pop() {
            self.release(scope.values().map(Value::size).sum());
        }
        self.depth -= 1;
        match flow {
            Flow::Return(v) => v,
            Flow::Next => Value::empty(),
        }
    }

    fn condition(&mut self, text: &str, at: &Range<usize>) -> bool {
        match self.eval(text, at) {
            Ok(v) => v.truthy(),
            Err(Failure::Soft(m) | Failure::Hard(m)) => {
                self.error(at, m);
                false
            }
            Err(Failure::Limit(m)) => {
                self.limit(at, &m);
                false
            }
        }
    }

    fn value(&mut self, text: &str, at: &Range<usize>) -> Value {
        match self.eval(text, at) {
            Ok(v) => v,
            Err(Failure::Soft(_)) => Value::str(text),
            Err(Failure::Hard(m)) => {
                self.error(at, m);
                Value::empty()
            }
            Err(Failure::Limit(m)) => {
                self.limit(at, &m);
                Value::empty()
            }
        }
    }

    /// A call argument: an expression, or its text when it is not one.
    fn arg(&mut self, text: &str, at: &Range<usize>) -> Value {
        if text.is_empty() {
            return Value::empty();
        }
        self.value(text, at)
    }

    /// Replaces the defines, variables, and calls in `text`.
    fn expand_text(&mut self, text: &str, at: &Range<usize>) -> String {
        let mut out = String::with_capacity(text.len());
        let mut openers = Openers::default();
        let mut i = 0;
        let mut prev_ident = false;
        while i < text.len() && !self.stopped {
            if out.len() > MAX_OUTPUT {
                self.limit(at, "the expanded text is over 16 MiB");
                break;
            }
            let c = text[i..].chars().next().unwrap_or(' ');
            let starts =
                c == '$' || c == '%' || ((c.is_ascii_alphabetic() || c == '_') && !prev_ident);
            if !starts {
                prev_ident = is_ident(c);
                out.push(c);
                i += c.len_utf8();
                continue;
            }
            let sigil = c == '$' || c == '%';
            let body = i + usize::from(sigil);
            let n = text[body..]
                .find(|c: char| !is_ident(c))
                .unwrap_or(text.len() - body);
            let name = &text[i..body + n];
            let after = body + n;
            if n == 0 {
                prev_ident = false;
                out.push(c);
                i += 1;
                continue;
            }
            prev_ident = true;
            let call = text[after..].starts_with('(');
            // The text expanded so far is held while a call or define runs.
            let held = out.len();
            if !self.charge(held) {
                self.limit(at, HELD_LIMIT);
                break;
            }
            let ops = &mut openers;
            let replaced = match c {
                '%' => self.expand_builtin(text, name, after, at, call, ops),
                '$' => self.expand_variable(text, name, after, at, call, ops),
                _ => self.expand_define(text, name, after, at, call, ops),
            };
            self.release(held);
            match replaced {
                Some((s, end)) => {
                    out.push_str(&s);
                    i = end;
                    prev_ident = false;
                }
                None => {
                    out.push_str(name);
                    i = after;
                }
            }
        }
        out
    }

    fn expand_define(
        &mut self,
        text: &str,
        name: &str,
        after: usize,
        at: &Range<usize>,
        call: bool,
        openers: &mut Openers,
    ) -> Option<(String, usize)> {
        let define = self.defines.get(name)?.clone();
        let (body, end) = match &define.params {
            None => (define.body, after),
            Some(params) if call => {
                let (args, end) = openers.args(text, after)?;
                (substitute(&define.body, params, &args), end)
            }
            Some(_) => return None,
        };
        if !self.expanded(at) || !self.deeper(at, "calls nest more than 64 deep") {
            return Some((String::new(), end));
        }
        let expanded = self.expand_text(&body, at);
        self.depth -= 1;
        Some((expanded, end))
    }

    fn expand_variable(
        &mut self,
        text: &str,
        name: &str,
        after: usize,
        at: &Range<usize>,
        call: bool,
        openers: &mut Openers,
    ) -> Option<(String, usize)> {
        if call && self.functions.get(name).is_some_and(|f| !f.procedure) {
            let (args, end) = openers.args(text, after)?;
            let Some((values, held)) = self.values(&args, at) else {
                return Some((String::new(), end));
            };
            self.release(held);
            return Some((self.call(name, values, at).into_text(), end));
        }
        self.var(name).map(|v| (v.into_text(), after))
    }

    fn expand_builtin(
        &mut self,
        text: &str,
        name: &str,
        after: usize,
        at: &Range<usize>,
        call: bool,
        openers: &mut Openers,
    ) -> Option<(String, usize)> {
        if !call {
            return None;
        }
        let word = &name[1..];
        let (args, end) = openers.args(text, after)?;
        if ENVIRONMENT.contains(&word) {
            self.error(
                at,
                format!("`{name}` reads the environment and is not supported"),
            );
            return Some((String::new(), end));
        }
        if !BUILTINS.contains(&word) {
            self.once(Diagnostic::warning(
                range(at),
                format!("`{name}` is not supported and is kept as written"),
            ));
            return None;
        }
        let (values, held) = self.values(&args, at)?;
        if self.work(held).is_err() {
            self.release(held);
            self.limit(at, WORK_LIMIT);
            return Some((String::new(), end));
        }
        let v = self.builtin(word, &values);
        self.release(held);
        match v {
            Ok(Some(v)) => Some((v.into_text(), end)),
            Ok(None) => None,
            Err(m) => {
                self.error(at, m);
                Some((String::new(), end))
            }
        }
    }

    /// A `%` builtin that needs no environment; `None` when `word` is not one.
    fn builtin(&self, word: &str, args: &[Value]) -> Result<Option<Value>, String> {
        let text = |i: usize| args.get(i).map(Value::text).unwrap_or_default();
        let number = |i: usize| {
            args.get(i)
                .and_then(Value::int)
                .ok_or_else(|| format!("`%{word}` expects a number"))
        };
        let need = |n: usize| {
            if args.len() < n {
                Err(format!("`%{word}` expects {n} argument(s)"))
            } else {
                Ok(())
            }
        };
        Ok(Some(match word {
            "true" => Value::Int(1),
            "false" => Value::Int(0),
            // A break inside the text, not between statements: PlantUML's `\n`.
            "newline" | "n" | "breakline" => Value::str("\\n"),
            "strlen" => {
                need(1)?;
                Value::Int(i64::try_from(text(0).chars().count()).unwrap_or(i64::MAX))
            }
            "strpos" => {
                need(2)?;
                let (whole, part) = (text(0), text(1));
                let at = whole
                    .find(part.as_ref())
                    .and_then(|b| i64::try_from(whole[..b].chars().count()).ok());
                Value::Int(at.unwrap_or(-1))
            }
            "chr" => {
                need(1)?;
                // A control character would end the statement or not draw.
                let c = u32::try_from(number(0)?)
                    .ok()
                    .and_then(char::from_u32)
                    .filter(|c| !c.is_control())
                    .ok_or_else(|| format!("`{}` is not a character's code", text(0)))?;
                Value::str(c.to_string())
            }
            "ord" => {
                need(1)?;
                Value::Int(
                    text(0)
                        .chars()
                        .next()
                        .map_or(0, |c| i64::from(u32::from(c))),
                )
            }
            "mod" => {
                need(2)?;
                let m = number(0)?.checked_rem(number(1)?);
                Value::Int(m.ok_or("division by zero")?)
            }
            "dec2hex" => {
                need(1)?;
                Value::str(format!("{:x}", number(0)?))
            }
            "hex2dec" => {
                need(1)?;
                // PlantUML gives 0 for text that is not a number.
                Value::Int(i64::from_str_radix(text(0).trim(), 16).unwrap_or(0))
            }
            "boolval" => {
                need(1)?;
                Value::flag(args[0].truthy())
            }
            "upper" => {
                need(1)?;
                Value::str(text(0).to_uppercase())
            }
            "lower" => {
                need(1)?;
                Value::str(text(0).to_lowercase())
            }
            "string" => {
                need(1)?;
                Value::str(text(0))
            }
            "intval" => {
                need(1)?;
                Value::Int(number(0)?)
            }
            "not" => {
                need(1)?;
                Value::flag(!args[0].truthy())
            }
            "substr" => {
                need(2)?;
                let start = usize::try_from(number(1)?).unwrap_or(0);
                let whole = text(0);
                let chars = whole.chars().skip(start);
                Value::str(if args.len() > 2 {
                    chars
                        .take(usize::try_from(number(2)?).unwrap_or(0))
                        .collect::<String>()
                } else {
                    chars.collect()
                })
            }
            "variable_exists" => {
                need(1)?;
                Value::flag(self.var(text(0).as_ref()).is_some())
            }
            "function_exists" => {
                need(1)?;
                Value::flag(self.functions.contains_key(text(0).as_ref()))
            }
            _ => return Ok(None),
        }))
    }

    // Expressions: `||`, `&&`, `==` `!=`, `<` `>` `<=` `>=`, `+` `-`, `*` `/`, unary `!` `-`.

    // The recursive functions keep small frames, with the arithmetic in `apply` and the
    // literals in `atom`, so MAX_NEST levels fit in a small stack.

    fn eval(&mut self, text: &str, at: &Range<usize>) -> Eval {
        self.enter()?;
        let mut p = 0;
        let v = self.binary(text, &mut p, at, 0);
        self.nest -= 1;
        let v = v?;
        skip(text, &mut p);
        if p < text.len() {
            return Err(Failure::Soft(format!("unexpected `{}`", &text[p..])));
        }
        Ok(v)
    }

    /// Binary operators of precedence `min` and above, left to right (precedence climbing).
    fn binary(&mut self, s: &str, p: &mut usize, at: &Range<usize>, min: u8) -> Eval {
        let left = self.unary(s, p, at)?;
        self.climb(s, p, at, min, left)
    }

    /// The operators of precedence `min` and above after `left`.
    fn climb(&mut self, s: &str, p: &mut usize, at: &Range<usize>, min: u8, left: Value) -> Eval {
        let mut left = left;
        while let Some((op, prec)) = operator(s, p, min) {
            let n = left.size();
            if !self.charge(n) {
                return Err(Failure::Limit(HELD_LIMIT.into()));
            }
            let right = self.binary(s, p, at, prec + 1);
            self.release(n);
            let right = right?;
            self.work(cost(op, &left, &right))?;
            left = apply(op, left, right)?;
        }
        Ok(left)
    }

    fn unary(&mut self, s: &str, p: &mut usize, at: &Range<usize>) -> Eval {
        skip(s, p);
        let not = s[*p..].starts_with('!') && !s[*p..].starts_with("!=");
        if !(not || s[*p..].starts_with('-')) {
            return self.primary(s, p, at);
        }
        *p += 1;
        self.enter()?;
        let v = self.unary(s, p, at);
        self.nest -= 1;
        negate(v?, not)
    }

    fn primary(&mut self, s: &str, p: &mut usize, at: &Range<usize>) -> Eval {
        skip(s, p);
        if s[*p..].starts_with('(') {
            *p += 1;
            self.enter()?;
            let v = self.binary(s, p, at, 0);
            self.nest -= 1;
            let v = v?;
            if !eat(s, p, ")") {
                return Err(Failure::Soft("expected `)`".into()));
            }
            return Ok(v);
        }
        match atom(s, p)? {
            Atom::Value(v) => Ok(v),
            Atom::Reference(name, args) => self.reference(&s[name], args, at),
        }
    }

    /// A `$variable`, a `$function(...)` call, or a `%builtin(...)` call in an expression.
    fn reference(&mut self, name: &str, args: Option<Vec<String>>, at: &Range<usize>) -> Eval {
        if let Some(word) = name.strip_prefix('%') {
            let args = args.ok_or_else(|| Failure::Soft(format!("`{name}` needs `(...)`")))?;
            if ENVIRONMENT.contains(&word) {
                return Err(Failure::Hard(format!(
                    "`{name}` reads the environment and is not supported"
                )));
            }
            if !BUILTINS.contains(&word) {
                return Err(Failure::Hard(format!("`{name}` is not supported")));
            }
            let (values, held) = self
                .values(&args, at)
                .ok_or_else(|| Failure::Limit(HELD_LIMIT.into()))?;
            if let Err(e) = self.work(held) {
                self.release(held);
                return Err(e);
            }
            let v = self.builtin(word, &values);
            self.release(held);
            return match v {
                Ok(Some(v)) => Ok(v),
                Ok(None) => Err(Failure::Hard(format!("`{name}` is not supported"))),
                Err(m) => Err(Failure::Hard(m)),
            };
        }
        match args {
            Some(args) if self.functions.get(name).is_some_and(|f| !f.procedure) => {
                let (values, held) = self
                    .values(&args, at)
                    .ok_or_else(|| Failure::Limit(HELD_LIMIT.into()))?;
                self.release(held);
                Ok(self.call(name, values, at))
            }
            Some(_) => Err(Failure::Hard(format!("`{name}` is not a function"))),
            None => self
                .var(name)
                .ok_or_else(|| Failure::Hard(format!("`{name}` is not defined"))),
        }
    }
}

/// The binary operators and their precedence, longest first where one starts another.
const OPERATORS: [(&str, u8); 12] = [
    ("||", 1),
    ("&&", 2),
    ("==", 3),
    ("!=", 3),
    ("<=", 4),
    (">=", 4),
    ("<", 4),
    (">", 4),
    ("+", 5),
    ("-", 5),
    ("*", 6),
    ("/", 6),
];

/// Consumes the binary operator at `p` when its precedence is `min` or more.
fn operator(s: &str, p: &mut usize, min: u8) -> Option<(&'static str, u8)> {
    skip(s, p);
    let rest = s.get(*p..)?;
    let &(op, prec) = OPERATORS.iter().find(|(op, _)| rest.starts_with(op))?;
    if prec < min {
        return None;
    }
    *p += op.len();
    Some((op, prec))
}

/// `left op right`.
fn apply(op: &str, left: Value, right: Value) -> Eval {
    let overflow = || Failure::Hard("the number overflows".into());
    Ok(match op {
        "||" => Value::flag(left.truthy() || right.truthy()),
        "&&" => Value::flag(left.truthy() && right.truthy()),
        "==" | "!=" => {
            let same = match (left.int(), right.int()) {
                (Some(a), Some(b)) => a == b,
                _ => left.text() == right.text(),
            };
            Value::flag(same == (op == "=="))
        }
        "<=" | ">=" | "<" | ">" => {
            let order = match (left.int(), right.int()) {
                (Some(a), Some(b)) => a.cmp(&b),
                _ => left.text().cmp(&right.text()),
            };
            Value::flag(match op {
                "<=" => order.is_le(),
                ">=" => order.is_ge(),
                "<" => order.is_lt(),
                _ => order.is_gt(),
            })
        }
        "+" => match (left, right) {
            (Value::Int(a), Value::Int(b)) => Value::Int(a.checked_add(b).ok_or_else(overflow)?),
            (left, right) => {
                let b = right.text();
                let mut a = match left {
                    Value::Str(a) => a,
                    Value::Int(n) => Rc::new(n.to_string()),
                };
                let len = a.len().saturating_add(b.len());
                if len > MAX_OUTPUT {
                    return Err(Failure::Limit("the text is over 16 MiB".into()));
                }
                // Text no one else holds grows in place.
                match Rc::get_mut(&mut a) {
                    Some(text) => text.push_str(&b),
                    None => {
                        let mut text = String::with_capacity(len);
                        text.push_str(&a);
                        text.push_str(&b);
                        a = Rc::new(text);
                    }
                }
                Value::Str(a)
            }
        },
        "-" => Value::Int(
            number(&left)?
                .checked_sub(number(&right)?)
                .ok_or_else(overflow)?,
        ),
        "*" => Value::Int(
            number(&left)?
                .checked_mul(number(&right)?)
                .ok_or_else(overflow)?,
        ),
        _ => {
            let (a, b) = (number(&left)?, number(&right)?);
            if b == 0 {
                return Err(Failure::Hard("division by zero".into()));
            }
            Value::Int(a.checked_div(b).ok_or_else(overflow)?)
        }
    })
}

/// The bytes `left op right` copies or reads (MAX_WORK): none for numbers, what is appended when
/// `+` grows text no one else holds, else both texts.
fn cost(op: &str, left: &Value, right: &Value) -> usize {
    match (left, right) {
        (Value::Int(_), Value::Int(_)) => 0,
        (Value::Str(a), _) if op == "+" && Rc::strong_count(a) == 1 => right.size(),
        _ => left.size().saturating_add(right.size()),
    }
}

/// Unary `!v` when `not`, else `-v`.
fn negate(v: Value, not: bool) -> Eval {
    if not {
        return Ok(Value::flag(!v.truthy()));
    }
    Ok(Value::Int(number(&v)?.checked_neg().ok_or_else(|| {
        Failure::Hard("the number overflows".into())
    })?))
}

/// A literal, or a `$name` or `%name` with its arguments when it is called.
enum Atom {
    Value(Value),
    Reference(Range<usize>, Option<Vec<String>>),
}

/// The literal or reference at `p` (after whitespace).
fn atom(s: &str, p: &mut usize) -> Result<Atom, Failure> {
    let rest = &s[*p..];
    let Some(c) = rest.chars().next() else {
        return Err(Failure::Soft("expected a value".into()));
    };
    if c == '"' || c == '\'' {
        let body = &rest[1..];
        let Some(n) = body.find(c) else {
            return Err(Failure::Soft("unclosed string".into()));
        };
        *p += n + 2;
        return Ok(Atom::Value(Value::str(&body[..n])));
    }
    if c.is_ascii_digit() {
        let n = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        *p += n;
        return rest[..n]
            .parse()
            .map(|n| Atom::Value(Value::Int(n)))
            .map_err(|_| Failure::Hard("the number overflows".into()));
    }
    if c == '$' || c == '%' {
        let n = rest[1..]
            .find(|c: char| !is_ident(c))
            .unwrap_or(rest.len() - 1);
        if n == 0 {
            return Err(Failure::Soft(format!("unexpected `{c}`")));
        }
        let name = *p..*p + n + 1;
        *p += n + 1;
        let args = if s[*p..].starts_with('(') {
            let (args, end) =
                parse_args(s, *p).ok_or_else(|| Failure::Soft("unclosed `(`".into()))?;
            *p = end;
            Some(args)
        } else {
            None
        };
        return Ok(Atom::Reference(name, args));
    }
    Err(Failure::Soft(format!("unexpected `{}`", rest.trim())))
}

fn number(v: &Value) -> Result<i64, Failure> {
    v.int()
        .ok_or_else(|| Failure::Hard(format!("`{}` is not a number", v.text())))
}

fn skip(s: &str, p: &mut usize) {
    *p += s[*p..].len() - s[*p..].trim_start().len();
}

/// Consumes `op` after any whitespace.
fn eat(s: &str, p: &mut usize, op: &str) -> bool {
    skip(s, p);
    // `<` and `>` are not the start of `<=` and `>=`.
    let hit = s[*p..].starts_with(op)
        && !(op.len() == 1 && "<>".contains(op) && s[*p + 1..].starts_with('='));
    if hit {
        *p += op.len();
    }
    hit
}

/// `body` with each parameter replaced by its argument, whole words only.
fn substitute(body: &str, params: &[String], args: &[String]) -> String {
    let mut out = String::with_capacity(body.len());
    let mut i = 0;
    let mut prev_ident = false;
    while i < body.len() {
        let c = body[i..].chars().next().unwrap_or(' ');
        if !prev_ident && (is_ident(c) || c == '$') {
            let n = body[i + usize::from(c == '$')..]
                .find(|c: char| !is_ident(c))
                .unwrap_or(body.len() - i - usize::from(c == '$'));
            let end = i + usize::from(c == '$') + n;
            let word = &body[i..end];
            match params.iter().position(|p| p == word) {
                Some(k) => out.push_str(args.get(k).map_or("", String::as_str)),
                None => out.push_str(word),
            }
            prev_ident = true;
            i = end;
            continue;
        }
        prev_ident = is_ident(c);
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// The body lines from `from` up to a line starting with one of `ends`, and the index after it.
fn collect(lines: &[Line], from: usize, ends: &[&str]) -> (Vec<Line>, usize) {
    let mut i = from;
    while i < lines.len() {
        let t = lines[i].text.trim().to_ascii_lowercase();
        if !lines[i].comment && ends.iter().any(|e| t.starts_with(e)) {
            return (lines[from..i].to_vec(), i + 1);
        }
        i += 1;
    }
    (lines[from..].to_vec(), lines.len())
}

/// Where `!return` starts in a `!function` header that carries its body on the same line:
/// `$f($a) !return $a + 1`.
fn inline_return(header: &str) -> Option<usize> {
    let end = match header.find('(') {
        Some(open) => parse_args(header, open)?.1,
        None => header
            .find(|c: char| c.is_whitespace())
            .unwrap_or(header.len()),
    };
    let rest = header.get(end..)?;
    let at = end + (rest.len() - rest.trim_start().len());
    let word = header.get(at..at + "!return".len())?;
    let after = header[at + word.len()..].chars().next();
    (word.eq_ignore_ascii_case("!return") && !after.is_some_and(is_ident)).then_some(at)
}

/// The index of the `!endwhile` that closes the `!while` whose body starts at `from`.
fn matching_end(lines: &[Line], from: usize) -> Option<usize> {
    let mut depth = 1usize;
    for (i, l) in lines.iter().enumerate().skip(from) {
        if l.comment {
            continue;
        }
        match directive(l.text.trim()).as_deref() {
            Some("while") => depth += 1,
            Some("endwhile") => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand(src: &str) -> Option<Expansion> {
        super::expand(src, None)
    }

    fn text(src: &str) -> String {
        expand(src).map_or_else(|| src.to_owned(), |e| e.text)
    }

    fn lines(src: &str) -> Vec<String> {
        text(src).lines().map(str::to_owned).collect()
    }

    fn errors(src: &str) -> Vec<String> {
        expand(src)
            .map(|e| e.diagnostics.into_iter().map(|d| d.message).collect())
            .unwrap_or_default()
    }

    #[test]
    fn no_directives_is_none() {
        assert!(expand("@startuml\nA -> B\n@enduml\n").is_none());
        assert!(expand("@startuml\n' !define X\n@enduml\n").is_none());
    }

    #[test]
    fn define_replaces_whole_words() {
        let out = lines("!define N Node\nN -> N2\nN\n");
        assert_eq!(out, ["Node -> N2", "Node"]);
    }

    #[test]
    fn define_with_arguments() {
        let out = lines("!define LINK(a, b) a --> b : a b\nLINK(X, Y)\n");
        assert_eq!(out, ["X --> Y : X Y"]);
    }

    #[test]
    fn define_without_a_call_keeps_the_name() {
        assert_eq!(lines("!define M(a) a\nM + 1\n"), ["M + 1"]);
    }

    #[test]
    fn definelong_has_many_lines() {
        let out = lines("!definelong BOX(n)\nclass n\nn : x\n!enddefinelong\nBOX(A)\n");
        assert_eq!(out, ["class A", "A : x"]);
    }

    #[test]
    fn undef_removes_a_define() {
        assert_eq!(lines("!define A 1\n!undef A\nA\n"), ["A"]);
    }

    #[test]
    fn variables_and_expressions() {
        let src = "!$n = 2 + 3 * 4\n!$s = \"a\" + \"b\"\n$n $s\n$m = 7\n$m\n";
        assert_eq!(lines(src), ["14 ab", "7"]);
        assert_eq!(lines("!$a = 1\n!$a ?= 2\n!$b ?= 3\n$a $b\n"), ["1 3"]);
    }

    #[test]
    fn conditionals() {
        let src = "!$x = 2\n!if $x == 1\none\n!elseif $x == 2\ntwo\n!else\nother\n!endif\n";
        assert_eq!(lines(src), ["two"]);
        let src = "!define D\n!ifdef D\nyes\n!endif\n!ifndef D\nno\n!endif\n";
        assert_eq!(lines(src), ["yes"]);
        let src = "!if 0\n!if 1\nx\n!else\ny\n!endif\n!else\nz\n!endif\n";
        assert_eq!(lines(src), ["z"]);
    }

    #[test]
    fn while_loops() {
        let src = "!$i = 0\n!while $i < 3\nn$i\n!$i = $i + 1\n!endwhile\n";
        assert_eq!(lines(src), ["n0", "n1", "n2"]);
    }

    #[test]
    fn functions_and_procedures() {
        let src = "!function $double($x)\n!return $x * 2\n!endfunction\n\
                   !procedure $link($a, $b)\n$a -> $b : $double(2)\n!endprocedure\n\
                   $link(A, B)\nvalue $double(21)\n";
        assert_eq!(lines(src), ["A -> B : 4", "value 42"]);
    }

    /// The text around a procedure call joins the lines that the call outputs.
    #[test]
    fn text_around_a_procedure_call() {
        let src = "!$c = \"red\"\n!procedure $two($a)\nx $a\ny $a\n!endprocedure\n\
                   !procedure $none()\n!$z = 1\n!endprocedure\n\
                   !procedure $outer()\n<$two(9)>\n!endprocedure\n";
        let with = |body: &str| lines(&format!("{src}{body}\n"));
        assert_eq!(with("$two(1) {"), ["x 1", "y 1 {"]);
        assert_eq!(with("A $c $two(1) #$c"), ["A red x 1", "y 1 #red"]);
        assert_eq!(with("a\nA $none() b"), ["a", "A  b"]);
        assert_eq!(with("a\n$none()"), ["a"]);
        assert_eq!(with("a\nA $none()"), ["a", "A "]);
        assert_eq!(with("[$outer()]"), ["[<x 9", "y 9>]"]);
        // A `(` that nothing closes is text.
        assert_eq!(with("A $two(1"), ["A $two(1"]);
        let long = format!("{src}{}\n", "$two(".repeat(100_000));
        let start = cpu_time::ThreadTime::now();
        assert_eq!(lines(&long).len(), 1);
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    }

    #[test]
    fn function_defaults_and_locals() {
        let src = "!function $f($a, $b = 5)\n!$t = $a + $b\n!return $t\n!endfunction\n\
                   $f(1) $f(1, 2)\n$t\n";
        assert_eq!(lines(src), ["6 3", "$t"]);
    }

    #[test]
    fn builtins() {
        let src = "%strlen(\"abc\") %upper(\"a\") %lower(\"A\") %substr(\"hello\", 1, 3) \
                   %string(5) %intval(\"7\") %not(0) %true() %false()\n!$x = 1\n";
        assert_eq!(lines(src), ["3 A a ell 5 7 1 1 0"]);
        // A line break stays inside its statement.
        assert_eq!(
            lines("!$x = \"c\" + %newline() + \"d\"\na%newline()b%n()c%breakline()d $x\n"),
            ["a\\nb\\nc\\nd c\\nd"]
        );
        assert_eq!(
            lines(
                "!$x = 1\n%strpos(\"h\u{e9}llo\", \"l\") %strpos(\"a\", \"z\") %chr(65) %ord(\"A\") %mod(7, 4) \
                 %dec2hex(255) %hex2dec(\"fF\") %hex2dec(\"zz\") %boolval(3) %boolval(0)\n"
            ),
            ["2 -1 A 65 3 ff 255 0 1 0"]
        );
        assert_eq!(errors("%mod(1, 0)\n"), ["division by zero"]);
        assert_eq!(
            errors("%chr(10)\n%chr(-1)\n"),
            [
                "`10` is not a character's code",
                "`-1` is not a character's code"
            ]
        );
        assert_eq!(
            lines("!$x = 1\n!if %variable_exists(\"$x\")\nyes\n!endif\n"),
            ["yes"]
        );
    }

    #[test]
    fn startdef_blocks_are_included_by_name() {
        let src = "@startdef shared\nA -> B\n@enddef\n@startuml\n!includedef shared\n!include !shared\n@enduml\n";
        assert_eq!(lines(src), ["@startuml", "A -> B", "A -> B", "@enduml"]);
        assert!(errors("!includedef nope\n")[0].contains("nope"));
        let e = expand("@startdef a\nx\n@enddef\n").unwrap();
        assert!(e.only_definitions);
    }

    #[test]
    fn files_and_the_environment_stay_errors() {
        assert_eq!(lines("!include x.puml\n"), ["!include x.puml"]);
        assert_eq!(lines("!theme plain\n"), ["!theme plain"]);
        assert_eq!(
            errors("%getenv(\"HOME\")\n!x\n"),
            ["`%getenv` reads the environment and is not supported"]
        );
    }

    #[test]
    fn expression_errors_are_diagnostics() {
        assert!(errors("!if 1 / 0\n!endif\n")[0].contains("division by zero"));
        assert!(errors("!if $nope\n!endif\n")[0].contains("not defined"));
        assert!(errors("!endif\n")[0].contains("without"));
    }

    #[test]
    fn limits_stop_expansion() {
        let e = errors("!define A A\nA\n");
        assert_eq!(e, ["calls nest more than 64 deep"]);
        let e = errors("!function $f()\n!return $f()\n!endfunction\n$f()\n");
        assert_eq!(e, ["calls nest more than 64 deep"]);
        let e = errors("!while 1\n!endwhile\n");
        assert_eq!(e, ["`!while` runs more than 10,000 iterations"]);
        let nested = format!("!$a = {}1{}\n", "(".repeat(200), ")".repeat(200));
        assert_eq!(errors(&nested), [NEST_LIMIT]);
        // Up to the bound, nesting evaluates.
        let fits = format!("!$a = {}1{}\n$a\n", "(".repeat(60), ")".repeat(60));
        assert_eq!(lines(&fits), ["1"]);
    }

    /// Reviewer's input: 100 levels of `%strlen(` each wrapping 30 parentheses. Every expression
    /// level shares one budget, so it is one error and not a stack overflow.
    fn strlen_tower(levels: usize, parens: usize) -> String {
        let mut expr = String::from("1");
        for _ in 0..levels {
            expr = format!(
                "%strlen({}{expr}{})",
                "(".repeat(parens),
                ")".repeat(parens)
            );
        }
        format!("@startuml\n!$a = {expr}\nAlice -> Bob : $a\n@enduml\n")
    }

    #[test]
    fn deep_input_fits_in_a_small_stack() {
        let run = || {
            let deep = |src: &str, message: &str| {
                let e = errors(src);
                assert_eq!(e, [message], "{}", &src[..src.len().min(80)]);
            };
            deep(&strlen_tower(100, 30), NEST_LIMIT);
            deep(&strlen_tower(1000, 0), NEST_LIMIT);
            // The same in text, through the builtin call there.
            let text = strlen_tower(100, 30).replace("!$a = ", "A -> B : ");
            deep(&format!("!$x = 1\n{text}"), NEST_LIMIT);
            deep(
                &format!("!$a = {}1{}\n", "(".repeat(10_000), ")".repeat(10_000)),
                NEST_LIMIT,
            );
            deep(&format!("!$a = {}1\n", "!".repeat(10_000)), NEST_LIMIT);
            deep(&format!("!$a = {}1\n", "- ".repeat(10_000)), NEST_LIMIT);
            // Calls that each nest their own expressions share the same budget.
            let parens = format!("{}$f($n - 1){}", "(".repeat(20), ")".repeat(20));
            let recursive = format!(
                "!function $f($n)\n!if $n == 0\n!return {}1{}\n!endif\n!return {parens}\n\
                 !endfunction\n!$a = $f(60)\n",
                "(".repeat(300),
                ")".repeat(300)
            );
            deep(&recursive, NEST_LIMIT);
            // The most frames: 63 calls deep, then parentheses up to the expression bound.
            let recursive = format!(
                "!function $f($n)\n!if $n == 0\n!return {}1{}\n!endif\n!return $f($n - 1)\n\
                 !endfunction\n!$a = $f(62)\n",
                "(".repeat(300),
                ")".repeat(300)
            );
            deep(&recursive, NEST_LIMIT);
            // Each call made in an expression is an expression level too.
            let recursive = "!function $f($n)\n!return $f($n + 1)\n!endfunction\nA $f(0)\n";
            deep(recursive, NEST_LIMIT);
            let procedure = "!procedure $p()\n$p()\n!endprocedure\n$p()\n";
            deep(procedure, "calls nest more than 64 deep");
            // Procedures 63 deep, then an expression as deep as it may be.
            let procedure = format!(
                "!procedure $p($n)\n!if $n == 0\n!$a = {}\n!else\n$p($n - 1)\n!endif\n\
                 !endprocedure\n$p(62)\n",
                strlen_tower(100, 0)
                    .lines()
                    .nth(1)
                    .unwrap_or("")
                    .replace("!$a = ", "")
            );
            deep(&procedure, NEST_LIMIT);
            // Defines, includes, and loops nest within the same depth.
            let mut defines = String::from("!define D0 $g()\n");
            for i in 1..60 {
                defines.push_str(&format!("!define D{i} D{}\n", i - 1));
            }
            defines.push_str("!function $g()\n!return $g()\n!endfunction\nD59\n");
            deep(&defines, "calls nest more than 64 deep");
            let mut blocks = String::from("@startdef b0\nx\n@enddef\n");
            for i in 1..200 {
                blocks.push_str(&format!(
                    "@startdef b{i}\n!includedef b{}\n@enddef\n",
                    i - 1
                ));
            }
            blocks.push_str("!includedef b199\n");
            deep(&blocks, "calls nest more than 64 deep");
            let whiles = format!(
                "{}x\n{}",
                "!while 1\n".repeat(5_000),
                "!endwhile\n".repeat(5_000)
            );
            deep(&whiles, "`!while` loops and calls nest more than 64 deep");
        };
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(run)
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn empty_define_and_include_chains_are_bounded() {
        let limit = "defines and includes are expanded more than 100,000 times";
        let mut defs = String::from("@startuml\n!define A0\n");
        for i in 1..=40 {
            defs.push_str(&format!("!define A{i} A{} A{}\n", i - 1, i - 1));
        }
        defs.push_str("Alice -> Bob : A40\n@enduml\n");
        assert_eq!(errors(&defs), [limit]);
        let mut blocks = String::from("@startdef b0\n@enddef\n");
        for i in 1..=40 {
            blocks.push_str(&format!(
                "@startdef b{i}\n!includedef b{0}\n!includedef b{0}\n@enddef\n",
                i - 1
            ));
        }
        blocks.push_str("@startuml\n!includedef b40\n@enduml\n");
        assert_eq!(errors(&blocks), [limit]);
    }

    #[test]
    fn unclosed_calls_are_read_in_linear_time() {
        // 40,000 unclosed builtin calls on one line: each `(` is scanned once.
        let src = format!("!$x = 1\nA -> B : {}\n", "%a(".repeat(40_000));
        let start = cpu_time::ThreadTime::now();
        let e = expand(&src).unwrap();
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        assert!(e.diagnostics.is_empty(), "{:?}", e.diagnostics);
        assert!(e.text.trim_end().ends_with(&"%a(".repeat(3)));
        // A call after an unclosed one still expands; one inside a quote it opened does not.
        let src = "!function $g($a)\n!return $a + 1\n!endfunction\n\
                   $g( x $g(1) y\n$g( \" $g(1)\n";
        assert_eq!(lines(src), ["$g( x 2 y", "$g( \" $g(1)"]);
        let src = "!define D(a) [a]\nD( D(1) %strlen(\"ab\")\n";
        assert_eq!(lines(src), ["D( [1] 2"]);
    }

    #[test]
    fn nested_ifs_are_read_in_linear_time() {
        let n = 50_000;
        let src = format!("{}x\n{}", "!if 1\n".repeat(n), "!endif\n".repeat(n));
        let start = cpu_time::ThreadTime::now();
        assert_eq!(lines(&src), ["x"]);
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        // `!else` and `!elseif` inside an inactive branch stay inactive.
        let src =
            "!if 0\n!if 0\na\n!elseif 1\nb\n!else\nc\n!endif\n!else\nd\n!if 1\ne\n!endif\n!endif\n";
        assert_eq!(lines(src), ["d", "e"]);
    }

    #[test]
    fn held_text_is_bounded() {
        // A 16 MiB string, then copies of it: 64 MiB in all is the bound.
        let mut src = String::from(
            "!$s = \"xxxxxxxx\"\n!$i = 0\n!while $i < 21\n!$s = $s + $s\n!$i = $i + 1\n!endwhile\n",
        );
        for i in 1..=1000 {
            src.push_str(&format!("!$a{i} = $s\n"));
        }
        assert_eq!(errors(&src), [HELD_LIMIT]);
        // Arguments are held too.
        let args = "!$s = \"xxxxxxxx\"\n!$i = 0\n!while $i < 21\n!$s = $s + $s\n!$i = $i + 1\n\
                    !endwhile\n!function $f($a)\n!return 1\n!endfunction\n\
                    !$r = $f($s, $s, $s, $s, $s, $s, $s, $s)\n";
        assert_eq!(errors(args), [HELD_LIMIT]);
        // A call's parameters and locals are let go when it returns.
        let calls = "!$s = \"xxxxxxxx\"\n!$i = 0\n!while $i < 17\n!$s = $s + $s\n!$i = $i + 1\n\
                     !endwhile\n!function $f($a)\n!$t = $a + $a\n!return 1\n!endfunction\n\
                     !$i = 0\n!while $i < 50\n!$r = $f($s)\n!$i = $i + 1\n!endwhile\n";
        assert_eq!(errors(calls), Vec::<String>::new());
    }

    #[test]
    fn block_comments_are_not_evaluated() {
        // Only comments hold directives: nothing to preprocess.
        let src = "@startuml\n/'\n!if 0\nold stuff\n'/\nAlice -> Bob : hi\n@enduml\n";
        assert!(expand(src).is_none());
        let lowered = crate::diagram::lower(src);
        assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
        let src = "!$x = 1\n/' !define A B\n!if 0\n'/\nA $x\n/' !endif '/\n";
        assert_eq!(
            lines(src),
            ["/' !define A B", "!if 0", "'/", "A 1", "/' !endif '/"]
        );
        assert!(errors(src).is_empty());
        // A comment in a function body hides its closer.
        let src = "!function $f()\n/'\n!endfunction\n'/\n!return 2\n!endfunction\n$f()\n";
        assert_eq!(lines(src), ["2"]);
    }

    #[test]
    fn one_line_functions() {
        let src = "@startuml\n!function $double($a) !return $a + $a\nAlice -> Bob : $double(2)\n@enduml\n";
        assert_eq!(lines(src), ["@startuml", "Alice -> Bob : 4", "@enduml"]);
        let src = "!unquoted function $one() !RETURN 1\n$one()\n";
        assert_eq!(lines(src), ["1"]);
    }

    #[test]
    fn an_unclosed_if_is_an_error() {
        let src = "@startuml\n!$debug = 0\n!if $debug\nAlice -> Bob\n@enduml\n";
        let e = expand(src).unwrap();
        let messages: Vec<&str> = e.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, ["unclosed `!if`: expected `!endif`"]);
        let at = e.diagnostics[0].range;
        assert_eq!(
            &src[usize::from(at.start())..usize::from(at.end())],
            "!if $debug"
        );
        // The end line is kept, so it is not also a missing end.
        assert!(e.text.trim_end().ends_with("@enduml"), "{:?}", e.text);
        let lowered = crate::diagram::lower(src);
        assert_eq!(lowered.diagnostics.len(), 1, "{:?}", lowered.diagnostics);
        // In a function called twice, it is reported once.
        let src = "!function $f()\n!if 1\n!endfunction\n$f()\n$f()\n";
        assert_eq!(errors(src), ["unclosed `!if`: expected `!endif`"]);
    }

    #[test]
    fn unknown_builtins_in_text_are_warnings() {
        let e = expand("!$x = 1\nA -> B : %splitstr($nope) %splitstr(1)\n").unwrap();
        assert_eq!(e.text, "A -> B : %splitstr($nope) %splitstr(1)\n");
        // Reported once, and its arguments are not evaluated.
        assert_eq!(e.diagnostics.len(), 1, "{:?}", e.diagnostics);
        assert_eq!(
            e.diagnostics[0].severity,
            crate::diagnostic::Severity::Warning
        );
        assert_eq!(
            e.diagnostics[0].message,
            "`%splitstr` is not supported and is kept as written"
        );
        assert_eq!(
            errors("!$x = 1\nbuilt %date()\n"),
            ["`%date` reads the environment and is not supported"]
        );
        assert_eq!(
            errors("!$v = %splitstr($nope)\n"),
            ["`%splitstr` is not supported"]
        );
    }

    #[test]
    fn builtins_in_text_run_without_directives() {
        assert_eq!(
            lines("A -> B : %upper(\"abc\") %strlen(\"abc\")\n"),
            ["A -> B : ABC 3"]
        );
        assert_eq!(
            errors("A -> B : %foo(1)\n"),
            ["`%foo` is not supported and is kept as written"]
        );
        assert_eq!(
            errors("A -> B : %getenv(\"HOME\")\n"),
            ["`%getenv` reads the environment and is not supported"]
        );
        // Text that only looks like a call, or a call in a comment, leaves nothing to expand.
        assert!(expand("A -> B : 50%(x) % upper(1) %strlen(x\n").is_none());
        assert!(expand("/' %upper(\"a\") '/\nA -> B\n").is_none());
    }

    #[test]
    fn appends_and_reads_do_not_copy_the_variable() {
        // A 1 KiB value, then 16,000 appends of it: 16 MB in all.
        let mut src = String::from("!$k = \"x\"\n");
        src.push_str(&"!$k = $k + $k\n".repeat(10));
        src.push_str("!$s = \"\"\n");
        src.push_str(&"!$s = $s + $k\n".repeat(16_000));
        // An 8 MiB value, then 20,000 lines that read it.
        src.push_str("!$b = \"x\"\n");
        src.push_str(&"!$b = $b + $b\n".repeat(23));
        src.push_str(&"!$t = $b\n".repeat(20_000));
        src.push_str("A -> B : %strlen($s) %strlen($t)\n");
        let start = cpu_time::ThreadTime::now();
        let e = expand(&src).unwrap();
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        assert!(e.diagnostics.is_empty(), "{:?}", e.diagnostics);
        assert_eq!(e.text, "A -> B : 16384000 8388608\n");
        // Appends keep the order and the other operands' values.
        let src = "!$s = \"a\"\n!$s = $s + \"b\" + 1 + $s\n!$s = $s + 2 == \"ab1a2\"\n$s\n";
        assert_eq!(lines(src), ["1"]);
        let src = "!$s = \"a\"\n!$s = $s + $nope\n$s\n";
        assert_eq!(lines(src), ["a"]);
        assert_eq!(errors(src), ["`$nope` is not defined"]);
        // A local of the same name gets the global's text plus the operand.
        let src = "!$s = \"a\"\n!function $f()\n!$s = $s + \"b\"\n!return $s\n!endfunction\n\
                   $f() $s\n";
        assert_eq!(lines(src), ["ab a"]);
    }

    #[test]
    fn copied_text_is_bounded() {
        // An 8 MiB value copied into a new one per line passes 256 MiB on about the 30th line.
        let mut src = String::from("!$b = \"x\"\n");
        src.push_str(&"!$b = $b + $b\n".repeat(23));
        src.push_str(&"!$t = $b + \"x\"\n".repeat(1_000));
        assert_eq!(errors(&src), [WORK_LIMIT]);
        // Comparisons read both texts.
        let mut src = String::from("!$b = \"x\"\n");
        src.push_str(&"!$b = $b + $b\n".repeat(23));
        src.push_str("!$i = 0\n!while $b == $b\n!$i = $i + 1\n!endwhile\n");
        assert_eq!(errors(&src), [WORK_LIMIT]);
    }

    #[test]
    fn a_stop_keeps_the_end_line() {
        let e = expand("@startuml\n!while 1\n!endwhile\nA -> B\n@enduml\n").unwrap();
        assert_eq!(e.diagnostics.len(), 1);
        assert!(e.text.trim_end().ends_with("@enduml"), "{:?}", e.text);
        // Through the reader: no missing-end warning after the stop.
        let lowered = crate::diagram::lower("@startuml\n!while 1\n!endwhile\nA -> B\n@enduml\n");
        assert_eq!(lowered.diagnostics.len(), 1, "{:?}", lowered.diagnostics);
    }

    #[test]
    fn calls_and_text_are_bounded() {
        let fib = "!function $f($n)\n!if $n == 0\n!return 1\n!endif\n!return $f($n - 1) + $f($n - 1)\n!endfunction\nv $f(40)\n";
        assert_eq!(
            errors(fib),
            ["functions are called more than 100,000 times"]
        );
        let grow =
            "!$s = \"xxxxxxxx\"\n!$i = 0\n!while $i < 40\n!$s = $s + $s\n!$i = $i + 1\n!endwhile\n";
        // A loop that passes the bound stops there, with one error.
        assert_eq!(errors(grow), ["the text is over 16 MiB"]);
        let mut defs = format!("!define A0 {}\n", "x".repeat(1000));
        for i in 1..20 {
            defs.push_str(&format!("!define A{i} A{} A{}\n", i - 1, i - 1));
        }
        defs.push_str("A19\n");
        assert_eq!(errors(&defs), ["the expanded text is over 16 MiB"]);
    }

    #[test]
    fn top_level_return_is_an_error() {
        assert_eq!(
            errors("a\n!return 1\nb\n"),
            ["`!return` is only read inside a function"]
        );
    }

    #[test]
    fn output_is_bounded() {
        let src = "!define A xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n\
                   !$i = 0\n!while $i < 10000\nA A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A A\n!$i = $i + 1\n!endwhile\n";
        let e = expand(src).unwrap();
        assert!(e.text.len() <= MAX_OUTPUT);
    }

    #[test]
    fn positions_map_back_to_the_source() {
        let src = "@startuml\n!define N Node\nN -> B\nA -> B\n@enduml\n";
        let e = expand(src).unwrap();
        // The expanded text is `@startuml\nNode -> B\nA -> B\n@enduml\n`.
        let at = |needle: &str| {
            let start = e.text.find(needle).unwrap();
            let r = TextRange::new(
                TextSize::new(u32::try_from(start).unwrap()),
                TextSize::new(u32::try_from(start + needle.len()).unwrap()),
            );
            let m = e.to_source(r);
            &src[usize::from(m.start())..usize::from(m.end())]
        };
        // A line from a define maps to the whole source line that used it.
        assert_eq!(at("Node"), "N -> B");
        // A line the source holds keeps its exact range.
        assert_eq!(at("A -> B"), "A -> B");
        assert_eq!(at("-> B\n@end"), "-> B\n@end");
    }
}
