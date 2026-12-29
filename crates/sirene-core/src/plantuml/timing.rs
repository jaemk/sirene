//! PlantUML timing diagrams (PTIM-*): signals, `@` moments, state changes, messages,
//! constraints, highlights, and notes, lowered to the timing model (TIMING-1).

use std::collections::HashMap;

use rowan::TextRange;

use super::creole::{find_outside, split_outside};
use super::lines::{self, Common, Cursor, Line};
use crate::diagnostic::Diagnostic;
use crate::syntax::SyntaxNode;
use crate::timing::{
    Change, Clock, Constraint, Highlight, MAX_CLOCKS, MAX_PERIODS, Message, Note, Signal,
    SignalKind, Timing, Value,
};

pub(crate) const STATEMENT: &str = "expected a signal such as `robust \"Web\" as W`, a moment \
     such as `@100`, or a change such as `W is Idle`";

const KINDS: &[(&str, SignalKind)] = &[
    ("robust", SignalKind::Robust),
    ("concise", SignalKind::Concise),
    ("rectangle", SignalKind::Rectangle),
    ("binary", SignalKind::Binary),
    ("clock", SignalKind::Clock),
    ("analog", SignalKind::Analog),
];

/// The largest moment, period, or value read; past it, float steps lose whole units.
const LIMIT: f64 = 1e15;

/// Whether the states of a signal of this kind are filled.
fn draws_color(kind: SignalKind) -> bool {
    matches!(kind, SignalKind::Concise | SignalKind::Rectangle)
}

/// `s` as a number within +-LIMIT (no `inf` or `NaN`).
fn real(s: &str) -> Option<f64> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= LIMIT)
}

/// The first word of `s`, and the text after it.
fn next_word(s: &str) -> (&str, &str) {
    let (word, rest) = s.split_at(s.find(char::is_whitespace).unwrap_or(s.len()));
    (word, rest.trim_start())
}

/// A message's or a constraint's arrow, and the text around it.
struct ArrowLine<'a> {
    left: &'a str,
    /// What is in the `[...]` of `-[#red]>`.
    style: Option<&'a str>,
    right: &'a str,
    /// `<->`, a constraint's.
    both: bool,
}

/// The first arrow of `t` before its caption, outside quotes and formulas: `->`, `-->`,
/// `-[#red]>`, or one of these after `<`.
fn find_arrow(t: &str) -> Option<ArrowLine<'_>> {
    let head = lines::caption(t).0.len();
    let mut quoted = false;
    let mut seen = 0;
    for part in split_outside(t, '>') {
        let end = lines::subslice_offset(t, part)? + part.len();
        if end >= head {
            break;
        }
        quoted ^= t[seen..end].matches('"').count() % 2 == 1;
        seen = end;
        if quoted {
            continue;
        }
        let styled = part.trim_end_matches('-').strip_suffix(']');
        let (body, style) = match styled.and_then(|b| b.rsplit_once('[')) {
            Some((body, style)) => (body, Some(style)),
            None => (part, None),
        };
        let left = body.trim_end_matches('-');
        if left.len() == body.len() {
            continue;
        }
        let start = &t[..lines::subslice_offset(t, left)? + left.len()];
        let both = start.ends_with('<');
        return Some(ArrowLine {
            left: start.strip_suffix('<').unwrap_or(start),
            style,
            right: &t[end + 1..],
            both,
        });
    }
    None
}

/// The statements PlantUML has for how the axis and the signals are laid out, which this does not
/// draw: what to call the one `line` is, if it is one.
fn undrawn(line: &Line) -> Option<&'static str> {
    let words = line.squeezed();
    let words: Vec<&str> = words.split(' ').collect();
    match words[..] {
        ["manual", "time-axis"] | ["manual", "time", "axis"] => {
            Some("`manual time-axis` is not drawn; the axis is numbered")
        }
        ["break", _, "to", _] => Some("`break` is not drawn; the axis is whole"),
        ["use", "date", "format", _, ..] => {
            Some("`use date format` is not drawn; dates are as they are written")
        }
        ["time-axis", "unit", _, ..] | ["time", "axis", "unit", _, ..] => {
            Some("the unit of the axis is not drawn; ignoring it")
        }
        [_, "ticks", "every", _] | [_, "ticks", "num", "on", "multiple", _] => {
            Some("`ticks` are not drawn; ignoring them")
        }
        [_, "is", n, "pixel" | "pixels", "height"] if n.bytes().all(|b| b.is_ascii_digit()) => {
            Some("the height of a signal is its own; ignoring `pixels height`")
        }
        _ => None,
    }
}

/// Days from 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A moment written as a date (`2019/07/02`) or a time of day (`1:15:00`), in seconds.
fn clock_time(s: &str) -> Option<f64> {
    let int = |p: &str| {
        (!p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse::<i64>().ok())
            .flatten()
    };
    if s.contains('/') {
        let p: Vec<&str> = s.split('/').collect();
        let [y, m, d] = p[..] else { return None };
        let (y, m, d) = (int(y)?, int(m)?, int(d)?);
        if !(1..=12).contains(&m) || !(1..=crate::gantt::time::days_in_month(y, m)).contains(&d) {
            return None;
        }
        return Some(days(y, m, d) as f64 * 86_400.0);
    }
    if s.contains(':') {
        let p: Vec<&str> = s.split(':').collect();
        let (h, m, sec) = match p[..] {
            [h, m] => (int(h)?, int(m)?, 0),
            [h, m, sec] => (int(h)?, int(m)?, int(sec)?),
            _ => return None,
        };
        if m > 59 || sec > 59 {
            return None;
        }
        return Some((h * 3600 + m * 60 + sec) as f64);
    }
    None
}

struct Lower {
    t: Timing,
    d: Vec<Diagnostic>,
    now: f64,
    /// Each signal's index in `t.signals`.
    ids: HashMap<String, usize>,
    /// Named moments; a later `as :name` replaces an earlier one.
    anchors: HashMap<String, f64>,
    /// Where each clock was declared.
    clocks: Vec<(usize, TextRange)>,
    /// The signal of a participant-oriented `@W` block.
    focus: Option<String>,
    /// Each signal's `has` states, by name, as indexes into its `states`.
    states: HashMap<usize, HashMap<String, usize>>,
    /// The color of each signal that has one, for its states that have none.
    fills: HashMap<usize, String>,
    /// Every drawn text, with the ranges it may be written in, for the formulas in it (PCREO-3).
    texts: Vec<(String, Vec<TextRange>)>,
}

impl Lower {
    /// Records `text`, written within `at`, to be checked for formulas.
    fn text(&mut self, text: &str, at: TextRange) {
        if text.contains('<') {
            self.texts.push((text.to_owned(), vec![at]));
        }
    }

    /// A moment: `100`, `+50`, `-5`, `:name`, `:name+5`, `clk*2`, `2019/07/02`, or `1:15:00`.
    /// Relative moments count from `base`.
    fn moment(&mut self, s: &str, base: f64, range: TextRange) -> Option<f64> {
        let at = self.moment_of(s, base, range)?;
        if at.abs() > LIMIT {
            self.d.push(Diagnostic::new(
                range,
                format!("the moment `{}` is out of range", s.trim()),
            ));
            return None;
        }
        Some(at)
    }

    fn moment_of(&mut self, s: &str, base: f64, range: TextRange) -> Option<f64> {
        let s = s.trim();
        if let Some(rest) = s.strip_prefix(':') {
            let rest = rest.trim();
            if let Some(&at) = self.anchors.get(rest) {
                return Some(at);
            }
            // `:name+5`: the offset follows the last sign, so names may hold `-`.
            if let Some(i) = rest.rfind(['+', '-'])
                && let Some(&at) = self.anchors.get(rest[..i].trim())
            {
                return self.number(&rest[i..], range).map(|o| at + o);
            }
            let name = rest.rfind(['+', '-']).map_or(rest, |i| rest[..i].trim());
            self.d.push(Diagnostic::new(
                range,
                format!("no moment is named `:{name}`"),
            ));
            return None;
        }
        if let Some((id, n)) = s.split_once('*') {
            let clock = self.signal(id.trim()).and_then(|sig| sig.clock);
            let Some(c) = clock else {
                self.d.push(Diagnostic::new(
                    range,
                    format!("`{}` is not a clock", id.trim()),
                ));
                return None;
            };
            return self.number(n, range).map(|k| c.offset + k * c.period);
        }
        if let Some(rest) = s.strip_prefix('+') {
            return self.number(rest, range).map(|o| base + o);
        }
        if let Some(at) = clock_time(s) {
            self.t.marks.push((at, s.to_owned()));
            return Some(at);
        }
        self.number(s, range)
    }

    fn number(&mut self, s: &str, range: TextRange) -> Option<f64> {
        match real(s) {
            Some(v) => Some(v),
            None => {
                self.d.push(Diagnostic::new(
                    range,
                    format!(
                        "expected a moment such as `100` or `+50`, not `{}`",
                        s.trim()
                    ),
                ));
                None
            }
        }
    }

    /// The values that the `#color` at the start of `s` gives the properties `drawn`, and the text
    /// after it.
    fn colors<'a, const N: usize>(
        &mut self,
        line: &Line,
        s: &'a str,
        drawn: [&str; N],
    ) -> ([Option<String>; N], &'a str) {
        let (styles, rest) = lines::leading_color(line, s, &mut self.d);
        let spec = s[..s.len() - rest.len()].trim_end();
        if styles.iter().any(|s| !drawn.contains(&s.property.as_str())) {
            self.d.push(Diagnostic::warning(
                line.range_of(spec),
                format!("only the {} of `{spec}` is drawn", drawn.join(" and ")),
            ));
        }
        let value = |property| {
            let style = styles.iter().rfind(|s| s.property == property);
            style.map(|s| s.value.clone())
        };
        (drawn.map(value), rest)
    }

    /// `robust "Label" as ID`, with `with period N pulse N offset N` for a clock and
    /// `between A and B` for an analog signal.
    fn declare(&mut self, line: &Line, kind: SignalKind, rest: &str) {
        let Some((id, label, mut rest)) = lines::name(rest) else {
            return self
                .d
                .push(Diagnostic::new(line.range, "expected a signal name"));
        };
        let mut s = Signal::new(id, label, kind);
        let mut clock = Clock {
            period: 0.0,
            pulse: None,
            offset: 0.0,
        };
        let mut fill = None;
        // A bad `period` or `pulse` was already reported.
        let mut bad_clock = false;
        while !rest.is_empty() {
            if let Some((_, after)) = lines::leading_stereotype(rest) {
                rest = after.trim_start();
                continue;
            }
            if rest.starts_with("<<") {
                self.d.push(Diagnostic::new(
                    line.range_of(rest),
                    lines::UNCLOSED_STEREOTYPE,
                ));
                break;
            }
            if rest.starts_with('#') && draws_color(kind) {
                ([fill], rest) = self.colors(line, rest, ["fill"]);
                continue;
            }
            let (word, after) = next_word(rest);
            let w = word.to_ascii_lowercase();
            let (value, past) = next_word(after);
            let arg = real(value);
            match (w.as_str(), arg) {
                ("with", _) => rest = after,
                ("period", Some(v)) if v > 0.0 => {
                    clock.period = v;
                    rest = past;
                }
                ("pulse", Some(v)) if v >= 0.0 => {
                    clock.pulse = Some(v);
                    rest = past;
                }
                ("period" | "pulse", _) => {
                    let what = if w == "period" {
                        "a clock's period is a number above 0"
                    } else {
                        "a clock's pulse is a number of 0 or more"
                    };
                    self.d.push(Diagnostic::new(line.range_of(word), what));
                    bad_clock = true;
                    rest = past;
                }
                ("offset", Some(v)) => {
                    clock.offset = v;
                    rest = past;
                }
                // `from LOW to HIGH` is the same.
                ("between" | "from", lo) => {
                    let (and, after) = next_word(past);
                    let (high, after) = next_word(after);
                    let joined = and.eq_ignore_ascii_case(if w == "from" { "to" } else { "and" });
                    match (lo, joined.then(|| real(high)).flatten()) {
                        (Some(lo), Some(hi)) if hi > lo => s.scale = Some((lo, hi)),
                        (Some(_), Some(_)) => self.d.push(Diagnostic::new(
                            line.range,
                            "`between LOW and HIGH` needs LOW below HIGH",
                        )),
                        _ => self.d.push(Diagnostic::new(
                            line.range,
                            "expected `between LOW and HIGH`, numbers within +-1e15",
                        )),
                    }
                    rest = after;
                }
                // `analog "Label" between 0 and 5 as ID`: PlantUML's own order.
                ("as", _) => {
                    let id = lines::unquote(value);
                    if id.is_empty() {
                        self.d.push(Diagnostic::new(
                            line.range_of(word),
                            "expected a signal id after `as`",
                        ));
                        break;
                    }
                    id.clone_into(&mut s.id);
                    rest = past;
                }
                _ => {
                    lines::leftover(line, word, &mut self.d);
                    break;
                }
            }
        }
        if kind == SignalKind::Clock {
            if clock.period > 0.0 {
                s.clock = Some(clock);
            } else if !bad_clock {
                self.d
                    .push(Diagnostic::new(line.range, "a clock needs `with period N`"));
            }
        }
        if self.ids.contains_key(&s.id) {
            self.d.push(Diagnostic::new(
                line.range,
                format!("`{}` is already declared", s.id),
            ));
            return;
        }
        let i = self.t.signals.len();
        if s.clock.is_some() {
            if self.clocks.len() >= MAX_CLOCKS {
                self.d.push(Diagnostic::new(
                    line.range,
                    format!("a timing diagram has at most {MAX_CLOCKS} clocks; leaving this out"),
                ));
                return;
            }
            self.clocks.push((i, line.range));
        }
        self.ids.insert(s.id.clone(), i);
        self.fills.extend(fill.map(|c| (i, c)));
        self.text(&s.label, line.range);
        self.t.signals.push(s);
    }

    fn signal(&self, id: &str) -> Option<&Signal> {
        self.ids.get(id).map(|&i| &self.t.signals[i])
    }

    /// The index of the signal `id`, or an error at `range`.
    fn index(&mut self, id: &str, range: TextRange) -> Option<usize> {
        let at = self.ids.get(id).copied();
        if at.is_none() {
            self.d
                .push(Diagnostic::new(range, format!("no signal is named `{id}`")));
        }
        at
    }

    /// Reports the style in an arrow's `[...]`.
    fn arrow_style(&mut self, line: &Line, arrow: &ArrowLine) {
        if let Some(style) = arrow.style {
            self.d.push(Diagnostic::warning(
                line.range_of(style),
                format!("the style `{style}` of an arrow is not drawn; ignoring it"),
            ));
        }
    }

    /// `ID is VALUE [#color] [: note]` at `at`.
    fn change(&mut self, id: &str, value: &str, at: f64, line: &Line) {
        let range = line.range;
        let (value, note) = lines::caption(value);
        let quoted = value.strip_prefix('"').and_then(|v| v.split_once('"'));
        let (value, rest) = quoted
            .unwrap_or_else(|| value.split_at(find_outside(value, "#").unwrap_or(value.len())));
        let (value, mut rest) = (value.trim(), rest.trim_start());
        let mut color = None;
        if rest.starts_with('#') {
            ([color], rest) = self.colors(line, rest, ["fill"]);
        }
        lines::leftover(line, rest, &mut self.d);
        let v = match value {
            "{hidden}" if quoted.is_none() => Value::Hidden,
            v if quoted.is_none() && v.starts_with('{') && v.ends_with('}') => Value::Undefined,
            v => Value::State(lines::text(v)),
        };
        if let Value::State(s) = &v
            && s.is_empty()
        {
            return self
                .d
                .push(Diagnostic::new(range, "expected a state after `is`"));
        }
        let Some(si) = self.index(id, range) else {
            return;
        };
        let kind = self.t.signals[si].kind;
        if kind == SignalKind::Clock {
            return self.d.push(Diagnostic::warning(
                range,
                "a clock's states follow its period; ignoring the change",
            ));
        }
        if kind == SignalKind::Analog
            && let Value::State(s) = &v
            && real(s).is_none()
        {
            return self.d.push(Diagnostic::new(
                range,
                format!("an analog signal's value is a number within +-1e15, not `{s}`"),
            ));
        }
        if kind == SignalKind::Binary
            && let Value::State(s) = &v
            && crate::timing::binary(s).is_none()
        {
            self.d.push(Diagnostic::warning(
                range,
                format!("a binary signal is `high` or `low`; drawing `{s}` as low"),
            ));
        }
        if color.is_some() && !draws_color(kind) {
            self.d.push(Diagnostic::warning(
                range,
                "only the states of concise and rectangle signals are colored; ignoring the color",
            ));
        }
        let color = color.or_else(|| self.fills.get(&si).cloned());
        // A state's name is drawn as the label of a state that has none of its own, on the kinds
        // that draw state labels.
        let shown = match &v {
            Value::State(s) if kind == SignalKind::Robust || draws_color(kind) => Some(s.clone()),
            _ => None,
        };
        self.t.signals[si].changes.push(Change {
            at,
            value: v,
            color,
            note: note.clone(),
        });
        if let Some(s) = shown {
            self.text(&s, range);
        }
        if let Some(n) = note {
            self.text(&n, range);
        }
    }

    /// `A -> B : text`, `A@100 -> B@+50 : text`; `false` without two names.
    fn message(&mut self, arrow: &ArrowLine, line: &Line) -> bool {
        let range = line.range;
        let (left, right) = (arrow.left, arrow.right);
        let (right, label) = lines::caption(right);
        let label = label.unwrap_or_default();
        let now = self.now;
        let end = |s: &str| -> (String, Option<String>) {
            match s.trim().split_once('@') {
                Some((id, at)) => (id.trim().to_owned(), Some(at.trim().to_owned())),
                None => (s.trim().to_owned(), None),
            }
        };
        let (from, from_at) = end(left);
        let (to, to_at) = end(right);
        if from.is_empty() || to.is_empty() {
            return false;
        }
        self.arrow_style(line, arrow);
        let from_at = match from_at {
            Some(s) => self.moment(&s, now, range),
            None => Some(now),
        };
        let Some(from_at) = from_at else { return true };
        let to_at = match to_at {
            Some(s) => self.moment(&s, from_at, range),
            None => Some(from_at),
        };
        let Some(to_at) = to_at else { return true };
        for id in [&from, &to] {
            if self.signal(id).is_none() {
                self.d
                    .push(Diagnostic::new(range, format!("no signal is named `{id}`")));
                return true;
            }
        }
        self.text(&label, range);
        self.t.messages.push(Message {
            from,
            from_at,
            to,
            to_at,
            label,
        });
        true
    }

    /// `A@0 <-> @50 : {50 ms}`, `@200 <-> @+150 : {150 ms}`.
    fn constraint(&mut self, arrow: &ArrowLine, line: &Line) {
        let range = line.range;
        self.arrow_style(line, arrow);
        let (left, right) = (arrow.left, arrow.right);
        let (right, label) = lines::caption(right);
        let label = label.unwrap_or_default();
        let label = label
            .strip_prefix('{')
            .and_then(|l| l.strip_suffix('}'))
            .map_or(label.clone(), |l| l.trim().to_owned());
        let Some((sig, from)) = left.trim().split_once('@') else {
            self.d
                .push(Diagnostic::new(range, "expected `@TIME <-> @TIME`"));
            return;
        };
        let Some(to) = right.trim().strip_prefix('@') else {
            self.d
                .push(Diagnostic::new(range, "expected `@TIME <-> @TIME`"));
            return;
        };
        let now = self.now;
        let Some(from) = self.moment(from, now, range) else {
            return;
        };
        let Some(to) = self.moment(to, from, range) else {
            return;
        };
        let sig = sig.trim();
        let signal = if sig.is_empty() {
            None
        } else if self.signal(sig).is_some() {
            Some(sig.to_owned())
        } else {
            self.d.push(Diagnostic::new(
                range,
                format!("no signal is named `{sig}`"),
            ));
            return;
        };
        self.text(&label, range);
        self.t.constraints.push(Constraint {
            signal,
            from,
            to,
            label,
        });
    }

    /// `highlight A to B [#color[;line:...]] [: caption]`.
    fn highlight(&mut self, line: &Line) {
        let (rest, range) = (line.after_word(), line.range);
        let (rest, label) = lines::caption(rest);
        let label = label.unwrap_or_default();
        let lower = rest.to_ascii_lowercase();
        let Some(to_at) = lower.find(" to ") else {
            return self
                .d
                .push(Diagnostic::new(range, "expected `highlight FROM to TO`"));
        };
        let from = &rest[..to_at];
        let after = rest[to_at + 4..].trim();
        let mut to = after;
        let (mut color, mut stroke) = (None, None);
        if let Some(i) = find_outside(after, "#") {
            let rest;
            ([color, stroke], rest) = self.colors(line, &after[i..], ["fill", "stroke"]);
            lines::leftover(line, rest, &mut self.d);
            to = &after[..i];
        }
        let now = self.now;
        let Some(from) = self.moment(from, now, range) else {
            return;
        };
        let Some(to) = self.moment(to, from, range) else {
            return;
        };
        self.text(&label, range);
        self.t.highlights.push(Highlight {
            from,
            to,
            color,
            stroke,
            label,
        });
    }

    /// `ID has a,b,c` or `ID has "Label" as name`.
    fn has(&mut self, id: &str, rest: &str, line: &Line) {
        let range = line.range;
        let Some(si) = self.index(id, range) else {
            return;
        };
        let sig = &mut self.t.signals[si];
        let at = self.states.entry(si).or_default();
        let mut states = Vec::new();
        for part in split_outside(rest, ',')
            .into_iter()
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            let (label, name) = match lines::keyword_split(part, "as") {
                Some((l, n)) => {
                    let (name, rest) = next_word(n);
                    lines::leftover(line, rest, &mut self.d);
                    (lines::text(lines::unquote(l)), name.to_owned())
                }
                None => {
                    let name = lines::text(lines::unquote(part));
                    (name.clone(), name)
                }
            };
            states.push((name, label));
        }
        let labels: Vec<String> = states.iter().map(|(_, l)| l.clone()).collect();
        for (name, label) in states {
            match at.get(&name) {
                Some(&i) => sig.states[i].1 = label,
                None => {
                    at.insert(name.clone(), sig.states.len());
                    sig.states.push((name, label));
                }
            }
        }
        for label in labels {
            self.text(&label, range);
        }
    }

    fn note(&mut self, line: &Line, cursor: &mut Cursor) {
        let rest = line.after_word();
        let lower = rest.to_ascii_lowercase();
        let (above, after) = if let Some(r) = lower.strip_prefix("top of") {
            (true, &rest[rest.len() - r.len()..])
        } else if let Some(r) = lower.strip_prefix("bottom of") {
            (false, &rest[rest.len() - r.len()..])
        } else {
            return self.d.push(Diagnostic::new(
                line.range,
                "expected `note top of X` or `note bottom of X`",
            ));
        };
        let after = after.trim_start();
        let (id, rest) = match after.strip_prefix('"').and_then(|r| r.split_once('"')) {
            Some(quoted) => quoted,
            None => after.split_at(lines::name_end(after)),
        };
        let (decor, rest) = lines::note_decor(line, rest, &mut self.d);
        if !decor.styles.is_empty() {
            self.d.push(Diagnostic::warning(
                line.range,
                "the color of a note is not drawn in a timing diagram; ignoring it",
            ));
        }
        let Some((text, range)) = lines::note_text(line, rest, false, cursor, &mut self.d) else {
            return;
        };
        if let Some(i) = self.index(id.trim(), line.range) {
            self.text(&text, range);
            self.t.signals[i].notes.push(Note { above, text });
        }
    }

    fn line(&mut self, line: &Line, cursor: &mut Cursor) {
        let t = line.text.as_str();
        let w = line.word();
        // `compact` before a declaration is a layout hint.
        let (t, w) = match lines::keyword(t, "compact") {
            Some(rest) if !rest.is_empty() => (rest, lines::word(rest).to_ascii_lowercase()),
            _ => (t, w),
        };
        // `Clock is Idle`, `Clock@100 is Idle`, and `Note -> B` are about a signal named like a
        // keyword.
        let after = t[w.len()..].trim_start();
        let is_name = after.starts_with(['@', '-', '<'])
            || ["is", "has"]
                .iter()
                .any(|v| lines::keyword(after, v).is_some_and(|value| !value.is_empty()));
        if let Some(&(_, kind)) = KINDS.iter().find(|(k, _)| *k == w)
            && !is_name
        {
            return self.declare(line, kind, after);
        }
        match line.squeezed().as_str() {
            "hide time-axis" | "hide time axis" => {
                self.t.hide_axis = true;
                return;
            }
            "mode compact" => return,
            _ => {}
        }
        if let Some(message) = undrawn(line) {
            return self.d.push(Diagnostic::warning(line.range, message));
        }
        let arrow = find_arrow(t);
        if let Some(arrow) = arrow.as_ref().filter(|a| a.both) {
            return self.constraint(arrow, line);
        }
        if let Some(rest) = t.strip_prefix('@') {
            // `@W` starts a participant-oriented block; `@100 as :name` is a moment.
            let first = rest.split_whitespace().next().unwrap_or("");
            if !first.contains('*') && self.signal(first).is_some() {
                self.focus = Some(first.to_owned());
                lines::leftover(line, &rest.trim_start()[first.len()..], &mut self.d);
                return;
            }
            self.focus = None;
            let (at, name) = match lines::keyword_split(rest, "as") {
                Some((at, name)) => (at, Some(name.trim())),
                None => (rest, None),
            };
            let now = self.now;
            if let Some(at) = self.moment(at, now, line.range) {
                self.now = at;
                if let Some(name) = name {
                    let name = name.strip_prefix(':').unwrap_or(name).trim_start();
                    let (name, rest) = next_word(name);
                    lines::leftover(line, rest, &mut self.d);
                    self.anchors.insert(name.to_owned(), at);
                }
            }
            return;
        }
        if w == "highlight" && !is_name {
            return self.highlight(line);
        }
        if w == "note" && !is_name {
            return self.note(line, cursor);
        }
        if let Some(arrow) = &arrow
            && self.message(arrow, line)
        {
            return;
        }
        // `ID is VALUE`, `ID has ...`, or in an `@ID` block `TIME is VALUE`.
        let Some((head, value)) = lines::keyword_split(t, "is") else {
            if let Some((id, rest)) = lines::keyword_split(t, "has") {
                return self.has(lines::unquote(id.trim()), rest, line);
            }
            return self.d.push(Diagnostic::new(line.range, STATEMENT));
        };
        let head = head.trim();
        if let Some(id) = self.focus.clone() {
            let now = self.now;
            if let Some(at) = self.moment(head, now, line.range) {
                self.now = at;
                self.change(&id, value, at, line);
            }
            return;
        }
        let (id, at) = match head.split_once('@') {
            Some((id, at)) => {
                let now = self.now;
                (id.trim(), self.moment(at, now, line.range))
            }
            None => (head, Some(self.now)),
        };
        if let Some(at) = at {
            self.change(lines::unquote(id), value, at, line);
        }
    }
}

pub(crate) fn lower(root: &SyntaxNode) -> (Timing, Vec<Diagnostic>) {
    let mut l = Lower {
        t: Timing::default(),
        d: Vec::new(),
        now: 0.0,
        ids: HashMap::new(),
        anchors: HashMap::new(),
        clocks: Vec::new(),
        focus: None,
        states: HashMap::new(),
        fills: HashMap::new(),
        texts: Vec::new(),
    };
    l.t.tags = true;
    let mut title = None;
    let mut cursor = Cursor::new(lines::read(root));
    while let Some(line) = cursor.next() {
        if !matches!(
            line.squeezed().as_str(),
            "hide time-axis" | "hide time axis"
        ) {
            match lines::common(&line, &mut cursor, &mut l.d) {
                Common::No => {}
                Common::Title(t) => {
                    title = Some(t.clone());
                    l.t.title = Some(t);
                    continue;
                }
                Common::Done | Common::Direction(_) => continue,
            }
        }
        l.line(&line, &mut cursor);
    }
    // A clock draws at most MAX_PERIODS periods (TIMING-3).
    if let Some((lo, hi)) = l.t.range() {
        for &(i, range) in &l.clocks {
            if let Some(c) = l.t.signals[i].clock
                && (hi - lo) / c.period > MAX_PERIODS
            {
                l.d.push(Diagnostic::warning(
                    range,
                    format!(
                        "the diagram spans more than {MAX_PERIODS} periods of `{}`; only the \
                         first {MAX_PERIODS} are drawn",
                        l.t.signals[i].id
                    ),
                ));
            }
        }
    }
    // The title has no range of its own, so its formulas are looked for in the whole source,
    // after the texts that have one have taken the places they are written in.
    let mut texts = std::mem::take(&mut l.texts);
    texts.extend(title.map(|t| (t, vec![root.text_range()])));
    l.d.extend(super::creole::check_texts(root, texts));
    (l.t, l.d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_times() {
        assert_eq!(clock_time("1:15:00"), Some(4500.0));
        assert_eq!(clock_time("1970/01/02"), Some(86_400.0));
        assert_eq!(days(2019, 7, 2), 18_079);
        assert_eq!(clock_time("1:75"), None);
        assert_eq!(clock_time("2019/13/01"), None);
        assert_eq!(clock_time("100"), None);
    }

    #[test]
    fn a_date_past_the_months_end_is_not_a_moment() {
        assert_eq!(clock_time("2019/02/30"), None);
        assert_eq!(clock_time("2019/02/29"), None);
        assert_eq!(clock_time("2019/04/31"), None);
        assert!(clock_time("2020/02/29").is_some());
        assert!(clock_time("2019/03/31").is_some());
        let (_, d) =
            lower_src("robust \"Web\" as WB\n@2019/02/30\nWB is Idle\n@2019/03/02\nWB is Busy");
        assert!(!d.is_empty(), "{d:?}");
    }

    fn lower_src(body: &str) -> (Timing, Vec<String>) {
        let src = format!("@startuml\n{body}\n@enduml\n");
        let (diagram, d) = super::super::parse(&src).lower();
        let crate::diagram::Diagram::Timing(t) = diagram else {
            panic!("not a timing diagram")
        };
        (t, d.into_iter().map(|d| d.message).collect())
    }

    #[test]
    fn anchors() {
        let (t, d) = lower_src(
            "concise A\n@0 as :a\n@50 as :a\n@100 as :t-1\n@:t-1-10\nA is x\n@:a+5\nA is y",
        );
        assert!(d.is_empty(), "{d:?}");
        let at: Vec<f64> = t.signals[0].changes.iter().map(|c| c.at).collect();
        // `:t-1-10` is 10 before `:t-1`, and the later `:a` wins.
        assert_eq!(at, [90.0, 55.0]);
        let (_, d) = lower_src("concise A\n@:b-5\nA is x");
        assert_eq!(d, ["no moment is named `:b`"]);
    }

    #[test]
    fn colors() {
        let (t, d) = lower_src(
            "concise A #pink\nrobust R\n@0\nA is x\nR is y\n@10\nA is \"z # 1\" #palegreen : n\n\
             highlight 0 to 10 #Gold;line:DimGrey : c",
        );
        assert!(d.is_empty(), "{d:?}");
        let a: Vec<_> = (t.signals[0].changes.iter())
            .map(|c| (c.value.clone(), c.color.as_deref(), c.note.as_deref()))
            .collect();
        let state = |s: &str| Value::State(s.into());
        assert_eq!(
            a,
            [
                (state("x"), Some("#ffc0cb"), None),
                (state("z # 1"), Some("#98fb98"), Some("n")),
            ]
        );
        let h = &t.highlights[0];
        assert_eq!(
            (h.color.as_deref(), h.stroke.as_deref()),
            (Some("#ffd700"), Some("#696969"))
        );
        let (_, d) = lower_src(
            "concise A\nrobust R\n@0\nA is x #zq\nA is x #pink;line:red\nR is y #pink\n\
             highlight 0 to 5 #pink;line.dashed",
        );
        assert_eq!(
            d,
            [
                "unknown color `#zq`; drawing the default",
                "only the fill of `#pink;line:red` is drawn",
                "only the states of concise and rectangle signals are colored; ignoring the color",
                "only the fill and stroke of `#pink;line.dashed` is drawn",
            ]
        );
    }

    #[test]
    fn arrows() {
        let (t, d) = lower_src(
            "concise A\nconcise B\n@0\nA is x : a -> b <-> c\nA --> B : to -> B\n\
             A@5 -> B@+5\nA@0 <--> @50 : {5 ms}\n@0 <-> @5\nB is \"a -> b\"\n\
             note top of A : a <-> b",
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            t.signals[0].changes[0].note.as_deref(),
            Some("a -> b <-> c")
        );
        assert_eq!(t.signals[0].notes[0].text, "a <-> b");
        assert_eq!(t.signals[1].changes[0].value, Value::State("a -> b".into()));
        assert_eq!(t.messages.len(), 2);
        assert_eq!(t.messages[0].label, "to -> B");
        let spans: Vec<_> = (t.constraints.iter())
            .map(|c| (c.signal.as_deref(), c.to, c.label.as_str()))
            .collect();
        assert_eq!(spans, [(Some("A"), 50.0, "5 ms"), (None, 5.0, "")]);
        let (t, d) = lower_src("concise A\nconcise B\n@0\nA -[#red]> B\nA@0 <-[#blue]-> @5\nA ->");
        assert_eq!(
            d,
            [
                "the style `#red` of an arrow is not drawn; ignoring it",
                "the style `#blue` of an arrow is not drawn; ignoring it",
                STATEMENT,
            ]
        );
        assert_eq!((t.messages.len(), t.constraints.len()), (1, 1));
    }

    /// Finding the arrow of a line reads it once, whatever is in it.
    #[test]
    fn long_lines_are_linear() {
        for text in [
            "-[",
            "]>",
            "->x ",
            "-",
            "\"",
            ": ",
            "\":",
            ":<math>a</math>",
        ] {
            let start = cpu_time::ThreadTime::now();
            lower_src(&format!("concise A\n@0\nA is {}", text.repeat(200_000)));
            assert!(start.elapsed().as_secs() < 10, "{text}");
        }
    }

    #[test]
    fn layout_statements_warn() {
        let (t, d) = lower_src(
            "analog \"Volts\" from 0 to 5 as V\nconcise A\nV is 100 pixels height\n\
             V ticks every 5\nV ticks num on multiple 5\nuse date format \"YY-MM\"\n\
             time axis unit \"ms\"\nbreak 110 to 150\nmanual time-axis",
        );
        assert_eq!(t.signals[0].scale, Some((0.0, 5.0)));
        assert_eq!(
            d,
            [
                "the height of a signal is its own; ignoring `pixels height`",
                "`ticks` are not drawn; ignoring them",
                "`ticks` are not drawn; ignoring them",
                "`use date format` is not drawn; dates are as they are written",
                "the unit of the axis is not drawn; ignoring it",
                "`break` is not drawn; the axis is whole",
                "`manual time-axis` is not drawn; the axis is numbered",
            ]
        );
    }

    #[test]
    fn leftover_text() {
        let (t, d) = lower_src(
            "concise A <<s t>> zq\nconcise B <<s\nbinary E\nanalog V #pink\n@0\n\
             A is \"x\" zq\nE is on\nE is active\n@A zq\n@5 as :a zq\nA has \"X\" as x zq\n\
             note top of A <<s>> $t #pink : n\nnote top of A zq : n\nnote bottom of \"A\"\n  m\n\
             end note\nhighlight 0 to 5 #pink zq",
        );
        assert_eq!(
            d,
            [
                "unexpected `zq`",
                lines::UNCLOSED_STEREOTYPE,
                "unexpected `#pink`",
                "unexpected `zq`",
                "a binary signal is `high` or `low`; drawing `active` as low",
                "unexpected `zq`",
                "unexpected `zq`",
                "unexpected `zq`",
                "the color of a note is not drawn in a timing diagram; ignoring it",
                "unexpected `zq : n`",
                "unexpected `zq`",
            ]
        );
        assert_eq!(t.signals.len(), 4);
        let notes: Vec<_> = (t.signals[0].notes.iter())
            .map(|n| (n.above, n.text.as_str()))
            .collect();
        assert_eq!(notes, [(true, "n"), (false, "m")]);
    }

    #[test]
    fn signals_named_like_keywords() {
        for name in ["Clock", "Binary", "Robust", "Note", "Highlight"] {
            let (t, d) = lower_src(&format!(
                "concise {name}\nconcise B\n@0\n{name} is On\nB is x\n@50\n{name} -> B : go\n\
                 {name}@80 is Off\n{name} has On,Off"
            ));
            assert!(d.is_empty(), "{name}: {d:?}");
            assert_eq!(t.signals.len(), 2, "{name}");
            assert_eq!(t.signals[0].changes.len(), 2, "{name}");
            assert_eq!(t.messages.len(), 1, "{name}");
        }
        // The keywords are still read.
        let (t, d) = lower_src("clock C with period 10\nbinary \"x\" as has");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(t.signals.len(), 2);
    }

    #[test]
    fn bad_clock_settings() {
        let (_, d) = lower_src("clock C with period 0");
        assert_eq!(d, ["a clock's period is a number above 0"]);
        let (t, d) = lower_src("clock C with period 4 pulse -1");
        assert_eq!(d, ["a clock's pulse is a number of 0 or more"]);
        assert!(t.signals[0].clock.is_some());
        let (_, d) = lower_src("clock C");
        assert_eq!(d, ["a clock needs `with period N`"]);
    }

    #[test]
    fn analog_ranges() {
        let (t, d) = lower_src("analog a between -1e3 and 1e3");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(t.signals[0].scale, Some((-1e3, 1e3)));
        let (_, d) = lower_src("analog a between 5 and 1");
        assert_eq!(d, ["`between LOW and HIGH` needs LOW below HIGH"]);
        let (_, d) = lower_src("analog a between -1e300 and 1");
        assert_eq!(
            d,
            ["expected `between LOW and HIGH`, numbers within +-1e15"]
        );
    }

    #[test]
    fn analog_id_after_the_range() {
        // plantuml.com/timing-diagram, "Scaling analog signal".
        let (t, d) =
            lower_src("analog \"Analog\" between 350 and 450 as A\n@0\nA is 360\n@10\nA is 440");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(t.signals[0].id, "A");
        assert_eq!(t.signals[0].label, "Analog");
        assert_eq!(t.signals[0].scale, Some((350.0, 450.0)));
        assert_eq!(t.signals[0].changes.len(), 2);
        let (t, d) =
            lower_src("analog \"VCC\" between -4.5 and 6.5 as VCC\nclock \"C\" with period 2 as C");
        assert!(d.is_empty(), "{d:?}");
        let ids: Vec<&str> = t.signals.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["VCC", "C"]);
        let (_, d) = lower_src("analog a between 1 and 2 as");
        assert_eq!(d, ["expected a signal id after `as`"]);
    }

    #[test]
    fn has_with_many_states_is_linear() {
        let states = vec!["a"; 64_000].join(",");
        let start = cpu_time::ThreadTime::now();
        let (t, d) = lower_src(&format!("concise R\nR has {states},b\n@0\nR is a"));
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(t.signals[0].states.len(), 2);
    }

    #[test]
    fn long_clocks_warn() {
        let (_, d) = lower_src("clock C with period 1\nconcise A\n@0\nA is x\n@5000\nA is y");
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(d[0].contains("more than 1000 periods of `C`"), "{d:?}");
    }

    #[test]
    fn clocks_are_capped() {
        let src: String = (0..MAX_CLOCKS + 2)
            .map(|i| format!("clock C{i} with period 1\n"))
            .collect();
        let (t, d) = lower_src(&src);
        assert_eq!(t.signals.len(), MAX_CLOCKS);
        assert_eq!(d.len(), 2, "{d:?}");
        assert!(d[0].contains("at most 100 clocks"), "{d:?}");
    }

    #[test]
    fn analog_values_trimmed() {
        let (t, d) = lower_src("analog V\n@0\nV is \" 5\"");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(t.signals[0].changes[0].value, Value::State("5".into()));
    }

    #[test]
    fn has_states_relabel_in_place() {
        let (t, d) =
            lower_src("robust W\nW has a,b\nW has \"Bee\" as b,c\nrobust X\nX has b\nY has z");
        assert_eq!(d, ["no signal is named `Y`"]);
        let s = |i: usize| -> Vec<(&str, &str)> {
            t.signals[i]
                .states
                .iter()
                .map(|(n, l)| (n.as_str(), l.as_str()))
                .collect()
        };
        assert_eq!(s(0), [("a", "a"), ("b", "Bee"), ("c", "c")]);
        assert_eq!(s(1), [("b", "b")]);
    }

    #[test]
    fn reals() {
        assert_eq!(real(" 2.5 "), Some(2.5));
        assert_eq!(real("inf"), None);
        assert_eq!(real("NaN"), None);
        assert_eq!(real("1e300"), None);
    }
}
