//! Collects a gantt chart's settings and sections, and dates its tasks (MGANTT-2, MGANTT-3).

use std::collections::{HashMap, HashSet, VecDeque};

use rowan::{TextRange, TextSize};

use super::parser::text_of;
use super::time::{self, Interval, Time};
use super::{Exclusions, Gantt, Section, Tags, Task, TodayMarker};
use crate::diagnostic::Diagnostic;
use crate::flowchart::text;
use crate::syntax::SyntaxKind::*;
use crate::syntax::{SyntaxNode, SyntaxToken};

/// When a task starts, as written.
enum Start {
    /// The end of the task before it in the source.
    Previous,
    Date(String),
    After(Vec<String>),
}

struct Raw {
    section: usize,
    name: String,
    id: Option<String>,
    tags: Tags,
    start: Start,
    end: String,
    /// The task before this one in the source.
    previous: Option<usize>,
    range: TextRange,
}

pub(crate) fn lower(root: &SyntaxNode, now: Time) -> (Gantt, Vec<Diagnostic>) {
    let (g, diagnostics, _) = lower_statements(root, now);
    (g, diagnostics)
}

/// Lowers `root`, with the statement of each task in order.
pub(crate) fn lower_statements(
    root: &SyntaxNode,
    now: Time,
) -> (Gantt, Vec<Diagnostic>, Vec<SyntaxNode>) {
    let mut statements = Vec::new();
    let mut task_stmts = Vec::new();
    let mut g = Gantt {
        now,
        ..Gantt::default()
    };
    let mut diagnostics = Vec::new();
    let mut title = None;
    for el in root.children_with_tokens() {
        let Some(tok) = el.as_token() else { continue };
        match tok.kind() {
            FRONTMATTER => {
                title = text::frontmatter_title(tok.text());
                for (k, v) in frontmatter_config(tok.text()) {
                    apply_config(&mut g, &k, &v, tok, &mut diagnostics);
                }
            }
            DIRECTIVE => {
                for (k, v) in directive_config(tok.text()) {
                    apply_config(&mut g, &k, &v, tok, &mut diagnostics);
                }
            }
            _ => {}
        }
    }
    let mut raws: Vec<Raw> = Vec::new();
    let mut clicks = Vec::new();
    for stmt in root.children() {
        match stmt.kind() {
            TITLE_STMT => title = text_of(&stmt, TEXT).filter(|s| !s.is_empty()),
            SECTION_STMT => g.sections.push(Section {
                name: text_of(&stmt, TEXT).filter(|s| !s.is_empty()),
                tasks: Vec::new(),
            }),
            SETTING_STMT => setting(&mut g, &stmt, &mut diagnostics),
            CLICK_STMT => clicks.push(stmt),
            TASK_STMT => {
                if g.sections.is_empty() {
                    g.sections.push(Section::default());
                }
                let previous = raws.len().checked_sub(1);
                if let Some(raw) = task(&stmt, g.sections.len() - 1, previous, &mut diagnostics) {
                    raws.push(raw);
                    task_stmts.push(stmt.clone());
                }
            }
            ACC_TITLE_STMT => g.acc_title = text_of(&stmt, ACC_TEXT),
            ACC_DESCR_STMT => g.acc_descr = text_of(&stmt, ACC_TEXT),
            _ => {}
        }
    }
    g.title = title;
    unknown_days(&g, root, &mut diagnostics);
    let links = links(&clicks, &raws, &mut diagnostics);
    let dated = date_tasks(&g, &raws, &mut diagnostics);
    for ((raw, dates), stmt) in raws.into_iter().zip(dated).zip(task_stmts) {
        if let Some((start, end, drawn_end)) = dates {
            statements.push(stmt);
            g.sections[raw.section].tasks.push(Task {
                name: raw.name,
                link: raw.id.as_ref().and_then(|id| links.get(id).cloned()),
                id: raw.id,
                tags: raw.tags,
                start,
                end,
                drawn_end,
                colors: None,
            });
        }
    }
    (g, diagnostics, statements)
}

/// A `click` line (MGANTT-8).
#[derive(Debug, Default, PartialEq)]
pub(super) struct ClickLine {
    pub ids: Vec<String>,
    url: Option<String>,
    callback: bool,
}

/// Reads `click ID,ID href "URL"` and `click ID call FN(ARGS)`, which may be on one line in either
/// order.
pub(super) fn click(stmt: &SyntaxNode) -> Option<ClickLine> {
    let text = text_of(stmt, TEXT)?;
    let (ids, mut rest) = text.split_once(char::is_whitespace)?;
    let mut out = ClickLine {
        ids: ids.split(',').map(str::to_owned).collect(),
        ..ClickLine::default()
    };
    loop {
        rest = rest.trim_start();
        if rest.is_empty() || rest.starts_with("%%") {
            break;
        }
        let (word, after) = rest.split_at_checked(4)?;
        let after_space = after.trim_start();
        if word.eq_ignore_ascii_case("href") {
            let (url, tail) = after_space.strip_prefix('"')?.split_once('"')?;
            out.url = Some(url.to_owned());
            rest = tail;
        } else if word.eq_ignore_ascii_case("call") && after_space.len() < after.len() {
            let end = after_space
                .find(|c: char| c == '(' || c.is_whitespace())
                .unwrap_or(after_space.len());
            let tail = &after_space[end..];
            rest = match tail.strip_prefix('(') {
                Some(args) => args.split_once(')')?.1,
                None => tail,
            };
            out.callback = true;
        } else {
            return None;
        }
    }
    (out.url.is_some() || out.callback).then_some(out)
}

/// The URL each task id links to (MGANTT-8).
fn links(
    clicks: &[SyntaxNode],
    raws: &[Raw],
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if clicks.is_empty() {
        return out;
    }
    let known: HashSet<&str> = raws.iter().filter_map(|r| r.id.as_deref()).collect();
    for stmt in clicks {
        let mut warn = |message: String| {
            diagnostics.push(Diagnostic::warning(stmt.text_range(), message));
        };
        let Some(line) = click(stmt) else {
            warn("expected `href \"URL\"` after `click ID`; ignoring it".to_owned());
            continue;
        };
        if line.callback {
            warn("callbacks are not supported in gantt charts; ignoring it".to_owned());
        }
        for id in line.ids.iter().filter(|id| !known.contains(id.as_str())) {
            warn(format!("`click` refers to unknown task `{id}`"));
        }
        if let Some(url) = line.url {
            if let Some(message) = crate::scene::url_problem(&url) {
                warn(message);
            }
            out.extend(line.ids.into_iter().map(|id| (id, url.clone())));
        }
    }
    out
}

/// The `key: value` lines under `config:` `gantt:` in a frontmatter block (MGANTT-2).
fn frontmatter_config(block: &str) -> Vec<(String, String)> {
    text::frontmatter_config(block, "gantt")
}

/// The `key: value` pairs of the `gantt` object in an `%%{init: ...}%%` directive (MGANTT-2).
fn directive_config(directive: &str) -> Vec<(String, String)> {
    use crate::directive::Part::Key;

    let mut entries = Vec::new();
    crate::directive::read(directive, |path, value, _| {
        if let [Key(init), Key(section), Key(key)] = path
            && crate::directive::is_init(init)
            && section == "gantt"
        {
            entries.push((key.to_string(), value.to_owned()));
        }
    })
    .map_or_else(Vec::new, |()| entries)
}

fn apply_config(
    g: &mut Gantt,
    key: &str,
    value: &str,
    tok: &SyntaxToken,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match key {
        "dateFormat" | "axisFormat" => {
            let target = if key == "dateFormat" {
                &mut g.date_format
            } else {
                &mut g.axis_format
            };
            if let Err(message) = set_format(target, value) {
                diagnostics.push(Diagnostic::new(tok.text_range(), message));
            }
        }
        "tickInterval" => match Interval::parse(value) {
            Some(i) => g.tick_interval = Some(i),
            None => diagnostics.push(Diagnostic::new(tok.text_range(), bad_interval(value))),
        },
        "topAxis" => g.top_axis = value == "true",
        "displayMode" => g.compact = value == "compact",
        "weekday" => match time::weekday_of(value) {
            Some(d) => g.weekday = d,
            None => diagnostics.push(Diagnostic::new(tok.text_range(), bad_weekday(value))),
        },
        _ => {}
    }
}

fn bad_interval(v: &str) -> String {
    format!(
        "`{}` is not an interval; expected a number and a unit, such as `1day` or `2week`",
        v.escape_debug()
    )
}

fn bad_weekday(v: &str) -> String {
    format!(
        "`{}` is not a weekday; expected one such as `monday`",
        v.escape_debug()
    )
}

fn set_format(target: &mut String, value: &str) -> Result<(), String> {
    if value.chars().any(char::is_control) {
        return Err(format!(
            "`{}` contains a control character",
            value.escape_debug()
        ));
    }
    *target = value.to_owned();
    Ok(())
}

/// Adds the words of one more `excludes` or `includes` line, each once.
fn merge(list: &mut Vec<String>, more: Vec<String>) {
    let mut seen: HashSet<String> = list.iter().cloned().collect();
    list.extend(more.into_iter().filter(|w| seen.insert(w.clone())));
}

/// Warns about each word of the `excludes` and `includes` lines that names no day. Read after every
/// setting, as `dateFormat` may be below them.
fn unknown_days(g: &Gantt, root: &SyntaxNode, diagnostics: &mut Vec<Diagnostic>) {
    for stmt in root.children().filter(|n| n.kind() == SETTING_STMT) {
        let excludes = match text_of(&stmt, SETTING_KW) {
            Some(kw) if kw.eq_ignore_ascii_case("excludes") => true,
            Some(kw) if kw.eq_ignore_ascii_case("includes") => false,
            _ => continue,
        };
        let mut tokens = stmt.children_with_tokens().filter_map(|e| e.into_token());
        let Some(tok) = tokens.find(|t| t.kind() == TEXT) else {
            continue;
        };
        let text = tok.text();
        let list = text.split_once("%%").map_or(text, |(list, _)| list);
        let mut at = 0;
        for word in list.split(|c: char| c.is_whitespace() || c == ',') {
            let start = at;
            // Every separator but some spaces is one byte.
            at += word.len();
            at += list[at..].chars().next().map_or(0, char::len_utf8);
            let lower = word.to_lowercase();
            let weekday = lower == "weekends" || time::weekday_of(&lower).is_some();
            if word.is_empty()
                || excludes && weekday
                || time::parse_dayjs(&lower, "YYYY-MM-DD", g.now).is_some()
                || time::parse_dayjs_any_case(&lower, &g.date_format, g.now).is_some()
            {
                continue;
            }
            let expected = if excludes {
                "`weekends`, a weekday, or a date"
            } else {
                "a date"
            };
            let range = TextRange::at(
                tok.text_range().start() + TextSize::of(&list[..start]),
                TextSize::of(word),
            );
            diagnostics.push(Diagnostic::warning(
                range,
                format!(
                    "`{word}` is not a day; expected {expected} in the form `{}`; ignoring it",
                    g.date_format
                ),
            ));
        }
    }
}

fn setting(g: &mut Gantt, stmt: &SyntaxNode, diagnostics: &mut Vec<Diagnostic>) {
    let Some(kw) = text_of(stmt, SETTING_KW) else {
        return;
    };
    let value = text_of(stmt, TEXT).unwrap_or_default();
    let error = |diagnostics: &mut Vec<Diagnostic>, message: String| {
        diagnostics.push(Diagnostic::new(stmt.text_range(), message));
    };
    let list = |v: &str| -> Vec<String> {
        v.to_lowercase()
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let kw = kw.to_ascii_lowercase();
    match kw.as_str() {
        "dateformat" | "axisformat" => {
            let target = if kw == "dateformat" {
                &mut g.date_format
            } else {
                &mut g.axis_format
            };
            if let Err(message) = set_format(target, &value) {
                error(diagnostics, message);
            }
        }
        "tickinterval" => match Interval::parse(&value) {
            Some(i) => g.tick_interval = Some(i),
            None => error(diagnostics, bad_interval(&value)),
        },
        "excludes" => merge(&mut g.excludes, list(&value)),
        "includes" => merge(&mut g.includes, list(&value)),
        "todaymarker" => {
            g.today_marker = if value.eq_ignore_ascii_case("off") {
                TodayMarker::Off
            } else {
                TodayMarker::Style(value)
            }
        }
        "weekday" => match time::weekday_of(&value) {
            Some(d) => g.weekday = d,
            None => error(diagnostics, bad_weekday(&value)),
        },
        "weekend" => match value.to_ascii_lowercase().as_str() {
            "friday" => g.weekend = 5,
            "saturday" => g.weekend = 6,
            _ => error(
                diagnostics,
                format!("`{value}` cannot start the weekend; expected `friday` or `saturday`"),
            ),
        },
        "inclusiveenddates" => g.inclusive_end_dates = true,
        "topaxis" => g.top_axis = true,
        _ => {}
    }
}

/// A task statement as written: its tags, id, start, and end (MGANTT-1).
fn task(
    stmt: &SyntaxNode,
    section: usize,
    previous: Option<usize>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Raw> {
    let name = text_of(stmt, TASK_NAME)?;
    let data = text_of(stmt, TASK_DATA).unwrap_or_default();
    // A comment after the data.
    let data = data
        .split_once(" %%")
        .map_or(data.as_str(), |(d, _)| d.trim_end());
    let range = stmt.text_range();
    let mut fields: Vec<&str> = data.split(',').map(str::trim).collect();
    let mut tags = Tags::default();
    loop {
        let tag = match fields.first() {
            Some(&"active") => &mut tags.active,
            Some(&"done") => &mut tags.done,
            Some(&"crit") => &mut tags.crit,
            Some(&"milestone") => &mut tags.milestone,
            Some(&"vert") => &mut tags.vert,
            _ => break,
        };
        *tag = true;
        fields.remove(0);
    }
    let start_of = |s: &str| match s.strip_prefix("after") {
        Some(ids) if ids.starts_with(char::is_whitespace) => {
            Start::After(ids.split_whitespace().map(str::to_owned).collect())
        }
        _ => Start::Date(s.to_owned()),
    };
    let (id, start, end) = match fields.as_slice() {
        [""] | [] => {
            diagnostics.push(Diagnostic::new(range, "expected the task's dates"));
            return None;
        }
        [end] => {
            if previous.is_none() {
                diagnostics.push(Diagnostic::new(
                    range,
                    format!("`{name}` has no start and no task before it"),
                ));
                return None;
            }
            (None, Start::Previous, *end)
        }
        [start, end] => (None, start_of(start), *end),
        [id, start, end] => (Some((*id).to_owned()), start_of(start), *end),
        _ => {
            diagnostics.push(Diagnostic::new(
                range,
                "expected at most an id, a start, and an end",
            ));
            return None;
        }
    };
    Some(Raw {
        section,
        name,
        id: id.filter(|i| !i.is_empty()),
        tags,
        start,
        end: end.to_owned(),
        previous,
        range,
    })
}

/// A task's start, end, and drawn end.
type Dates = (Time, Time, Time);

/// Each task's dates, or `None` when it cannot be dated (MGANTT-3).
fn date_tasks(g: &Gantt, raws: &[Raw], diagnostics: &mut Vec<Diagnostic>) -> Vec<Option<Dates>> {
    let mut ids: HashMap<&str, usize> = HashMap::new();
    let mut failed = vec![false; raws.len()];
    for (i, r) in raws.iter().enumerate() {
        if let Some(id) = r.id.as_deref() {
            // As in Mermaid both tasks are drawn and the id names the last one; a marker is
            // often repeated on purpose.
            if let Some(before) = ids.insert(id, i)
                && !(r.tags.vert && raws[before].tags.vert)
            {
                diagnostics.push(Diagnostic::warning(
                    r.range,
                    format!("`{id}` is already a task id; it now names this task"),
                ));
            }
        }
    }
    let date = |s: &str| time::parse_dayjs(s, &g.date_format, g.now).or_else(|| time::parse_iso(s));
    let mut out: Vec<Option<Dates>> = vec![None; raws.len()];
    // Whether every task `names` refers to is known; reports the unknown ones.
    let known = |r: &Raw, names: &[String], diagnostics: &mut Vec<Diagnostic>| -> bool {
        let mut ok = true;
        for n in names {
            if !ids.contains_key(n.as_str()) {
                diagnostics.push(Diagnostic::new(
                    r.range,
                    format!("no task has the id `{n}`"),
                ));
                ok = false;
            }
        }
        ok
    };
    // Check references once, up front.
    for (i, r) in raws.iter().enumerate() {
        if failed[i] {
            continue;
        }
        if let Start::After(names) = &r.start
            && !known(r, names, diagnostics)
        {
            failed[i] = true;
        }
        if let Some(names) = until(&r.end)
            && !known(r, &names, diagnostics)
        {
            failed[i] = true;
        }
    }
    // The tasks each task waits for. A task is dated once those are settled, so a chain of any
    // length takes one visit per task.
    let untils: Vec<Option<Vec<String>>> = raws.iter().map(|r| until(&r.end)).collect();
    let mut waiting = vec![0usize; raws.len()];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); raws.len()];
    for (i, r) in raws.iter().enumerate() {
        if failed[i] {
            continue;
        }
        let (after, previous): (&[String], _) = match &r.start {
            Start::After(names) => (names, None),
            Start::Previous => (&[], r.previous),
            Start::Date(_) => (&[], None),
        };
        let named = after.iter().chain(untils[i].iter().flatten());
        for j in named.map(|n| ids[n.as_str()]).chain(previous) {
            waiting[i] += 1;
            dependents[j].push(i);
        }
    }
    let mut ready: VecDeque<usize> = (0..raws.len()).filter(|&i| waiting[i] == 0).collect();
    let mut endless = false;
    let exclusions = g.exclusions();
    // The days `excludes` may still be applied to, over every task.
    let mut days_left = MAX_CHART_DAYS;
    while let Some(i) = ready.pop_front() {
        let r = &raws[i];
        // `None` when the task cannot be dated, as when a task it waits for cannot be.
        let dates = 'task: {
            if failed[i] {
                break 'task None;
            }
            let lookup = |names: &[String]| -> Option<Vec<Dates>> {
                names.iter().map(|n| out[ids[n.as_str()]]).collect()
            };
            let start = match &r.start {
                Start::Previous => match r.previous.and_then(|p| out[p]) {
                    Some(d) => d.1,
                    None => break 'task None,
                },
                Start::After(names) => match lookup(names) {
                    Some(v) => match v.iter().map(|d| d.1).max() {
                        Some(end) => end,
                        None => break 'task None,
                    },
                    None => break 'task None,
                },
                Start::Date(s) => match date(s) {
                    Some(t) => t,
                    None => {
                        let message = if until(s).is_some() {
                            format!("`{s}` can only be an end; start with a date or `after ID`")
                        } else {
                            format!("`{s}` is not a date in `{}`", g.date_format)
                        };
                        diagnostics.push(Diagnostic::new(r.range, message));
                        break 'task None;
                    }
                },
            };
            let (end, manual) = if let Some(names) = &untils[i] {
                match lookup(names) {
                    Some(v) => match v.iter().map(|d| d.0).min() {
                        Some(start) => (start, false),
                        None => break 'task None,
                    },
                    None => break 'task None,
                }
            } else if let Some(t) = time::parse_dayjs(&r.end, &g.date_format, g.now) {
                let t = if g.inclusive_end_dates {
                    t + time::DAY
                } else {
                    t
                };
                (t, true)
            } else if let Some(t) = time::add_duration(start, &r.end) {
                (t, false)
            } else {
                // Mermaid draws such a task with no duration, which is how a marker or
                // milestone is often written.
                if !((r.tags.milestone || r.tags.vert) && matches!(r.end.as_str(), "" | "0")) {
                    diagnostics.push(Diagnostic::warning(
                        r.range,
                        format!(
                            "`{}` is not an end date in `{}`, a duration such as `3d`, or \
                             `until ID`; drawing the task with no duration",
                            r.end, g.date_format
                        ),
                    ));
                }
                (start, false)
            };
            let moved = if manual || g.excludes.is_empty() || endless {
                None
            } else {
                match skip_excluded(g, &exclusions, start, end, &mut days_left) {
                    Ok(moved) => Some(moved),
                    Err(TooLong) => {
                        diagnostics.push(Diagnostic::warning(
                            r.range,
                            "too many days to apply `excludes` to; ignoring it for this task",
                        ));
                        None
                    }
                    Err(Endless) => {
                        endless = true;
                        diagnostics.push(Diagnostic::new(
                            r.range,
                            "`excludes` leaves no day to work on; ignoring it",
                        ));
                        None
                    }
                }
            };
            let (end, drawn) = moved.unwrap_or((end, end));
            Some((start, end, drawn))
        };
        failed[i] = dates.is_none();
        out[i] = dates;
        for &d in &dependents[i] {
            waiting[d] -= 1;
            if waiting[d] == 0 {
                ready.push_back(d);
            }
        }
    }
    for (i, r) in raws.iter().enumerate() {
        if out[i].is_none() && !failed[i] {
            diagnostics.push(Diagnostic::new(
                r.range,
                format!(
                    "`{}` cannot be dated: its `after` and `until` tasks wait on each other",
                    r.name
                ),
            ));
        }
    }
    out
}

/// The ids of an `until ID ID...` end.
fn until(end: &str) -> Option<Vec<String>> {
    let ids = end.strip_prefix("until")?;
    ids.starts_with(char::is_whitespace)
        .then(|| ids.split_whitespace().map(str::to_owned).collect())
}

/// The longest task `excludes` is applied to, in days.
const MAX_TASK_DAYS: i64 = 1_000_000;
/// The days `excludes` is applied to over a whole chart, so that many long tasks stay quick.
const MAX_CHART_DAYS: i64 = 4_000_000;

/// Why `skip_excluded` left an end where it was.
enum Unmoved {
    /// The task spans more days than are walked for one task, or than the chart has left.
    TooLong,
    /// Every day is excluded.
    Endless,
}
use Unmoved::*;

/// Mermaid's `fixTaskDates`: each excluded day after the start moves the end a day later; the
/// bar ends at the last end that was not moved. Returns the end and the drawn end, or why not:
/// the end never stops moving (more days in a row are excluded than dates and weekdays can
/// exclude unless every weekday is), or the task spans more days than are walked. The days
/// walked are taken from `days_left`.
fn skip_excluded(
    g: &Gantt,
    exclusions: &Exclusions,
    start: Time,
    mut end: Time,
    days_left: &mut i64,
) -> Result<(Time, Time), Unmoved> {
    if (end - start) / time::DAY > MAX_TASK_DAYS.min(*days_left) {
        return Err(TooLong);
    }
    let longest = 7 * (g.excludes.len() + 1);
    let mut day = start + time::DAY;
    let mut excluded = false;
    let mut run = 0;
    let mut drawn = end;
    while day <= end {
        if !excluded {
            drawn = end;
        }
        excluded = exclusions.contains(day);
        if excluded {
            end += time::DAY;
            run += 1;
            if run > longest {
                return Err(Endless);
            }
        } else {
            run = 0;
        }
        day += time::DAY;
    }
    *days_left = (*days_left - (day - start) / time::DAY).max(0);
    Ok((end, drawn))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configs() {
        let block = "---\ntitle: T\nconfig:\n  theme: dark\n  gantt:\n    axisFormat: \"%m/%d\"\n    topAxis: true\n  other:\n    weekday: friday\n---";
        assert_eq!(
            frontmatter_config(block),
            [
                ("axisFormat".to_owned(), "%m/%d".to_owned()),
                ("topAxis".to_owned(), "true".to_owned())
            ]
        );
        assert!(frontmatter_config("---\ntitle: x\n---").is_empty());
        assert_eq!(
            frontmatter_config(
                "---\nconfig:\n  gantt:\n    topAxis: true\n    other:\n      axisFormat: '%Y'\n  other:\n    gantt:\n      weekday: friday\n---"
            ),
            [("topAxis".into(), "true".into())]
        );
        let d = "%%{init: {'gantt': {'tickInterval': '1week', \"displayMode\": compact}}}%%";
        assert_eq!(
            directive_config(d),
            [
                ("tickInterval".to_owned(), "1week".to_owned()),
                ("displayMode".to_owned(), "compact".to_owned())
            ]
        );
        assert!(directive_config("%%{init: {}}%%").is_empty());
        assert!(directive_config("%%{init: {'theme': 'x'}} gantt %%").is_empty());
        assert!(directive_config("%%{wrap: {gantt: {topAxis: true}}}%%").is_empty());
        assert!(directive_config("%%{init: {note: 'gantt: {topAxis: true}'}}%%").is_empty());
        assert!(directive_config("%%{init: {gantt: {topAxis: true}, list: [}}%%").is_empty());
        assert_eq!(
            directive_config("%%{initialize: {gantt: {axisFormat: '%, }'}}}%%"),
            [("axisFormat".into(), "%, }".into())]
        );
    }
}
