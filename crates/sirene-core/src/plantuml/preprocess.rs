//! The PlantUML preprocessor (PPRE-*): `!define`, `$variables`, `!if`, `!while`, `!function`,
//! `!procedure`, and the `%` builtins, evaluated before the parser reads a document. The result
//! is the expanded text plus a map from it back to the source, so a diagnostic on an expanded line
//! is reported where the user wrote the directive or call that produced it (PPRE-2).

use std::collections::HashMap;
use std::ops::Range;

use rowan::{TextRange, TextSize};

use crate::diagnostic::Diagnostic;

/// How deep calls nest (PPRE-3).
const MAX_DEPTH: usize = 64;
/// How many expressions may be evaluated inside one another.
const MAX_NEST: usize = 256;
/// How many `!while` iterations a document runs in total (PPRE-3).
const MAX_ITERATIONS: usize = 10_000;
/// The most function and procedure calls in a document.
const MAX_CALLS: usize = 100_000;
/// How long the expanded text may be (PPRE-3).
const MAX_OUTPUT: usize = 16 << 20;

/// Builtins that read the environment, which sirene does not evaluate.
const ENVIRONMENT: [&str; 5] = ["getenv", "load_json", "dirpath", "filename", "file_exists"];

/// A document after expansion.
#[derive(Debug, Clone)]
pub(crate) struct Expansion {
    /// The expanded text the parser reads.
    pub text: String,
    /// Problems the preprocessor found, in source positions.
    pub diagnostics: Vec<Diagnostic>,
    /// Whether the document held `@startdef` blocks and nothing else to draw.
    pub only_definitions: bool,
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
}

impl Expansion {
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
    Str(String),
}

impl Value {
    fn text(&self) -> String {
        match self {
            Value::Int(n) => n.to_string(),
            Value::Str(s) => s.clone(),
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
            Value::Str(s) => !(s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false")),
        }
    }

    fn flag(b: bool) -> Value {
        Value::Int(i64::from(b))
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

#[derive(Debug, Clone)]
struct Line {
    text: String,
    /// The line with its terminator.
    full: Range<usize>,
    /// The line without surrounding whitespace.
    trimmed: Range<usize>,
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
}

/// Expands the preprocessor lines of `src`; `None` when it has none.
pub(crate) fn expand(src: &str) -> Option<Expansion> {
    let lines = split(src);
    if !lines.iter().any(|l| starts_preprocessing(l.text.trim())) {
        return None;
    }
    let mut pre = Pre {
        src,
        defines: HashMap::new(),
        functions: HashMap::new(),
        scopes: vec![HashMap::new()],
        blocks: HashMap::new(),
        out: String::new(),
        segments: Vec::new(),
        diagnostics: Vec::new(),
        depth: 0,
        iterations: 0,
        calls: 0,
        quiet: 0,
        nest: 0,
        stopped: false,
    };
    let (main, had_blocks) = pre.take_blocks(lines);
    let only_definitions = had_blocks && main.iter().all(|l| l.text.trim().is_empty());
    pre.exec(&main, None);
    pre.close_after_stop(&main);
    Some(Expansion {
        text: pre.out,
        diagnostics: pre.diagnostics,
        only_definitions,
        segments: pre.segments,
    })
}

/// Whether a line starts preprocessing: a directive or a `$variable` assignment.
fn starts_preprocessing(t: &str) -> bool {
    t.starts_with('!')
        || (t.starts_with('$') && assignment(t).is_some())
        || definition_id(t).is_some()
}

fn split(src: &str) -> Vec<Line> {
    let mut at = 0;
    src.split_inclusive('\n')
        .map(|raw| {
            let text = raw.trim_end_matches(['\n', '\r']);
            let lead = text.len() - text.trim_start().len();
            let line = Line {
                text: text.to_owned(),
                full: at..at + raw.len(),
                trimmed: at + lead..at + lead + text.trim().len(),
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

/// The lowercase directive name of a trimmed line (`if` for `!if (x)`).
fn directive(t: &str) -> Option<String> {
    let rest = t.strip_prefix('!')?;
    let n = rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
    (n > 0).then(|| rest[..n].to_ascii_lowercase())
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

struct Pre<'a> {
    src: &'a str,
    defines: HashMap<String, Define>,
    functions: HashMap<String, Function>,
    /// Variable scopes: the globals, then one per call.
    scopes: Vec<HashMap<String, Value>>,
    blocks: HashMap<String, Vec<Line>>,
    out: String,
    segments: Vec<Segment>,
    diagnostics: Vec<Diagnostic>,
    depth: usize,
    iterations: usize,
    calls: usize,
    /// Above zero while a function runs: its text lines are not output.
    quiet: usize,
    /// How many expressions are being evaluated inside one another.
    nest: usize,
    stopped: bool,
}

fn range(r: &Range<usize>) -> TextRange {
    let size = |n: usize| TextSize::new(u32::try_from(n).unwrap_or(u32::MAX));
    TextRange::new(size(r.start), size(r.end.max(r.start)))
}

impl Pre<'_> {
    fn error(&mut self, at: &Range<usize>, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range(at), message));
    }

    /// Reports a crossed limit once and stops expanding (PPRE-3).
    fn limit(&mut self, at: &Range<usize>, message: &str) {
        if !self.stopped {
            self.stopped = true;
            self.error(at, message);
        }
    }

    /// Takes the `@startdef` blocks out of `lines`; the rest is the document.
    fn take_blocks(&mut self, lines: Vec<Line>) -> (Vec<Line>, bool) {
        let mut main = Vec::new();
        let mut open: Option<(String, Vec<Line>)> = None;
        let mut had = false;
        for line in lines {
            let t = line.text.trim();
            if let Some((id, body)) = open.as_mut() {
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
        });
    }

    /// After a limit stopped the expansion, outputs the document's `@end` line, which the
    /// expansion did not reach, so the stop is not also reported as a missing end.
    fn close_after_stop(&mut self, main: &[Line]) {
        if !self.stopped {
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
        });
    }

    /// Outputs a line that a directive or call produced; it maps to `at`.
    fn emit(&mut self, text: &str, at: &Range<usize>) {
        if !self.room(text.len() + 1, at) {
            return;
        }
        let start = self.out.len();
        self.out.push_str(text);
        self.out.push('\n');
        self.segments.push(Segment {
            start,
            end: self.out.len(),
            source: at.clone(),
            verbatim: false,
        });
    }

    fn var(&self, name: &str) -> Option<Value> {
        let top = self.scopes.last()?;
        top.get(name).or_else(|| self.scopes[0].get(name)).cloned()
    }

    fn set_var(&mut self, name: &str, value: Value, global: bool) {
        let i = if global { 0 } else { self.scopes.len() - 1 };
        self.scopes[i].insert(name.to_owned(), value);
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
        let mut i = 0;
        while i < lines.len() && !self.stopped {
            let line = &lines[i];
            let t = line.text.trim();
            let at = origin.cloned().unwrap_or_else(|| line.trimmed.clone());
            let active = branches.iter().all(|b| b.active);
            i += 1;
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
                    branches.push(Branch {
                        active: on,
                        done: on || !active,
                    });
                }
                "elseif" => {
                    let parent = branches.len().checked_sub(1);
                    let Some(top) = parent else {
                        self.error(&at, "`!elseif` without `!if`");
                        continue;
                    };
                    let skip = branches[top].done;
                    let on = !skip && self.condition(args, &at);
                    let b = &mut branches[top];
                    b.active = on;
                    b.done |= on;
                }
                "else" => match branches.last_mut() {
                    Some(b) => {
                        b.active = !b.done;
                        b.done = true;
                    }
                    None => self.error(&at, "`!else` without `!if`"),
                },
                "endif" => {
                    if branches.pop().is_none() {
                        self.error(&at, "`!endif` without `!if`");
                    }
                }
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
                        let end = format!("!end{kind}");
                        let (body, next) = collect(lines, i, &[end.as_str()]);
                        i = next;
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
                    while self.condition(args, &at) && !self.stopped {
                        self.iterations += 1;
                        if self.iterations > MAX_ITERATIONS {
                            self.limit(&at, "`!while` runs more than 10,000 iterations");
                            break;
                        }
                        if let Flow::Return(v) = self.exec(body, origin) {
                            return Flow::Return(v);
                        }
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
                "includedef" | "include" => {
                    if !active {
                        continue;
                    }
                    let id = if name == "include" {
                        args.strip_prefix('!')
                    } else {
                        Some(args)
                    };
                    match id {
                        Some(id) => self.include(id.trim(), &at),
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
        if let Some(rest) = t.strip_prefix('$') {
            let n = rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
            let name = &t[..=n];
            if rest[n..].starts_with('(')
                && self.functions.get(name).is_some_and(|f| f.procedure)
                && let Some((args, _)) = parse_args(t, n + 1)
            {
                let values = args.iter().map(|a| self.arg(a, at)).collect();
                self.call(name, values, at);
                return;
            }
        }
        let expanded = self.expand_text(&line.text, at, 0);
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
            Value::Str(value.to_owned())
        } else {
            match self.eval(value, at, 0) {
                Ok(v) => v,
                Err(Failure::Soft(_)) => Value::Str(value.to_owned()),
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
        self.set_var(name, v, global);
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
        if self.depth >= MAX_DEPTH {
            self.limit(at, "calls nest more than 64 deep");
            return;
        }
        self.depth += 1;
        self.exec(&block, Some(at));
        self.depth -= 1;
    }

    /// Runs the function or procedure `name` on `args`; a function's value.
    fn call(&mut self, name: &str, args: Vec<Value>, at: &Range<usize>) -> Value {
        let Some(f) = self.functions.get(name).cloned() else {
            return Value::Str(String::new());
        };
        if self.depth >= MAX_DEPTH {
            self.limit(at, "calls nest more than 64 deep");
            return Value::Str(String::new());
        }
        self.calls += 1;
        if self.calls > MAX_CALLS {
            self.limit(at, "functions are called more than 100,000 times");
            return Value::Str(String::new());
        }
        let mut scope = HashMap::new();
        for (i, (param, default)) in f.params.iter().enumerate() {
            let v = match (args.get(i), default) {
                (Some(v), _) => v.clone(),
                (None, Some(d)) => self.arg(d, at),
                (None, None) => Value::Str(String::new()),
            };
            scope.insert(param.clone(), v);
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
        self.scopes.pop();
        self.depth -= 1;
        match flow {
            Flow::Return(v) => v,
            Flow::Next => Value::Str(String::new()),
        }
    }

    fn condition(&mut self, text: &str, at: &Range<usize>) -> bool {
        match self.eval(text, at, 0) {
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
        match self.eval(text, at, 0) {
            Ok(v) => v,
            Err(Failure::Soft(_)) => Value::Str(text.to_owned()),
            Err(Failure::Hard(m)) => {
                self.error(at, m);
                Value::Str(String::new())
            }
            Err(Failure::Limit(m)) => {
                self.limit(at, &m);
                Value::Str(String::new())
            }
        }
    }

    /// A call argument: an expression, or its text when it is not one.
    fn arg(&mut self, text: &str, at: &Range<usize>) -> Value {
        if text.is_empty() {
            return Value::Str(String::new());
        }
        self.value(text, at)
    }

    /// Replaces the defines, variables, and calls in `text`.
    fn expand_text(&mut self, text: &str, at: &Range<usize>, depth: usize) -> String {
        if depth > MAX_DEPTH {
            self.limit(at, "calls nest more than 64 deep");
            return text.to_owned();
        }
        let mut out = String::with_capacity(text.len());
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
            let replaced = match c {
                '%' => self.expand_builtin(text, name, after, at, call),
                '$' => self.expand_variable(text, name, after, at, call),
                _ => self.expand_define(text, name, after, at, depth, call),
            };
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
        depth: usize,
        call: bool,
    ) -> Option<(String, usize)> {
        let define = self.defines.get(name)?.clone();
        let (body, end) = match &define.params {
            None => (define.body, after),
            Some(params) if call => {
                let (args, end) = parse_args(text, after)?;
                (substitute(&define.body, params, &args), end)
            }
            Some(_) => return None,
        };
        Some((self.expand_text(&body, at, depth + 1), end))
    }

    fn expand_variable(
        &mut self,
        text: &str,
        name: &str,
        after: usize,
        at: &Range<usize>,
        call: bool,
    ) -> Option<(String, usize)> {
        if call && self.functions.get(name).is_some_and(|f| !f.procedure) {
            let (args, end) = parse_args(text, after)?;
            let values = args.iter().map(|a| self.arg(a, at)).collect();
            return Some((self.call(name, values, at).text(), end));
        }
        self.var(name).map(|v| (v.text(), after))
    }

    fn expand_builtin(
        &mut self,
        text: &str,
        name: &str,
        after: usize,
        at: &Range<usize>,
        call: bool,
    ) -> Option<(String, usize)> {
        if !call {
            return None;
        }
        let word = &name[1..];
        let (args, end) = parse_args(text, after)?;
        if ENVIRONMENT.contains(&word) {
            self.error(
                at,
                format!("`{name}` reads the environment and is not supported"),
            );
            return Some((String::new(), end));
        }
        let values: Vec<Value> = args.iter().map(|a| self.arg(a, at)).collect();
        match self.builtin(word, &values) {
            Ok(Some(v)) => Some((v.text(), end)),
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
            "newline" => Value::Str("\n".into()),
            "strlen" => {
                need(1)?;
                Value::Int(i64::try_from(text(0).chars().count()).unwrap_or(i64::MAX))
            }
            "upper" => {
                need(1)?;
                Value::Str(text(0).to_uppercase())
            }
            "lower" => {
                need(1)?;
                Value::Str(text(0).to_lowercase())
            }
            "string" => {
                need(1)?;
                Value::Str(text(0))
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
                Value::Str(if args.len() > 2 {
                    chars
                        .take(usize::try_from(number(2)?).unwrap_or(0))
                        .collect()
                } else {
                    chars.collect()
                })
            }
            "variable_exists" => {
                need(1)?;
                Value::flag(self.var(&text(0)).is_some())
            }
            "function_exists" => {
                need(1)?;
                Value::flag(self.functions.contains_key(&text(0)))
            }
            _ => return Ok(None),
        }))
    }

    // Expressions: `||`, `&&`, `==` `!=`, `<` `>` `<=` `>=`, `+` `-`, `*` `/`, unary `!` `-`.

    fn eval(&mut self, text: &str, at: &Range<usize>, depth: usize) -> Eval {
        if self.nest >= MAX_NEST {
            return Err(Failure::Limit("expressions nest too deeply".into()));
        }
        self.nest += 1;
        let mut p = 0;
        let v = self.or(text, &mut p, at, depth);
        self.nest -= 1;
        let v = v?;
        skip(text, &mut p);
        if p < text.len() {
            return Err(Failure::Soft(format!("unexpected `{}`", &text[p..])));
        }
        Ok(v)
    }

    fn or(&mut self, s: &str, p: &mut usize, at: &Range<usize>, d: usize) -> Eval {
        let mut left = self.and(s, p, at, d)?;
        while eat(s, p, "||") {
            let right = self.and(s, p, at, d)?;
            left = Value::flag(left.truthy() || right.truthy());
        }
        Ok(left)
    }

    fn and(&mut self, s: &str, p: &mut usize, at: &Range<usize>, d: usize) -> Eval {
        let mut left = self.equality(s, p, at, d)?;
        while eat(s, p, "&&") {
            let right = self.equality(s, p, at, d)?;
            left = Value::flag(left.truthy() && right.truthy());
        }
        Ok(left)
    }

    fn equality(&mut self, s: &str, p: &mut usize, at: &Range<usize>, d: usize) -> Eval {
        let mut left = self.compare(s, p, at, d)?;
        loop {
            let equal = if eat(s, p, "==") {
                true
            } else if eat(s, p, "!=") {
                false
            } else {
                return Ok(left);
            };
            let right = self.compare(s, p, at, d)?;
            let same = match (left.int(), right.int()) {
                (Some(a), Some(b)) => a == b,
                _ => left.text() == right.text(),
            };
            left = Value::flag(same == equal);
        }
    }

    fn compare(&mut self, s: &str, p: &mut usize, at: &Range<usize>, d: usize) -> Eval {
        let mut left = self.sum(s, p, at, d)?;
        loop {
            let op = ["<=", ">=", "<", ">"].into_iter().find(|op| eat(s, p, op));
            let Some(op) = op else {
                return Ok(left);
            };
            let right = self.sum(s, p, at, d)?;
            let order = match (left.int(), right.int()) {
                (Some(a), Some(b)) => a.cmp(&b),
                _ => left.text().cmp(&right.text()),
            };
            left = Value::flag(match op {
                "<=" => order.is_le(),
                ">=" => order.is_ge(),
                "<" => order.is_lt(),
                _ => order.is_gt(),
            });
        }
    }

    fn sum(&mut self, s: &str, p: &mut usize, at: &Range<usize>, d: usize) -> Eval {
        let mut left = self.product(s, p, at, d)?;
        loop {
            let plus = if eat(s, p, "+") {
                true
            } else if eat(s, p, "-") {
                false
            } else {
                return Ok(left);
            };
            let right = self.product(s, p, at, d)?;
            left = match (&left, &right) {
                (Value::Int(a), Value::Int(b)) => {
                    let n = if plus {
                        a.checked_add(*b)
                    } else {
                        a.checked_sub(*b)
                    };
                    Value::Int(n.ok_or_else(|| Failure::Hard("the number overflows".into()))?)
                }
                _ if plus => {
                    let (a, b) = (left.text(), right.text());
                    if a.len() + b.len() > MAX_OUTPUT {
                        return Err(Failure::Limit("the text is over 16 MiB".into()));
                    }
                    Value::Str(a + &b)
                }
                _ => Value::Int(
                    number(&left)?
                        .checked_sub(number(&right)?)
                        .ok_or_else(|| Failure::Hard("the number overflows".into()))?,
                ),
            };
        }
    }

    fn product(&mut self, s: &str, p: &mut usize, at: &Range<usize>, d: usize) -> Eval {
        let mut left = self.unary(s, p, at, d)?;
        loop {
            let times = if eat(s, p, "*") {
                true
            } else if eat(s, p, "/") {
                false
            } else {
                return Ok(left);
            };
            let right = self.unary(s, p, at, d)?;
            let (a, b) = (number(&left)?, number(&right)?);
            let n = if times {
                a.checked_mul(b)
            } else if b == 0 {
                return Err(Failure::Hard("division by zero".into()));
            } else {
                a.checked_div(b)
            };
            left = Value::Int(n.ok_or_else(|| Failure::Hard("the number overflows".into()))?);
        }
    }

    fn unary(&mut self, s: &str, p: &mut usize, at: &Range<usize>, d: usize) -> Eval {
        skip(s, p);
        if d >= MAX_DEPTH {
            return Err(Failure::Limit("expressions nest more than 64 deep".into()));
        }
        if s[*p..].starts_with('!') && !s[*p..].starts_with("!=") {
            *p += 1;
            let v = self.unary(s, p, at, d + 1)?;
            return Ok(Value::flag(!v.truthy()));
        }
        if eat(s, p, "-") {
            let v = self.unary(s, p, at, d + 1)?;
            return Ok(Value::Int(
                number(&v)?
                    .checked_neg()
                    .ok_or_else(|| Failure::Hard("the number overflows".into()))?,
            ));
        }
        self.primary(s, p, at, d)
    }

    fn primary(&mut self, s: &str, p: &mut usize, at: &Range<usize>, d: usize) -> Eval {
        skip(s, p);
        if d >= MAX_DEPTH {
            return Err(Failure::Limit("expressions nest more than 64 deep".into()));
        }
        let rest = &s[*p..];
        let Some(c) = rest.chars().next() else {
            return Err(Failure::Soft("expected a value".into()));
        };
        if c == '(' {
            *p += 1;
            let v = self.or(s, p, at, d + 1)?;
            if !eat(s, p, ")") {
                return Err(Failure::Soft("expected `)`".into()));
            }
            return Ok(v);
        }
        if c == '"' || c == '\'' {
            let body = &rest[1..];
            let Some(n) = body.find(c) else {
                return Err(Failure::Soft("unclosed string".into()));
            };
            *p += n + 2;
            return Ok(Value::Str(body[..n].to_owned()));
        }
        if c.is_ascii_digit() {
            let n = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            *p += n;
            return rest[..n]
                .parse()
                .map(Value::Int)
                .map_err(|_| Failure::Hard("the number overflows".into()));
        }
        if c == '$' || c == '%' {
            let n = rest[1..]
                .find(|c: char| !is_ident(c))
                .unwrap_or(rest.len() - 1);
            if n == 0 {
                return Err(Failure::Soft(format!("unexpected `{c}`")));
            }
            let name = &rest[..=n];
            *p += n + 1;
            let args = if s[*p..].starts_with('(') {
                let (args, end) =
                    parse_args(s, *p).ok_or_else(|| Failure::Soft("unclosed `(`".into()))?;
                *p = end;
                Some(args)
            } else {
                None
            };
            return self.reference(name, args, at);
        }
        Err(Failure::Soft(format!("unexpected `{}`", rest.trim())))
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
            let values: Vec<Value> = args.iter().map(|a| self.arg(a, at)).collect();
            return match self.builtin(word, &values) {
                Ok(Some(v)) => Ok(v),
                Ok(None) => Err(Failure::Hard(format!("`{name}` is not supported"))),
                Err(m) => Err(Failure::Hard(m)),
            };
        }
        match args {
            Some(args) if self.functions.get(name).is_some_and(|f| !f.procedure) => {
                let values = args.iter().map(|a| self.arg(a, at)).collect();
                Ok(self.call(name, values, at))
            }
            Some(_) => Err(Failure::Hard(format!("`{name}` is not a function"))),
            None => self
                .var(name)
                .ok_or_else(|| Failure::Hard(format!("`{name}` is not defined"))),
        }
    }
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
        if ends.iter().any(|e| t.starts_with(e)) {
            return (lines[from..i].to_vec(), i + 1);
        }
        i += 1;
    }
    (lines[from..].to_vec(), lines.len())
}

/// The index of the `!endwhile` that closes the `!while` whose body starts at `from`.
fn matching_end(lines: &[Line], from: usize) -> Option<usize> {
    let mut depth = 1usize;
    for (i, l) in lines.iter().enumerate().skip(from) {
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
        assert_eq!(lines("!$x = 1\na%newline()b\n"), ["a", "b"]);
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
        let nested = format!("!$a = {}1{}\n", "(".repeat(100), ")".repeat(100));
        assert!(errors(&nested)[0].contains("nest"));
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
        let mut defs = String::from("!define A0 xxxxxxxx\n");
        for i in 1..30 {
            defs.push_str(&format!("!define A{i} A{} A{}\n", i - 1, i - 1));
        }
        defs.push_str("A29\n");
        assert!(errors(&defs)[0].contains("16 MiB"));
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
