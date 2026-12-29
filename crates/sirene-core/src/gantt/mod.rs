//! Mermaid gantt charts (MGANTT-*): tasks on a time axis, grouped in sections.

pub mod edit;
mod lower;
mod parser;
pub mod time;

use std::collections::{BTreeMap, HashSet};

use rowan::GreenNode;

pub(crate) use parser::HEADERS;
pub use time::{Interval, Time, Unit};

use crate::diagnostic::Diagnostic;
use crate::syntax::SyntaxNode;

/// The most days [`Gantt::excluded_days`] looks at.
pub const MAX_EXCLUDED_SCAN: usize = 100_000;

/// A task's tags (MGANTT-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tags {
    pub active: bool,
    pub done: bool,
    pub crit: bool,
    pub milestone: bool,
    pub vert: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub name: String,
    pub id: Option<String>,
    pub tags: Tags,
    pub start: Time,
    pub end: Time,
    /// Where the bar ends: before `end` when excluded days pushed the end later (MGANTT-3).
    pub drawn_end: Time,
    /// The bar's fill and outline as CSS colors, over its tags' (PlantUML, PGANTT-2).
    pub colors: Option<(String, Option<String>)>,
    /// The URL the bar links to (MGANTT-8).
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Section {
    /// `None` for the tasks before the first `section`.
    pub name: Option<String>,
    pub tasks: Vec<Task>,
}

/// How today is marked (MGANTT-5).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TodayMarker {
    #[default]
    Default,
    Off,
    /// CSS such as `stroke-width:5px,stroke:#0f0`.
    Style(String),
}

/// A row of the drawing: tasks of one section that share it (MGANTT-5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub section: usize,
    /// Indexes into the section's tasks.
    pub tasks: Vec<usize>,
}

/// A gantt chart (MGANTT-3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gantt {
    pub title: Option<String>,
    pub acc_title: Option<String>,
    pub acc_descr: Option<String>,
    pub date_format: String,
    pub axis_format: String,
    pub tick_interval: Option<Interval>,
    pub top_axis: bool,
    /// `displayMode: compact`: a section's tasks share rows when they do not overlap.
    pub compact: bool,
    /// The day weeks start on for ticks, 0 for Sunday.
    pub weekday: i64,
    /// The ISO weekday the weekend starts on: 5 (Friday) or 6 (Saturday).
    pub weekend: i64,
    /// Lowercase.
    pub excludes: Vec<String>,
    /// Lowercase.
    pub includes: Vec<String>,
    /// Days closed one by one, as day numbers (`t.div_euclid(DAY)`); ahead of `excludes`.
    pub closed_days: HashSet<i64>,
    /// Days opened one by one, as day numbers; ahead of everything else.
    pub open_days: HashSet<i64>,
    /// The CSS colors of single days, by day number (PlantUML, PGANTT-4).
    pub day_colors: BTreeMap<i64, String>,
    pub inclusive_end_dates: bool,
    pub today_marker: TodayMarker,
    /// The time the chart was read, for the today marker.
    pub now: Time,
    pub sections: Vec<Section>,
    /// Whether `<latex>` and `<math>` tags in the title, section names, and task names are
    /// formulas (PlantUML, LEMB-2); Mermaid draws them as text.
    pub tags: bool,
}

impl Default for Gantt {
    fn default() -> Self {
        Gantt {
            title: None,
            acc_title: None,
            acc_descr: None,
            date_format: "YYYY-MM-DD".to_owned(),
            axis_format: "%Y-%m-%d".to_owned(),
            tick_interval: None,
            top_axis: false,
            compact: false,
            weekday: 0,
            weekend: 6,
            excludes: Vec::new(),
            includes: Vec::new(),
            closed_days: HashSet::new(),
            open_days: HashSet::new(),
            day_colors: BTreeMap::new(),
            inclusive_end_dates: false,
            today_marker: TodayMarker::Default,
            now: 0,
            sections: Vec::new(),
            tags: false,
        }
    }
}

impl Gantt {
    /// Every task in order.
    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.sections.iter().flat_map(|s| &s.tasks)
    }

    /// The axis: the earliest start and the latest end, never empty.
    pub fn range(&self) -> Option<(Time, Time)> {
        let start = self.tasks().map(|t| t.start).min()?;
        let end = self.tasks().map(|t| t.end).max()?.max(start);
        Some((start, if end > start { end } else { start + time::DAY }))
    }

    /// Whether `t`'s day is excluded (Mermaid's `isInvalidDate`, MGANTT-3). Reads `excludes`
    /// and `includes` each call; to check many days, use [`Gantt::exclusions`] once.
    pub fn is_excluded(&self, t: Time) -> bool {
        self.exclusions().contains(t)
    }

    /// `excludes` and `includes` read once, so that each day checked costs no more than a
    /// few lookups.
    pub(crate) fn exclusions(&self) -> Exclusions<'_> {
        let mut weekdays = 0u8;
        for e in &self.excludes {
            if e == "weekends" {
                // ISO weekdays (Monday 1 to Sunday 7) to weekdays from Sunday 0.
                for iso in [self.weekend, self.weekend + 1] {
                    weekdays |= 1 << iso.rem_euclid(7);
                }
            } else if let Some(d) = time::weekday_of(e) {
                weekdays |= 1 << d;
            }
        }
        // Without `excludes`, `includes` lifts nothing.
        let includes: &[String] = if self.excludes.is_empty() {
            &[]
        } else {
            &self.includes
        };
        Exclusions {
            gantt: self,
            weekdays,
            excluded: ListedDays::new(&self.excludes, &self.date_format, self.now),
            included: ListedDays::new(includes, &self.date_format, self.now),
        }
    }

    /// The axis ticks (MGANTT-4).
    pub fn ticks(&self) -> Vec<Time> {
        let Some((start, end)) = self.range() else {
            return Vec::new();
        };
        let interval = self
            .tick_interval
            .filter(|i| i.fits(start, end))
            .unwrap_or_else(|| time::auto_interval(start, end));
        time::ticks(start, end, interval, self.weekday)
    }

    /// A tick's label.
    pub fn label(&self, t: Time) -> String {
        time::format_d3(t, &self.axis_format)
    }

    /// The days to grey out: the start of each excluded day from the axis start (MGANTT-5),
    /// looking at no more than [`MAX_EXCLUDED_SCAN`] days.
    pub fn excluded_days(&self) -> Vec<Time> {
        let Some((start, end)) = self.range() else {
            return Vec::new();
        };
        if self.excludes.is_empty() && self.closed_days.is_empty() {
            return Vec::new();
        }
        let exclusions = self.exclusions();
        let mut out = Vec::new();
        let mut d = start;
        for _ in 0..MAX_EXCLUDED_SCAN {
            if d > end {
                break;
            }
            if exclusions.contains(d) {
                out.push(d);
            }
            let Some(next) = d.checked_add(time::DAY) else {
                break;
            };
            d = next;
        }
        out
    }

    /// The rows to draw, in order; `vert` tasks take none (MGANTT-5).
    pub fn rows(&self) -> Vec<Row> {
        let mut out = Vec::new();
        for (s, section) in self.sections.iter().enumerate() {
            let first = out.len();
            for (i, t) in section.tasks.iter().enumerate() {
                if t.tags.vert {
                    continue;
                }
                if self.compact {
                    let free = out[first..].iter_mut().find(|r: &&mut Row| {
                        r.tasks.iter().all(|&j| {
                            section.tasks[j].end <= t.start || t.end <= section.tasks[j].start
                        })
                    });
                    if let Some(row) = free {
                        row.tasks.push(i);
                        continue;
                    }
                }
                out.push(Row {
                    section: s,
                    tasks: vec![i],
                });
            }
        }
        out
    }
}

/// A chart's `excludes` and `includes`, read for checking days (MGANTT-3).
#[derive(Debug, Clone)]
pub(crate) struct Exclusions<'a> {
    gantt: &'a Gantt,
    /// Weekdays excluded by name or by `weekends`, bit 0 for Sunday.
    weekdays: u8,
    excluded: ListedDays,
    included: ListedDays,
}

impl Exclusions<'_> {
    /// Whether `t`'s day is excluded (Mermaid's `isInvalidDate`, MGANTT-3).
    pub(crate) fn contains(&self, t: Time) -> bool {
        let g = self.gantt;
        let n = t.div_euclid(time::DAY);
        if g.open_days.contains(&n) {
            return false;
        }
        if g.closed_days.contains(&n) {
            return true;
        }
        if g.excludes.is_empty() || self.included.contains(t, n, &g.date_format) {
            return false;
        }
        self.weekdays & (1 << time::weekday(t)) != 0 || self.excluded.contains(t, n, &g.date_format)
    }
}

/// The dates of an `excludes` or `includes` list. A date is matched as written in `dateFormat`
/// and as `YYYY-MM-DD`, so a list of days works when the format also holds a time.
#[derive(Debug, Clone, Default)]
struct ListedDays {
    /// The days written as `YYYY-MM-DD`, as day numbers.
    iso: HashSet<i64>,
    /// The entries that read in `dateFormat`, and their days.
    written: HashSet<String>,
    written_days: HashSet<i64>,
}

impl ListedDays {
    fn new(list: &[String], date_format: &str, now: Time) -> Self {
        let mut out = ListedDays::default();
        for e in list {
            if e == "weekends" || time::weekday_of(e).is_some() {
                continue;
            }
            if let Some(t) = time::parse_dayjs(e, "YYYY-MM-DD", now) {
                out.iso.insert(t.div_euclid(time::DAY));
            }
            if let Some(t) = time::parse_dayjs_any_case(e, date_format, now) {
                out.written_days.insert(t.div_euclid(time::DAY));
                out.written.insert(e.clone());
            }
        }
        out
    }

    /// Whether `t`, on day `n`, is listed. Writes `t` out only on a day an entry names.
    fn contains(&self, t: Time, n: i64, date_format: &str) -> bool {
        self.iso.contains(&n)
            || (self.written_days.contains(&n)
                && self
                    .written
                    .contains(&time::format_dayjs(t, date_format).to_lowercase()))
    }
}

/// The result of parsing gantt source: a lossless syntax tree plus diagnostics.
#[derive(Debug, Clone)]
pub struct Parse {
    green: GreenNode,
    diagnostics: Vec<Diagnostic>,
}

impl Parse {
    /// Root of the syntax tree. Its text is always identical to the parsed source.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Lowers the tree to a [`Gantt`], read now (UTC). On `wasm32-unknown-unknown`, which has
    /// no clock, it is read at the Unix epoch; use [`Parse::lower_at`] there (WORKSP-11).
    pub fn lower(&self) -> (Gantt, Vec<Diagnostic>) {
        self.lower_at(now())
    }

    /// Lowers the tree to a [`Gantt`] read at `now`, which fills date fields a format lacks and
    /// places the today marker. The returned diagnostics include the parser's, ordered by
    /// position.
    pub fn lower_at(&self, now: Time) -> (Gantt, Vec<Diagnostic>) {
        let (gantt, lowering) = lower::lower(&self.syntax(), now);
        let diagnostics = crate::diagnostic::merge(&self.diagnostics, lowering);
        log::debug!(
            "lowered a gantt chart: {} sections, {} tasks; {} diagnostics",
            gantt.sections.len(),
            gantt.tasks().count(),
            diagnostics.len()
        );
        (gantt, diagnostics)
    }
}

/// The time now (UTC), or the Unix epoch on `wasm32-unknown-unknown`, which has no clock.
pub(crate) fn now() -> Time {
    if cfg!(all(target_family = "wasm", target_os = "unknown")) {
        0
    } else {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    }
}

/// Parses gantt source. Never fails; problems are reported as diagnostics.
pub fn parse(src: &str) -> Parse {
    let (green, diagnostics) = parser::parse(src);
    Parse { green, diagnostics }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(days: i64, excludes: &[&str]) -> Gantt {
        Gantt {
            excludes: excludes.iter().map(|s| (*s).to_owned()).collect(),
            sections: vec![Section {
                name: None,
                tasks: vec![Task {
                    name: "x".into(),
                    id: None,
                    tags: Tags::default(),
                    start: 0,
                    end: days.saturating_mul(time::DAY),
                    drawn_end: 0,
                    colors: None,
                    link: None,
                }],
            }],
            ..Gantt::default()
        }
    }

    #[test]
    fn excluded_days_scan_is_capped() {
        // A date that never comes up: the scan stops after its cap, not after a match cap.
        let g = chart(100_000_000_000, &["1960-01-01"]);
        assert!(g.excluded_days().is_empty());
        let g = chart(i64::MAX / time::DAY, &["thursday"]);
        let days = g.excluded_days();
        // 1970-01-01 is a Thursday.
        assert_eq!(days[0], 0);
        assert_eq!(days.len(), MAX_EXCLUDED_SCAN.div_ceil(7));
    }

    #[test]
    fn excluded_days_near_the_end_of_time() {
        let mut g = chart(1, &["thursday"]);
        let last = (i64::MAX / time::DAY) * time::DAY;
        g.sections[0].tasks[0].start = last;
        g.sections[0].tasks[0].end = i64::MAX;
        assert!(g.excluded_days().len() <= 1);
    }

    #[test]
    fn includes_without_excludes_exclude_nothing() {
        // Mermaid: an include only lifts an exclude; with none, every day is valid.
        let mut g = chart(14, &[]);
        g.includes = vec!["1970-01-02".to_owned()];
        assert!(!g.is_excluded(time::DAY));
        assert!(!g.is_excluded(2 * time::DAY));
        assert!(g.excluded_days().is_empty());
        // An include lifts a matching exclude only.
        let mut g = chart(14, &["saturday", "sunday"]);
        g.includes = vec!["1970-01-03".to_owned()];
        assert!(!g.is_excluded(2 * time::DAY));
        assert!(g.is_excluded(3 * time::DAY));
    }

    #[test]
    fn listed_days_match_with_a_time_in_the_format() {
        // Day 2 is 1970-01-03, a Saturday; the format holds a time, the list a plain date.
        let mut g = chart(14, &["1970-01-03"]);
        g.date_format = "YYYY-MM-DD HH:mm".to_owned();
        assert!(g.is_excluded(2 * time::DAY));
        assert!(!g.is_excluded(time::DAY));
        g.excludes = vec!["saturday".to_owned()];
        g.includes = vec!["1970-01-03".to_owned()];
        assert!(!g.is_excluded(2 * time::DAY));
    }

    #[test]
    fn listed_days_in_any_case_and_at_their_time() {
        // Day 2 is 1970-01-03; entries are lowercase, month names are not.
        let mut g = chart(14, &["03 jan 1970"]);
        g.date_format = "DD MMM YYYY".to_owned();
        assert!(g.is_excluded(2 * time::DAY));
        assert!(!g.is_excluded(time::DAY));
        // An entry with a time matches that time of its day, as written in `dateFormat`.
        let mut g = chart(14, &["1970-01-03 10:00"]);
        g.date_format = "YYYY-MM-DD HH:mm".to_owned();
        assert!(g.is_excluded(2 * time::DAY + 10 * time::HOUR));
        assert!(!g.is_excluded(2 * time::DAY));
        // `weekends` from Friday.
        let mut g = chart(14, &["weekends"]);
        g.weekend = 5;
        let off: Vec<bool> = (0..7).map(|d| g.is_excluded(d * time::DAY)).collect();
        // Thursday 1970-01-01 to Wednesday.
        assert_eq!(off, [false, true, true, false, false, false, false]);
    }

    /// A word that names no day does nothing, so it is a warning at the word.
    #[test]
    fn unknown_excluded_days_warn() {
        let src = "gantt\n  excludes weekends,\u{2003}Weekend monday 2026-01-05 05/01/2026 2026-02-30\n  \
                   includes 2026-01-06, monday %% c\n  dateFormat DD/MM/YYYY\n  a : 05/01/2026, 1d\n";
        let (_, d) = parse(src).lower_at(0);
        let found: Vec<(&str, &str)> = (d.iter())
            .map(|d| (&src[d.range], d.message.split(';').next().unwrap()))
            .collect();
        assert_eq!(
            found,
            [
                ("Weekend", "`Weekend` is not a day"),
                ("2026-02-30", "`2026-02-30` is not a day"),
                ("monday", "`monday` is not a day"),
            ]
        );
        assert_eq!(
            d[2].message,
            "`monday` is not a day; expected a date in the form `DD/MM/YYYY`; ignoring it"
        );
    }

    #[test]
    fn a_long_excludes_list_lowers_quickly() {
        // 1000 dates, none in a task of a million days: once over 100 s in a debug build.
        let first = time::parse_iso("1990-01-01").unwrap_or_default();
        let dates: Vec<String> = (0..1000)
            .map(|i| time::format_dayjs(first + i * 3 * time::DAY, "YYYY-MM-DD"))
            .collect();
        let src = format!(
            "gantt\n  dateFormat YYYY-MM-DD\n  excludes {}\n  section A\n  Long : a1, 2000-01-01, 1000000d\n",
            dates.join(" ")
        );
        let started = cpu_time::ThreadTime::now();
        let (g, diagnostics) = parse(&src).lower_at(0);
        let elapsed = started.elapsed();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(g.excludes.len(), 1000);
        let task = &g.sections[0].tasks[0];
        assert_eq!(task.end - task.start, 1_000_000 * time::DAY);
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "took {elapsed:?}"
        );
    }

    #[test]
    fn single_days() {
        let mut g = chart(14, &["saturday", "sunday"]);
        // Day 0 is Thursday 1970-01-01.
        g.closed_days.insert(1);
        g.open_days.insert(2);
        assert!(!g.is_excluded(0));
        assert!(g.is_excluded(time::DAY));
        // Saturday the 3rd is open; Sunday the 4th is not.
        assert!(!g.is_excluded(2 * time::DAY));
        assert!(g.is_excluded(3 * time::DAY));
        assert_eq!(
            g.excluded_days(),
            [1, 3, 9, 10].map(|d| d * time::DAY).to_vec()
        );
        // Closed days alone grey out days.
        let mut g = chart(3, &[]);
        g.closed_days.insert(2);
        assert_eq!(g.excluded_days(), [2 * time::DAY]);
    }
}
