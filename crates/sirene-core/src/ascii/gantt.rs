//! Gantt charts as text (MGANTT-6).

use unicode_width::UnicodeWidthChar;

use super::mathtext::{Rows, tag_rows};
use super::{Charset, MAX_ALIGNMENT_PADDING, Options, padding, width};
use crate::gantt::time::DAY;
use crate::gantt::{Gantt, Time};

/// Width of the time axis, in cells.
const W: usize = 60;

/// A row of chart cells; a wide character's second cell is empty.
type Cells = Vec<String>;

fn blank() -> Cells {
    vec![" ".to_owned(); W]
}

/// Writes `text` into `cells` from `at`, stopping at `end`; returns where it stopped.
fn write(cells: &mut Cells, at: usize, end: usize, text: &str) -> usize {
    let mut c = at;
    for ch in text.chars() {
        let w = ch.width().unwrap_or(1).max(1);
        if c + w > end.min(cells.len()) {
            break;
        }
        cells[c] = ch.to_string();
        for k in 1..w {
            cells[c + k] = String::new();
        }
        c += w;
    }
    c
}

/// `line` with `text` placed from column `at`, padding with spaces; text already there stays
/// unless overwritten.
fn place(line: &mut String, at: usize, text: &str) {
    let w = width(line) as usize;
    if w < at {
        line.push_str(&" ".repeat(at - w));
    }
    line.push_str(text);
}

/// The lines of `vert` names above the chart, each name on the first line that ends before its
/// column. A tree of the lines' widths (the least of each pair, up to the root) finds that line
/// in log time; lines not yet used are 0 wide, so they come after every used one.
struct VertLines {
    lines: Vec<String>,
    /// Leaves from `size`.
    size: usize,
    min: Vec<usize>,
}

impl VertLines {
    /// Room for `n` names, which take at most `n` lines.
    fn new(n: usize) -> VertLines {
        let size = n.max(1).next_power_of_two();
        VertLines {
            lines: Vec::new(),
            size,
            min: vec![0; 2 * size],
        }
    }

    /// Writes `name` from column `at`.
    fn place(&mut self, at: usize, name: &str) {
        let mut i = 1;
        while i < self.size {
            let left = 2 * i;
            i = if self.min.get(left).is_some_and(|&w| w < at) {
                left
            } else {
                left + 1
            };
        }
        let k = (i - self.size).min(self.lines.len());
        let mut i = k + self.size;
        let used = self.min.get(i).copied().unwrap_or(0);
        if k == self.lines.len() {
            self.lines.push(String::new());
        }
        if let Some(line) = self.lines.get_mut(k) {
            line.push_str(&" ".repeat(at.saturating_sub(used)));
            line.push_str(name);
        }
        if let Some(w) = self.min.get_mut(i) {
            *w = used.max(at) + width(name).max(0) as usize;
        }
        while i > 1 {
            i /= 2;
            let least = self.min.get(2 * i).min(self.min.get(2 * i + 1)).copied();
            if let (Some(m), Some(least)) = (self.min.get_mut(i), least) {
                *m = least;
            }
        }
    }
}

/// A row's label as lines (more than one for a formula), the line the chart cells are on, and
/// the cells; a section name has none.
struct Labeled {
    label: Vec<String>,
    base: usize,
    cells: Option<Cells>,
}

/// `text` as label lines and the line its baseline is on: the rows of its formulas, or the text.
fn label_rows(rows: &Rows, gantt: &Gantt, text: &str) -> (Vec<String>, usize) {
    tag_rows(rows, text, gantt.tags).unwrap_or_else(|| (vec![text.to_owned()], 0))
}

/// `label` with `prefix` on its baseline line and the same width of spaces on the others.
fn prefixed(prefix: &str, label: (Vec<String>, usize)) -> (Vec<String>, usize) {
    let (lines, base) = label;
    let blank = " ".repeat(width(prefix) as usize);
    let lines = lines
        .into_iter()
        .enumerate()
        .map(|(i, l)| format!("{}{l}", if i == base { prefix } else { &blank }))
        .collect();
    (lines, base)
}

/// Renders `gantt` as text (MGANTT-6).
pub fn render(gantt: &Gantt, options: &Options) -> String {
    let unicode = options.charset != Charset::Ascii;
    let g = |u: &str, a: &str| if unicode { u.to_owned() } else { a.to_owned() };
    let formulas = Rows::new(options.charset);
    let title = gantt
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let title_rows = title.map(|t| label_rows(&formulas, gantt, t).0);
    let Some((t0, t1)) = gantt.range() else {
        return title_rows.map_or_else(String::new, |r| {
            r.iter().map(|l| format!("{l}\n")).collect::<String>()
        });
    };
    let span = (t1 - t0) as f64;
    let col = |t: Time| {
        ((t - t0) as f64 / span * W as f64)
            .round()
            .clamp(0.0, W as f64) as usize
    };
    let mark = |t: Time| col(t).min(W - 1);
    // The cells every task row starts from: excluded days, today, and `vert` lines.
    let mut base = blank();
    for (c, cell) in base.iter_mut().enumerate() {
        let tc = t0 + ((c as f64 + 0.5) / W as f64 * span) as i64;
        let day = t0 + (tc - t0).div_euclid(DAY) * DAY;
        if (!gantt.excludes.is_empty() || !gantt.closed_days.is_empty()) && gantt.is_excluded(day) {
            *cell = g("·", ".");
        }
    }
    if gantt.today_marker != crate::gantt::TodayMarker::Off && (t0..=t1).contains(&gantt.now) {
        base[mark(gantt.now)] = g("┆", ":");
    }
    let verts: Vec<(&str, usize)> = gantt
        .tasks()
        .filter(|t| t.tags.vert)
        .map(|t| (t.name.as_str(), mark(t.start)))
        .collect();
    for &(_, c) in &verts {
        base[c] = g("│", "|");
    }
    // Rows: a label and the chart cells, if any.
    let mut rows: Vec<Labeled> = Vec::new();
    let plain = |s: String| (vec![s], 0);
    let mut last_section = None;
    for row in gantt.rows() {
        let section = &gantt.sections[row.section];
        let first = last_section != Some(row.section);
        last_section = Some(row.section);
        if !gantt.compact
            && first
            && let Some(name) = &section.name
        {
            let (label, base) = label_rows(&formulas, gantt, name);
            rows.push(Labeled {
                label,
                base,
                cells: None,
            });
        }
        let mut cells = base.clone();
        for &i in &row.tasks {
            let t = &section.tasks[i];
            if t.tags.milestone {
                cells[mark(t.start + (t.drawn_end - t.start) / 2)] = g("◆", "*");
                continue;
            }
            let a = col(t.start).min(W - 1);
            let b = col(t.drawn_end).max(a + 1).min(W);
            let fill = if t.tags.done {
                g("░", "-")
            } else if t.tags.active {
                g("▓", "=")
            } else {
                g("█", "#")
            };
            for cell in &mut cells[a..b] {
                *cell = fill.clone();
            }
        }
        if gantt.compact {
            // Names over their bars, or after them up to the next task.
            for &i in &row.tasks {
                let t = &section.tasks[i];
                let a = col(t.start).min(W - 1);
                let b = col(t.drawn_end).max(a + 1).min(W);
                let next = row
                    .tasks
                    .iter()
                    .map(|&j| col(section.tasks[j].start))
                    .filter(|&s| s >= b)
                    .min()
                    .unwrap_or(W);
                if t.tags.milestone {
                    write(&mut cells, (mark(t.start) + 2).min(W), next, &t.name);
                } else if (width(&t.name) as usize) <= b - a {
                    write(&mut cells, a, b, &t.name);
                } else {
                    write(&mut cells, (b + 1).min(W), next, &t.name);
                }
            }
            let label = if first {
                section.name.clone().unwrap_or_default()
            } else {
                String::new()
            };
            let (label, base) = plain(label);
            rows.push(Labeled {
                label,
                base,
                cells: Some(cells),
            });
        } else {
            let t = &section.tasks[row.tasks[0]];
            let marker = if t.tags.crit { "! " } else { "  " };
            let indent = if section.name.is_some() { marker } else { "" };
            let prefix = if section.name.is_none() && t.tags.crit {
                "! "
            } else {
                indent
            };
            let (label, base) = prefixed(prefix, label_rows(&formulas, gantt, &t.name));
            rows.push(Labeled {
                label,
                base,
                cells: Some(cells),
            });
        }
    }
    // The chart starts after the names, but no further than MAX_ALIGNMENT_PADDING: a longer
    // name pushes its own row's cells right, so one name cannot pad every row to its width.
    let name_w = rows
        .iter()
        .flat_map(|r| &r.label)
        .map(|l| width(l).max(0) as usize)
        .max()
        .unwrap_or(0)
        .min(MAX_ALIGNMENT_PADDING as usize);
    let x = name_w + 2;
    let mut lines: Vec<String> = Vec::new();
    // `vert` names above the chart, on as many lines as they need.
    let mut vert_lines = VertLines::new(verts.len());
    for &(name, c) in &verts {
        vert_lines.place(x + c, name);
    }
    // The axis: a rule with a mark at each tick, and the labels that fit.
    let ticks: Vec<(usize, String)> = gantt
        .ticks()
        .into_iter()
        .map(|t| (col(t), gantt.label(t)))
        .collect();
    let rule = |tick: &str| -> String {
        let mut cells = vec![g("─", "-"); W + 1];
        for &(c, _) in &ticks {
            cells[c] = tick.to_owned();
        }
        format!("{}{}", " ".repeat(x), cells.concat())
    };
    let mut labels = String::new();
    for (c, label) in &ticks {
        let at = x + c;
        if labels.is_empty() || (width(&labels) as usize) < at {
            place(&mut labels, at, label);
        }
    }
    if gantt.top_axis {
        lines.push(labels.clone());
        lines.push(rule(&g("┴", "+")));
    }
    lines.extend(vert_lines.lines);
    for Labeled { label, base, cells } in rows {
        for (i, text) in label.iter().enumerate() {
            let pad = padding(width(text), name_w as i32);
            let mut line = format!("{text}{pad}");
            if i == base
                && let Some(cells) = &cells
            {
                line.push_str("  ");
                line.push_str(&cells.concat());
            }
            lines.push(line);
        }
    }
    lines.push(rule(&g("┬", "+")));
    lines.push(labels);
    let mut out = String::new();
    let total = lines.iter().map(|l| width(l.trim_end())).max().unwrap_or(0);
    if let Some(rows) = title_rows {
        for t in rows {
            let pad = (total - width(&t)).max(0) / 2;
            out.push_str(&" ".repeat(pad as usize));
            out.push_str(t.trim_end());
            out.push('\n');
        }
        out.push('\n');
    }
    for l in lines {
        out.push_str(l.trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing() {
        let mut cells = blank();
        assert_eq!(write(&mut cells, 0, 4, "abcdef"), 4);
        assert_eq!(cells[..5].concat(), "abcd ");
        // A wide character takes two cells, and does not fit in one.
        assert_eq!(write(&mut cells, 10, 12, "中x"), 12);
        assert_eq!(cells[10..13].concat(), "中 ");
        assert_eq!(write(&mut cells, 20, 21, "中"), 20);
        let mut line = "ab".to_owned();
        place(&mut line, 4, "c");
        assert_eq!(line, "ab  c");
    }

    fn mermaid(src: &str) -> Gantt {
        let (g, d) = crate::gantt::parse(src).lower();
        assert!(d.is_empty(), "{d:?}");
        g
    }

    #[test]
    fn unicode_math_draws_as_unicode() {
        let g = mermaid(
            "gantt\n dateFormat YYYY-MM-DD\n section A\n One :a1, 2024-01-01, 10d\n\
             Two :active, a2, after a1, 5d\n",
        );
        let math = render(
            &g,
            &Options {
                charset: Charset::UnicodeMath,
            },
        );
        assert_eq!(math, render(&g, &Options::UNICODE));
        assert!(math.contains('█') && !math.contains('#'), "{math}");
    }

    #[test]
    fn vert_names_share_lines_where_they_fit() {
        let g = mermaid(
            "gantt\n dateFormat YYYY-MM-DD\n section A\n Base :b, 2024-01-01, 60d\n\
             V0 :vert, 2024-01-05, 0d\n V1 :vert, 2024-01-05, 0d\n\
             W :vert, 2024-02-20, 0d\n V2 :vert, 2024-01-05, 0d\n",
        );
        let out = render(&g, &Options::ASCII);
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines[0].contains("V0") && lines[0].contains('W'), "{out}");
        assert_eq!(lines[1].trim(), "V1", "{out}");
        assert_eq!(lines[2].trim(), "V2", "{out}");
        assert_eq!(lines[0].find("V0"), lines[2].find("V2"), "{out}");
        // Many names at one date each take a line, found without rescanning the lines.
        let mut src = "gantt\n dateFormat YYYY-MM-DD\n section A\n".to_owned();
        for i in 0..3_000 {
            src.push_str(&format!(" V{i} :vert, 2024-01-05, 0d\n"));
        }
        let out = render(&mermaid(&src), &Options::ASCII);
        assert!(out.lines().filter(|l| l.trim().starts_with('V')).count() >= 3_000);
    }

    /// One long task name does not pad every row to its width; the chart stays lined up with
    /// the other rows.
    #[test]
    fn padding_is_bounded() {
        let mut src = format!(
            "gantt\n dateFormat YYYY-MM-DD\n section A\n {} :l, 2024-01-01, 10d\n",
            "x".repeat(10_000)
        );
        for i in 0..100 {
            src.push_str(&format!(" t{i} :t{i}, 2024-01-01, 5d\n"));
        }
        let out = render(&mermaid(&src), &Options::ASCII);
        assert!(out.len() < 10_000 + 110 * 400, "{}", out.len());
        let x = MAX_ALIGNMENT_PADDING as usize + 2;
        let row = out.lines().find(|l| l.starts_with("  t0 ")).unwrap();
        assert_eq!(row.find('#'), Some(x), "{row}");
        let rule = out
            .lines()
            .find(|l| !l.trim().is_empty() && l.trim().chars().all(|c| c == '-' || c == '+'))
            .unwrap();
        assert_eq!(rule.len() - rule.trim_start().len(), x, "{rule}");
    }

    #[test]
    fn closed_dates_are_dotted() {
        // A's row is empty on the closed day, which B's span covers.
        let src = "@startgantt\nProject starts 2026-01-05\n2026-01-07 is closed\n\
                   [A] lasts 1 day\n[B] starts 2026-01-09 and lasts 1 day\n@endgantt\n";
        let (diagram, d) = crate::plantuml::parse(src).lower();
        assert!(d.is_empty(), "{d:?}");
        let crate::diagram::Diagram::Gantt(g) = diagram else {
            panic!("not a gantt");
        };
        let out = render(&g, &Options::UNICODE);
        assert!(out.contains('·'), "{out}");
    }
}
