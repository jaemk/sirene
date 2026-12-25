//! Sequence diagrams as text (MSEQ-4).

use super::canvas::{Canvas, DOWN, Glyph, Line, UP, glyph};
use super::{Charset, Options, draw_box, draw_lines, mathtext, padding, title_over, width};
use crate::flowchart::Delim;
use crate::layout::Rect;
use crate::sequence::layout::{self, Placed, Sizes, Spacing};
use crate::sequence::{
    BlockKind, Event, Head, LineStyle, Message, Note, NoteSide, ParticipantKind, Sequence,
};

const SPACING: Spacing = Spacing {
    margin: 0.0,
    col_gap: 3.0,
    label_pad: 1.0,
    label_gap: 0.0,
    arrow_h: 1.0,
    row_gap: 1.0,
    self_w: 3.0,
    self_h: 1.0,
    // Lifelines sit mid-cell, so this leaves one blank cell beside a note.
    note_gap: 1.5,
    frame_pad: 2.0,
    frame_top: 0.0,
    divider_h: 0.0,
    frame_end: 1.0,
    bar_w: 0.0,
    group_pad: 2.0,
    // The title goes on the group's top border.
    group_title_h: 0.0,
};

fn c(v: f32) -> i32 {
    v.floor() as i32
}

fn text_w(lines: &[String]) -> i32 {
    lines.iter().map(|l| width(l)).max().unwrap_or(0)
}

/// A message's label, after its `autonumber` number.
fn label(m: &Message) -> Vec<String> {
    let mut lines = m.text.clone();
    if let Some(n) = m.number {
        match lines.first_mut() {
            Some(first) if !first.is_empty() => *first = format!("{n}. {first}"),
            Some(first) => *first = format!("{n}."),
            None => lines.push(format!("{n}.")),
        }
    }
    if lines.iter().all(String::is_empty) {
        lines.clear();
    }
    lines
}

/// `text` after `lead`, its other lines as far in as its first.
fn hang(lead: &str, text: &str) -> Vec<String> {
    let indent = padding(0, width(lead));
    text.split('\n')
        .enumerate()
        .map(|(i, l)| format!("{}{l}", if i == 0 { lead } else { &indent }))
        .collect()
}

/// A block's tab: its keyword and label; none for `rect`.
fn tab(kind: BlockKind, label: &str) -> Vec<String> {
    if kind == BlockKind::Rect {
        return Vec::new();
    }
    match kind.tab(label) {
        (name, after) if after.is_empty() => hang("", &name),
        (name, after) => {
            // The label goes on after the name's last line.
            let mut lines = hang("", &name);
            let last = lines.pop().unwrap_or_default();
            lines.extend(hang(&format!("{last} "), &after));
            lines
        }
    }
}

/// Rows a `||N||` space of `px` pixels takes: one per 20, at least one.
fn space_rows(px: Option<u32>) -> i32 {
    px.map_or(1, |n| (n.saturating_add(10) / 20).max(1) as i32)
}

fn divider(label: &str) -> Vec<String> {
    if label.is_empty() {
        Vec::new()
    } else {
        hang("[", &format!("{label}]"))
    }
}

/// A header's width (odd, so it centers on its lifeline) and height.
fn header_size(kind: ParticipantKind, lines: &[String]) -> (i32, i32) {
    let (w, h) = match kind {
        ParticipantKind::Hidden => (1, 0),
        ParticipantKind::Actor => (text_w(lines).max(3), lines.len() as i32 + 3),
        _ => (text_w(lines) + 4, lines.len() as i32 + 2),
    };
    (w | 1, h)
}

/// The circle of a central connection (`()`), on the lifeline.
const CIRCLE: Glyph = glyph('○', 'o');

fn head_glyph(head: Head, rightward: bool) -> Option<Glyph> {
    match (head, rightward) {
        (Head::None, _) => None,
        (Head::Filled, true) => Some(glyph('►', '>')),
        (Head::Filled, false) => Some(glyph('◄', '<')),
        (Head::Open, true) => Some(glyph('>', '>')),
        (Head::Open, false) => Some(glyph('<', '<')),
        (Head::Cross, _) => Some(glyph('×', 'x')),
        (Head::HalfTop | Head::StickTop, true) | (Head::HalfBottom | Head::StickBottom, false) => {
            Some(glyph('\\', '\\'))
        }
        (Head::HalfTop | Head::StickTop, false) | (Head::HalfBottom | Head::StickBottom, true) => {
            Some(glyph('/', '/'))
        }
    }
}

/// A note `w` cells wide, one blank cell from the lifelines in `cols` it is beside, or
/// reaching one cell past those it is over.
fn note_rect(note: &Note, cols: &[i32], w: i32, y: i32, h: i32) -> Rect {
    let first = note.participants.first().map_or(0, |&p| cols[p]);
    let last = note.participants.last().map_or(0, |&p| cols[p]);
    let (lo, hi) = (first.min(last), first.max(last));
    let (x, w) = match note.side {
        NoteSide::Left => (lo - 1 - w, w),
        NoteSide::Right => (lo + 2, w),
        NoteSide::Over if lo == hi => (lo - (w - 1) / 2, w),
        NoteSide::Over => {
            let span = hi - lo + 5;
            let nw = w.max(span);
            (lo - 2 - (nw - span) / 2, nw)
        }
    };
    Rect::new(x, y, w, h)
}

/// Draws a header with its top-left at `(x, y)`.
fn header(canvas: &mut Canvas, kind: ParticipantKind, lines: &[String], x: i32, y: i32, w: i32) {
    if kind == ParticipantKind::Hidden {
        return;
    }
    if kind == ParticipantKind::Actor {
        let mid = x + w / 2;
        canvas.clear(x, y, x + w - 1, y + 2 + lines.len() as i32);
        canvas.text(mid, y, "o");
        canvas.text(mid - 1, y + 1, "/|\\");
        canvas.text(mid - 1, y + 2, "/ \\");
        draw_lines(canvas, lines, x, w, y + 3);
    } else {
        // The lifeline joins the border, so only the inside is cleared.
        let r = Rect::new(x, y, w, lines.len() as i32 + 2);
        canvas.clear(r.x + 1, r.y + 1, r.right() - 1, r.bottom() - 1);
        draw_box(canvas, r, Line::Light);
        draw_lines(canvas, lines, x + 1, w - 2, y + 1);
    }
}

/// Renders `seq` as text (MSEQ-4).
pub fn render(seq: &Sequence, options: &Options) -> String {
    // A line with a formula is as many rows as the formula has (LEMB-4).
    let rows = |lines: &[String]| match seq.math {
        Some(delim) => mathtext::text_rows(lines, delim, options.charset),
        None => lines.to_vec(),
    };
    // A block's tab and a divider read the diagram's delimiters. The positions only PlantUML has
    // (a separator, a delay, a group's title) read its formula tags and no other delimiters.
    let tags = seq.math.filter(|d| *d == Delim::Latex);
    // The lines of `text`, each with a space on both sides.
    let spaced = |text: &str| -> Vec<String> {
        let lines: Vec<String> = text.split('\n').map(|l| format!(" {l} ")).collect();
        match tags {
            Some(delim) => mathtext::text_rows(&lines, delim, options.charset),
            None => lines,
        }
    };
    // A stereotype (`«service»`) is written `<<service>>` in plain ASCII.
    let plain = |l: &String| match options.charset {
        Charset::Ascii => l.replace('«', "<<").replace('»', ">>"),
        _ => l.clone(),
    };
    let names: Vec<Vec<String>> = seq
        .participants
        .iter()
        .map(|p| rows(&p.label.iter().map(plain).collect::<Vec<_>>()))
        .collect();
    let headers: Vec<(i32, i32)> = seq
        .participants
        .iter()
        .zip(&names)
        .map(|(p, name)| header_size(p.kind, name))
        .collect();
    let labels: Vec<Vec<String>> = seq
        .events
        .iter()
        .map(|e| match e {
            Event::Message(m) => rows(&label(m)),
            Event::Note(n) if seq.math == Some(Delim::Latex) => {
                mathtext::note_rows(&n.text, options.charset)
            }
            Event::Note(n) => rows(&n.text),
            Event::Start(b) => rows(&tab(b.kind, &b.label)),
            Event::Divider(d) => rows(&divider(&d.label)),
            Event::Ref { text, .. } => rows(text),
            Event::Separator(t) if !t.is_empty() => spaced(t),
            Event::Delay(Some(t)) if !t.is_empty() => spaced(t),
            _ => Vec::new(),
        })
        .collect();
    let titles: Vec<Option<Vec<String>>> = seq
        .groups
        .iter()
        .map(|g| g.title.as_deref().map(spaced))
        .collect();
    let sizes = Sizes {
        headers: headers.iter().map(|&(w, h)| (w as f32, h as f32)).collect(),
        events: seq
            .events
            .iter()
            .zip(&labels)
            .map(|(e, l)| {
                let (w, h) = match e {
                    Event::Message(_) => (text_w(l), l.len() as i32),
                    Event::Note(_) => (text_w(l) + 4, l.len() as i32 + 2),
                    Event::Start(..) | Event::Divider(_) => (
                        if text_w(l) > 0 { text_w(l) + 4 } else { 0 },
                        l.len().max(1) as i32,
                    ),
                    Event::Ref { .. } => ((text_w(l) + 4).max(7), l.len() as i32 + 2),
                    Event::Separator(_) => (
                        if l.is_empty() { 0 } else { text_w(l) + 4 },
                        l.len().max(1) as i32,
                    ),
                    Event::Delay(_) => (text_w(l), l.len().max(1) as i32),
                    Event::Space(px) => (0, space_rows(*px)),
                    _ => (0, 0),
                };
                (w as f32, h as f32)
            })
            .collect(),
        title_h: 0.0,
        // A title's first row is on the group's border, the rest below it.
        group_title_h: titles
            .iter()
            .flatten()
            .map(|r| r.len().saturating_sub(1) as f32)
            .fold(0.0, f32::max),
        groups: titles
            .iter()
            .map(|t| t.as_ref().map_or(0, |r| text_w(r) + 2) as f32)
            .collect(),
    };
    let phase = crate::profile::Phase::start("ascii.sequence.layout");
    let l = layout::layout(seq, &sizes, &SPACING);
    drop(phase);
    let phase = crate::profile::Phase::start("ascii.sequence.lifelines");
    let header_h = c(l.header_h);
    let cols: Vec<i32> = l.x.iter().map(|&x| c(x)).collect();
    // A cell to spare: notes are placed by lifeline cell, which can differ from the layout's
    // by one.
    // Without footers, the lifelines' last row is the bottom one.
    let foot = i32::from(seq.hide_footbox);
    let mut canvas = Canvas::new(c(l.width) + 2, c(l.height) + foot);

    // Groups behind everything; their right and bottom edges are exclusive.
    let group_rect =
        |g: &layout::GroupBox| Rect::new(c(g.x0), c(g.y0), c(g.x1) - c(g.x0), c(g.y1) - c(g.y0));
    for g in &l.groups {
        draw_box(&mut canvas, group_rect(g), Line::Dotted);
    }

    // Lifelines, heavy where a participant is active and dotted through delays.
    let delays: Vec<(i32, i32)> = l
        .events
        .iter()
        .zip(&seq.events)
        .filter_map(|(place, e)| match (place, e) {
            (Placed::Band { y, h }, Event::Delay(_)) => Some((c(*y), c(y + h) - 1)),
            _ => None,
        })
        .collect();
    // Rows in a delay, and each participant's bars, looked up per row below.
    let rows = canvas.height().max(0) as usize;
    let row = |y: i32| usize::try_from(y).ok().filter(|&y| y < rows);
    let mut delayed = vec![false; rows];
    for &(d0, d1) in &delays {
        for y in d0.max(0)..=d1.min(rows as i32 - 1) {
            delayed[y as usize] = true;
        }
    }
    let mut bars_of = vec![Vec::new(); l.x.len()];
    for b in &l.bars {
        if let Some(v) = bars_of.get_mut(b.participant) {
            v.push((c(b.y0), c(b.y1)));
        }
    }
    // Each lifeline's column, rows, and how many bars cover it from a row on, as sorted
    // (row, change) pairs. Drawn row by row, as the canvas is laid out.
    struct Life {
        col: i32,
        y0: i32,
        y1: i32,
        changes: Vec<(i32, i32)>,
        at: usize,
        covered: i32,
    }
    let mut lives: Vec<Life> = Vec::new();
    for (p, &x) in l.x.iter().enumerate() {
        if seq.participants[p].kind == ParticipantKind::Hidden {
            continue;
        }
        let y0 = c(l.head_y[p]) + header_h - 1;
        let y1 = c(l.life_end[p]);
        let mut changes = Vec::new();
        for &(b0, b1) in &bars_of[p] {
            // A bar ending on the lifeline's last row leaves that row light.
            let b1 = if b1 == y1 { b1 - 1 } else { b1 };
            let (b0, b1) = (b0.max(0), b1.min(rows as i32 - 1));
            if b0 <= b1 {
                changes.push((b0, 1));
                changes.push((b1 + 1, -1));
            }
        }
        changes.sort_unstable();
        lives.push(Life {
            col: c(x),
            y0,
            y1,
            changes,
            at: 0,
            covered: 0,
        });
    }
    // Only the rows and columns the canvas keeps (ASCIIR-1 cut).
    lives.retain(|life| (0..canvas.width()).contains(&life.col));
    let top = lives.iter().map(|life| life.y0).min().unwrap_or(0).max(0);
    let bottom = lives
        .iter()
        .map(|life| life.y1)
        .max()
        .unwrap_or(-1)
        .min(canvas.height() - 1);
    for y in top..=bottom {
        let delay = row(y).is_some_and(|r| delayed[r]);
        for life in &mut lives {
            if y < life.y0 || y > life.y1 {
                continue;
            }
            while let Some(&(at, change)) = life.changes.get(life.at)
                && at <= y
            {
                life.covered += change;
                life.at += 1;
            }
            let active = row(y).is_some() && life.covered > 0;
            let line = if delay {
                Line::Dotted
            } else if active {
                Line::Heavy
            } else {
                Line::Light
            };
            let bits = if y > life.y0 { UP } else { 0 } | if y < life.y1 { DOWN } else { 0 };
            canvas.add(life.col, y, bits, line);
        }
    }
    drop(phase);
    let phase = crate::profile::Phase::start("ascii.sequence.events");

    // Frames, inner ones last so their tabs show.
    for f in l.frames.iter().rev() {
        let Event::Start(block) = &seq.events[f.event] else {
            continue;
        };
        let line = if block.kind == BlockKind::Rect {
            Line::Dotted
        } else {
            Line::Light
        };
        let (x0, x1) = (c(f.x0), c(f.x1));
        let r = Rect::new(x0, c(f.y0), x1 - x0 + 1, c(f.y1) - c(f.y0) + 1);
        draw_box(&mut canvas, r, line);
        for (i, row) in labels[f.event].iter().enumerate() {
            canvas.text(x0 + 2, r.y + i as i32, row);
        }
        for &(k, y) in &f.dividers {
            canvas.hline(x0, x1, c(y), Line::Dotted);
            if let Event::Divider(_) = &seq.events[k] {
                for (i, row) in labels[k].iter().enumerate() {
                    canvas.text(x0 + 2, c(y) + i as i32, row);
                }
            }
        }
    }

    // Messages and notes.
    for (k, place) in l.events.iter().enumerate() {
        match (*place, &seq.events[k]) {
            (Placed::Message { x0, x1, y, label_y }, Event::Message(m)) => {
                let line = match m.arrow.line {
                    LineStyle::Solid => Line::Light,
                    LineStyle::Dotted => Line::Dotted,
                };
                let (x0, x1, row) = (c(x0), c(x1), c(y));
                let lines = &labels[k];
                if m.from == m.to {
                    let end = x0 + c(SPACING.self_w);
                    let bottom = row + c(SPACING.self_h);
                    canvas.hline(x0, end, row, line);
                    canvas.vline(end, row, bottom, line);
                    canvas.hline(x0, end, bottom, line);
                    if let Some(g) = head_glyph(m.arrow.head, false) {
                        let at = if m.arrow.reversed { row } else { bottom };
                        canvas.arrow(x0 + 1, at, g);
                    }
                    for (circle, y) in m.circles.into_iter().zip([row, bottom]) {
                        if circle {
                            canvas.arrow(x0, y, CIRCLE);
                        }
                    }
                    for (i, t) in lines.iter().enumerate() {
                        canvas.text(x0 + 2, c(label_y) + i as i32, t);
                    }
                } else {
                    let rightward = x1 > x0;
                    let step = if rightward { 1 } else { -1 };
                    // Up to the lifeline a head points at, not into it.
                    let at_start = m.arrow.both || m.arrow.reversed;
                    let start = if at_start { x0 + step } else { x0 };
                    let end = if m.arrow.reversed { x1 } else { x1 - step };
                    canvas.hline(start.min(end), start.max(end), row, line);
                    if !m.arrow.reversed
                        && let Some(g) = head_glyph(m.arrow.head, rightward)
                    {
                        canvas.arrow(x1 - step, row, g);
                    }
                    for (circle, x) in m.circles.into_iter().zip([x0, x1]) {
                        if circle {
                            canvas.arrow(x, row, CIRCLE);
                        }
                    }
                    if at_start && let Some(g) = head_glyph(m.arrow.head, !rightward) {
                        canvas.arrow(x0 + step, row, g);
                    }
                    let left = x0.min(x1);
                    let w = (x1 - x0).abs();
                    draw_lines(&mut canvas, lines, left + 1, w - 1, c(label_y));
                }
            }
            (Placed::Note { y, h, .. }, Event::Note(note)) => {
                let r = note_rect(note, &cols, sizes.events[k].0 as i32, c(y), h as i32);
                canvas.clear(r.x, r.y, r.right(), r.bottom());
                draw_box(&mut canvas, r, Line::Light);
                draw_lines(&mut canvas, &labels[k], r.x + 1, r.w - 2, r.y + 1);
            }
            (Placed::Note { y, h, .. }, Event::Ref { participants, .. }) => {
                let over = Note::new(NoteSide::Over, participants.clone(), Vec::new());
                let r = note_rect(&over, &cols, sizes.events[k].0 as i32, c(y), h as i32);
                canvas.clear(r.x, r.y, r.right(), r.bottom());
                draw_box(&mut canvas, r, Line::Light);
                canvas.text(r.x + 2, r.y, "ref");
                draw_lines(&mut canvas, &labels[k], r.x + 1, r.w - 2, r.y + 1);
            }
            (Placed::Band { y, .. }, Event::Separator(_)) => {
                let w = c(l.width) + 1;
                canvas.hline(0, w - 1, c(y), Line::Double);
                draw_lines(&mut canvas, &labels[k], 0, w, c(y));
            }
            (Placed::Band { y, .. }, Event::Delay(_)) => {
                draw_lines(&mut canvas, &labels[k], 0, c(l.width) + 1, c(y));
            }
            _ => {}
        }
    }

    // Headers at the top (or where created) and again at the bottom.
    for (p, part) in seq.participants.iter().enumerate() {
        let (w, h) = headers[p];
        let x = c(l.x[p]) - w / 2;
        header(
            &mut canvas,
            part.kind,
            &names[p],
            x,
            c(l.head_y[p]) + header_h - h,
            w,
        );
        if l.destroyed[p] {
            canvas.arrow(c(l.x[p]), c(l.life_end[p]), glyph('×', 'X'));
        } else if !seq.hide_footbox {
            header(&mut canvas, part.kind, &names[p], x, c(l.footer_y), w);
        }
    }

    // Group titles on their top border.
    for g in &l.groups {
        if let Some(rows) = &titles[g.group] {
            let r = group_rect(g);
            draw_lines(&mut canvas, rows, r.x, r.w, r.y);
        }
    }

    drop(phase);
    let phase = crate::profile::Phase::start("ascii.sequence.text");
    let body = canvas.render(options.charset);
    drop(phase);
    let cache = mathtext::Rows::new(options.charset);
    match title_over(&cache, seq.title.as_deref(), tags, c(l.width) + 1) {
        Some(title) => format!("{title}\n{body}"),
        None => body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        let three = Some(crate::sequence::Number::whole(3));
        let m = |text: &[&str], number| Message {
            number,
            ..Message::new(
                0,
                1,
                crate::sequence::Arrow::parse("->>").unwrap(),
                text.iter().map(|s| (*s).to_owned()).collect(),
            )
        };
        assert_eq!(label(&m(&["hi"], three)), ["3. hi"]);
        assert_eq!(label(&m(&[], three)), ["3."]);
        assert!(label(&m(&[""], None)).is_empty());
        assert_eq!(tab(BlockKind::Loop, ""), ["loop"]);
        assert_eq!(tab(BlockKind::Alt, "ok"), ["alt [ok]"]);
        assert_eq!(tab(BlockKind::Alt, "one\ntwo"), ["alt [one", "    two]"]);
        assert_eq!(
            tab(BlockKind::Group, "a\nbc [d\ne]"),
            ["a", "bc [d", "   e]"]
        );
        assert!(tab(BlockKind::Rect, "red").is_empty());
        assert!(divider("").is_empty());
        assert_eq!(divider("one\ntwo"), ["[one", " two]"]);
        assert_eq!(
            header_size(ParticipantKind::Participant, &["ab".to_owned()]),
            (7, 3)
        );
        assert_eq!(
            header_size(ParticipantKind::Actor, &["a".to_owned()]),
            (3, 4)
        );
    }

    /// A drawing cut to the canvas still has its lifelines and messages in the kept rows;
    /// rows past the cut are not drawn.
    #[test]
    fn a_cut_drawing_draws_the_kept_rows() {
        let n = 600;
        let mut src = "sequenceDiagram\n".to_owned();
        for i in 0..n {
            src.push_str(&format!("participant P{i}\n"));
        }
        for _ in 0..n {
            src.push_str(&format!("P0->>P{}: m\n", n - 1));
        }
        let (seq, d) = crate::sequence::parse(&src).lower();
        assert!(d.is_empty(), "{d:?}");
        let out = render(&seq, &Options::ASCII);
        let lines: Vec<&str> = out.lines().collect();
        let (last, body) = lines.split_last().unwrap();
        assert!(last.starts_with("... cut off"), "{last}");
        // Every participant's lifeline reaches the last kept rows, each crossed by a message
        // there or running on.
        let tail = &body[body.len() - 4..];
        for row in tail {
            let marks = row.chars().filter(|c| matches!(c, '|' | '+')).count();
            assert!(marks >= n - 1, "{marks} {row}");
        }
        assert!(tail.iter().any(|r| r.contains("-->") || r.contains("->")));
    }
}
