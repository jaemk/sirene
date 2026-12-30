//! Terminal text rendering of flowcharts (ASCIIR-*).

mod architecture;
mod block;
mod c4;
mod canvas;
mod cynefin;
mod decor;
mod ditaa;
mod equation;
mod eventmodel;
mod gantt;
mod git;
mod info;
mod ishikawa;
mod journey;
mod kanban;
mod mathtext;
mod mindmap;
mod packet;
mod pie;
mod quadrant;
mod radar;
mod railroad;
mod salt;
mod sankey;
mod sequence;
mod timeline;
mod timing;
mod treemap;
mod treeview;
mod venn;
mod wardley;
mod wire;
mod xychart;

// Each diagram type's renderer, for the tests; not part of the documented API. `Diagram::ascii`
// is the entry point.
#[doc(hidden)]
pub use self::{
    architecture::render as architecture, block::render as block, c4::render as c4,
    cynefin::render as cynefin, decor::decorated, ditaa::render as ditaa,
    equation::render as equation, eventmodel::render as eventmodel, gantt::render as gantt,
    git::render as git_graph, info::render as info, ishikawa::render as ishikawa,
    journey::render as journey, kanban::render as kanban, mindmap::render as mindmap,
    packet::render as packet, pie::render as pie, quadrant::render as quadrant,
    radar::render as radar, railroad::render as railroad, salt::render as salt,
    sankey::render as sankey, sequence::render as sequence, timeline::render as timeline,
    timing::render as timing, treemap::render as treemap, treeview::render as treeview,
    venn::render as venn, wardley::render as wardley, wire::render as wire,
    xychart::render as xychart,
};

use unicode_width::UnicodeWidthChar;

use crate::flowchart::record::{Area, Fields, Rule};
use crate::flowchart::{
    Align, Arrow, Delim, Edge, Flowchart, Label, Measure, Node, Record, Row, Shape, Stroke,
    Subgraph, clean, trim_lines,
};
use crate::layout::{self, Config, Point, Rect, Size, Spacing};
use canvas::{Canvas, DOWN, Glyph, LEFT, Line, RIGHT, UP, glyph};
use mathtext::Rows;

/// Characters to draw with (ASCIIR-2).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Charset {
    /// Box-drawing characters. Formulas use only characters that common monospace fonts draw in
    /// one cell (see `math::glyphs`), with `^2` and `_i` scripts and `\/` radicals.
    Unicode,
    /// Only printable ASCII.
    #[default]
    Ascii,
    /// As `Unicode`, and formulas also use mathematical symbols, Unicode super- and subscripts, and
    /// bracket pieces, which some fonts draw wider than one cell.
    UnicodeMath,
}

/// Text rendering options. The default draws printable ASCII, as `sirene ascii` does.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    pub charset: Charset,
}

impl Options {
    /// Printable ASCII only (the default).
    pub const ASCII: Options = Options {
        charset: Charset::Ascii,
    };
    /// Box-drawing characters, as `sirene text` prints.
    pub const UNICODE: Options = Options {
        charset: Charset::Unicode,
    };

    pub const fn new(charset: Charset) -> Options {
        Options { charset }
    }
}

/// Spacing in cells (ASCIIR-8). A `layout::Config`, for the benches and tests; not part of the
/// documented API.
#[doc(hidden)]
pub const CONFIG: Config = Config {
    vertical: Spacing {
        node_gap: 3,
        edge_gap: 0,
        rank_gap: 1,
        track_gap: 1,
        cluster_cross_pad: 2,
        cluster_main_pad: 1,
        port_inset: 1,
        loop_size: 2,
        turn: 0,
        loop_inset: 0,
        loop_gap: 1,
    },
    horizontal: Spacing {
        node_gap: 1,
        edge_gap: 0,
        rank_gap: 2,
        track_gap: 1,
        cluster_cross_pad: 1,
        cluster_main_pad: 2,
        port_inset: 1,
        loop_size: 2,
        turn: 0,
        loop_inset: 0,
        loop_gap: 2,
    },
};

/// Renders `chart` as text (ASCIIR-1), as [`Diagram::ascii`](crate::diagram::Diagram::ascii)
/// does; not part of the documented API.
#[doc(hidden)]
pub fn render(chart: &Flowchart, options: &Options) -> crate::Result<String> {
    // Collapsed subgraphs (FLOWMO-15) are drawn folded into nodes.
    let folded = chart.collapsed();
    if folded.is_some() {
        chart.validate_edge_endpoints()?;
    }
    let chart = folded.as_ref().map_or(chart, |c| &c.chart);
    // Stereotypes (`«interface»`) are written `<<interface>>` in plain ASCII, before layout so
    // boxes fit the wider text.
    let plain = (options.charset == Charset::Ascii)
        .then(|| guillemets_to_ascii(chart))
        .flatten();
    let chart = plain.as_ref().unwrap_or(chart);
    // The formulas set to size the layout are the ones drawn.
    let rows = Rows::new(options.charset);
    let graph = chart.layout_graph(&CellsIn(&rows))?;
    let layout = layout::layout(&graph, &CONFIG)?;
    let _phase = crate::profile::Phase::start("ascii.draw");
    Ok(draw_in(chart, &layout, options, &rows))
}

/// `chart` with `«` and `»` in its text written `<<` and `>>`, or `None` when it has none.
fn guillemets_to_ascii(chart: &Flowchart) -> Option<Flowchart> {
    let has = |s: &str| s.contains(['«', '»']);
    let labels = chart
        .nodes
        .iter()
        .map(|n| &n.label)
        .chain(chart.subgraphs.iter().map(|s| &s.title))
        .chain(chart.notes.iter().map(|n| &n.label))
        .chain(chart.edges.iter().flat_map(|e| {
            [&e.label, &e.start_label, &e.end_label]
                .into_iter()
                .flatten()
        }));
    let rows = chart
        .nodes
        .iter()
        .flat_map(|n| n.sections.iter().flatten())
        .flat_map(|r| &r.cells);
    let fields = (chart.nodes.iter())
        .filter_map(|n| n.record.as_ref())
        .flat_map(|r| r.texts());
    let any = labels
        .chain(fields.map(|(l, _)| l))
        .map(|l| l.text.as_str())
        .chain(rows.map(String::as_str));
    if !any.into_iter().any(has) && !chart.title.as_deref().is_some_and(has) {
        return None;
    }
    let fix = |s: &mut String| {
        if has(s) {
            *s = s.replace('«', "<<").replace('»', ">>");
        }
    };
    let mut chart = chart.clone();
    if let Some(t) = &mut chart.title {
        fix(t);
    }
    for n in &mut chart.nodes {
        fix(&mut n.label.text);
        for cell in n.sections.iter_mut().flatten().flat_map(|r| &mut r.cells) {
            fix(cell);
        }
        for l in n.record.iter_mut().flat_map(|r| r.labels_mut()) {
            fix(&mut l.text);
        }
    }
    for s in &mut chart.subgraphs {
        fix(&mut s.title.text);
    }
    for n in &mut chart.notes {
        fix(&mut n.label.text);
    }
    for e in &mut chart.edges {
        for l in [&mut e.label, &mut e.start_label, &mut e.end_label]
            .into_iter()
            .flatten()
        {
            fix(&mut l.text);
        }
    }
    Some(chart)
}

/// Draws `chart` placed by `layout`, in cells, with the formulas already set in `rows`.
fn draw_in(chart: &Flowchart, layout: &layout::Layout, options: &Options, rows: &Rows) -> String {
    // An endpoint's rect, and whether it is one character that edges stop short of.
    // Nodes first, so a subgraph wins when both have the id.
    let mut ends: std::collections::HashMap<&str, (Rect, bool)> = chart
        .nodes
        .iter()
        .zip(&layout.nodes)
        .map(|(n, &r)| (n.id.as_str(), (r, matches!(frame_of(n), Frame::Glyph(_)))))
        .collect();
    for (s, &r) in chart.subgraphs.iter().zip(&layout.clusters) {
        ends.insert(s.id.as_str(), (r, false));
    }
    let rect_of = |id: &str| -> (Rect, bool) { ends[id] };
    // The layout has no room for the labels of an edge's ends but a loop's, and they may be right
    // of all else.
    let mut w = layout.size.w;
    for (e, route) in chart.edges.iter().zip(&layout.edges) {
        if let Some(route) = route
            && e.stroke != Stroke::Invisible
            && (e.start_label.is_some() || e.end_label.is_some())
            && let Some(path) = Path::new(&route.points)
            && let Some(drawn) = path.outside(rect_of(&e.from).0, rect_of(&e.to).0)
        {
            for (at, text) in end_labels(e, &path, drawn, rows) {
                w = w.max(at.x.saturating_add(width(&text)));
            }
        }
    }
    // Never so wide that rows are cut off for it.
    let most = canvas::MAX_CELLS as i32 / layout.size.h.max(1);
    let mut canvas = Canvas::new(w.min(most.max(layout.size.w)), layout.size.h);

    for (s, r) in chart.subgraphs.iter().zip(&layout.clusters) {
        let line = if s.region { Line::Dotted } else { Line::Light };
        draw_box(&mut canvas, *r, line);
    }
    // Per target and side, where the next note's connector starts: past the node, then past
    // each note on that side the connector's row or column crosses. Notes of one side go
    // outward in order, so each connector spans only the gap before its note.
    let mut starts: std::collections::HashMap<(layout::Item, u8), i32> =
        std::collections::HashMap::new();
    for ((target, note), &r) in chart.placed_notes().zip(&layout.notes) {
        if note.bare {
            draw_lines(&mut canvas, &lines_in(rows, &note.label), r.x, r.w, r.y);
            continue;
        }
        let n = match target {
            layout::Item::Node(i) => layout.nodes[i],
            layout::Item::Cluster(c) => layout.clusters[c],
        };
        let (cx, cy) = (n.x + n.w / 2, n.y + n.h / 2);
        let crosses_row = r.y <= cy && cy <= r.bottom();
        let crosses_column = r.x <= cx && cx <= r.right();
        if r.x > n.right() {
            let from = starts.entry((target, RIGHT)).or_insert(n.right() + 1);
            canvas.hline(*from, r.x - 1, cy, Line::Dotted);
            if crosses_row {
                *from = r.right() + 1;
            }
        } else if r.right() < n.x {
            let to = starts.entry((target, LEFT)).or_insert(n.x - 1);
            canvas.hline(r.right() + 1, *to, cy, Line::Dotted);
            if crosses_row {
                *to = r.x - 1;
            }
        } else if r.y > n.bottom() {
            let from = starts.entry((target, DOWN)).or_insert(n.bottom() + 1);
            canvas.vline(cx, *from, r.y - 1, Line::Dotted);
            if crosses_column {
                *from = r.bottom() + 1;
            }
        } else {
            let to = starts.entry((target, UP)).or_insert(n.y - 1);
            canvas.vline(cx, r.bottom() + 1, *to, Line::Dotted);
            if crosses_column {
                *to = r.y - 1;
            }
        }
        draw_box(&mut canvas, r, Line::Light);
        canvas.glyph(r.right(), r.y, glyph('╮', '.'));
        let note_lines = note_lines_in(rows, &note.label);
        draw_lines(&mut canvas, &note_lines, r.x + 1, r.w - 2, r.y + 1);
    }
    for (n, r) in chart.nodes.iter().zip(&layout.nodes) {
        draw_node_frame(&mut canvas, n, *r, rows);
    }
    let mut pen = Pen::default();
    for (e, route) in chart.edges.iter().zip(&layout.edges) {
        if let Some(route) = route
            && e.stroke != Stroke::Invisible
        {
            draw_edge_in(
                &mut canvas,
                &mut pen,
                e,
                &route.points,
                [rect_of(&e.from), rect_of(&e.to)],
                route.label,
                rows,
            );
        }
    }
    pen.flush(&mut canvas);
    for (n, r) in chart.nodes.iter().zip(&layout.nodes) {
        draw_node_text_in(&mut canvas, n, *r, rows);
    }
    for (e, route) in chart.edges.iter().zip(&layout.edges) {
        let label = route.as_ref().and_then(|r| r.label).zip(e.label.as_ref());
        if let Some((r, l)) = label
            && e.stroke != Stroke::Invisible
        {
            draw_lines(&mut canvas, &lines_in(rows, l), r.x, r.w, r.y);
        }
    }
    for (s, r) in chart.subgraphs.iter().zip(&layout.titles) {
        if let Some(r) = r {
            draw_title(&mut canvas, &title_rows(rows, s), r.x, r.y);
        }
    }

    let body = canvas.render(options.charset);
    // Centered over the columns kept, so a cut drawing's title stays small.
    let w = layout.size.w.min(canvas.width());
    match title_over(rows, chart.title.as_deref(), chart.title_formulas(), w) {
        Some(title) => format!("{title}\n{body}"),
        None => body,
    }
}

/// The most spaces before a title's lines, all together: a title of many lines over a wide
/// drawing stays in proportion to its text.
const MAX_TITLE_PADDING: usize = 1 << 20;

/// A diagram's title as rows over a drawing `w` columns wide, each line centered over the drawing
/// or over the title's widest line, with the formulas and markup of `delim` read; `None` without
/// a title.
fn title_over(rows: &Rows, text: Option<&str>, delim: Option<Delim>, w: i32) -> Option<String> {
    let text = trim_lines(text?);
    if text.is_empty() {
        return None;
    }
    let lines: Vec<String> = match delim {
        Some(delim) => {
            let label = Label {
                text,
                delim,
                ..Label::default()
            };
            lines_in(rows, &label)
        }
        None => text.split('\n').map(str::to_owned).collect(),
    };
    let widest = lines.iter().map(|l| width(l)).max().unwrap_or(0);
    let most = MAX_TITLE_PADDING / lines.len().max(1);
    let mut out = String::new();
    for l in &lines {
        let pad = (w.max(widest) - width(l)).max(0) as usize / 2;
        out.push_str(&" ".repeat(pad.min(most)));
        out.push_str(l.trim_end());
        out.push('\n');
    }
    Some(out)
}

/// Sizes in terminal cells, with the formulas set so far in `Rows`, for the one render that
/// measures and then draws.
struct CellsIn<'a>(&'a Rows);

impl Measure for CellsIn<'_> {
    fn node(&self, node: &Node) -> Size {
        if let Some(record) = &node.record {
            let (w, h) = record_fields(record, self.0).0.size();
            return Size::new(w as i32 + 2, h as i32 + 2);
        }
        let lines = title_lines(node, self.0);
        let w = lines.iter().map(|l| width(l)).max().unwrap_or(0);
        let h = lines.len() as i32;
        if !node.sections.is_empty() {
            let rows: Vec<Vec<String>> = node
                .sections
                .iter()
                .map(|s| section_lines(self.0, node, s))
                .collect();
            let rw = rows.iter().flatten().map(|l| width(l)).max().unwrap_or(0);
            let rh: i32 = rows.iter().map(|s| s.len() as i32 + 1).sum();
            // An untitled node's first section has no rule of its own: the top border.
            let first = i32::from(node.untitled());
            return Size::new(w.max(rw) + 4, h + 2 + rh - first);
        }
        match frame_of(node) {
            Frame::Glyph(_) => Size::new(1, 1),
            Frame::Bar => Size::new(5, 1),
            Frame::Text => Size::new(w.max(1), h),
            Frame::Framed => Size::new(w + 6, h + 2),
            Frame::Cylinder => Size::new(w + 4, h + 3),
            Frame::Collapsed => Size::new((w + 4).max(7), h + 4),
            _ => Size::new(w + 4, h + 2),
        }
    }

    fn edge_label(&self, label: &Label) -> Option<Size> {
        let lines = lines_in(self.0, label);
        let w = lines.iter().map(|l| width(l)).max().unwrap_or(0);
        (w > 0).then(|| Size::new(w, lines.len() as i32))
    }

    /// The label, and the cell of the line it is beside. The labels at the ends of other edges have
    /// no room of their own.
    fn loop_end_label(&self, label: &Label) -> Size {
        let lines = end_lines(self.0, label);
        let w = lines.iter().map(|l| width(l)).max().unwrap_or(0);
        if w == 0 {
            return Size::default();
        }
        Size::new(w + 1, lines.len() as i32 + 1)
    }

    /// The title and a space on each side, on the top border.
    fn subgraph_title(&self, subgraph: &Subgraph) -> Size {
        let t = title_rows(self.0, subgraph);
        if t.iter().all(|r| r.is_empty()) {
            Size::default()
        } else {
            let w = t.iter().map(|r| width(r)).max().unwrap_or(0);
            Size::new(w + 2, t.len() as i32)
        }
    }

    fn note(&self, label: &Label) -> Size {
        let lines = lines_in(self.0, label);
        let w = lines.iter().map(|l| width(l)).max().unwrap_or(0);
        Size::new(w + 4, lines.len() as i32 + 2)
    }

    /// The label's lines start below the top border; each section's rows below its rule.
    fn row(&self, node: &Node, row: usize) -> Option<i32> {
        let title = title_lines(node, self.0).len();
        if row < title {
            return Some(1 + row as i32);
        }
        let mut y = if node.untitled() { 0 } else { 1 + title as i32 };
        let mut k = row - title;
        let delim = node.label.delim;
        if node.sections.iter().flatten().any(|r| {
            r.cells
                .iter()
                .any(|c| crate::flowchart::formula::has(&clean(c), delim))
        }) {
            // A row with a formula is several lines: the port is on its middle one.
            for section in &node.sections {
                let blocks = section_blocks(self.0, node, section);
                if let Some(b) = blocks.get(k) {
                    let above: usize = blocks[..k].iter().map(Vec::len).sum();
                    return Some(y + 1 + (above + b.len().saturating_sub(1) / 2) as i32);
                }
                k -= section.len();
                y += 1 + blocks.iter().map(Vec::len).sum::<usize>() as i32;
            }
            return None;
        }
        for section in &node.sections {
            if k < section.len() {
                return Some(y + 1 + k as i32);
            }
            k -= section.len();
            y += 1 + section.len() as i32;
        }
        None
    }

    /// Every line's middle in one pass, as `row` numbers them: a table with a nested value per
    /// row asks for each row once per edge.
    fn rows(&self, node: &Node) -> Option<Vec<i32>> {
        let title = title_lines(node, self.0).len();
        let mut out: Vec<i32> = (0..title).map(|row| 1 + row as i32).collect();
        let mut y = if node.untitled() { 0 } else { 1 + title as i32 };
        let delim = node.label.delim;
        let formulas = node.sections.iter().flatten().any(|r| {
            r.cells
                .iter()
                .any(|c| crate::flowchart::formula::has(&clean(c), delim))
        });
        for section in &node.sections {
            if formulas {
                let blocks = section_blocks(self.0, node, section);
                let mut above = 0;
                for b in blocks.iter().take(section.len()) {
                    out.push(y + 1 + (above + b.len().saturating_sub(1) / 2) as i32);
                    above += b.len();
                }
                y += 1 + blocks.iter().map(Vec::len).sum::<usize>() as i32;
            } else {
                out.extend((0..section.len()).map(|k| y + 1 + k as i32));
                y += 1 + section.len() as i32;
            }
        }
        Some(out)
    }

    fn fields(&self, node: &Node) -> Vec<(i32, i32)> {
        let Some(record) = &node.record else {
            return Vec::new();
        };
        let size = self.node(node);
        let fields = record_fields(record, self.0).0;
        let areas = fields.place(inside(Rect::new(0, 0, size.w, size.h))).0;
        areas
            .iter()
            .map(|a| ((a.x + a.w / 2.0) as i32, (a.y + a.h / 2.0) as i32))
            .collect()
    }
}

/// The cells inside the border of `r`.
fn inside(r: Rect) -> Area {
    Area {
        x: r.x as f32 + 1.0,
        y: r.y as f32 + 1.0,
        w: r.w as f32 - 2.0,
        h: r.h as f32 - 2.0,
    }
}

/// The fields of `record` with their sizes in cells, a space on each side of the text, and the
/// lines of each text field.
fn record_fields(record: &Record, rows: &Rows) -> (Fields, Vec<Vec<String>>) {
    let texts = record.texts();
    let lines: Vec<Vec<String>> = texts.iter().map(|(l, _)| lines_in(rows, l)).collect();
    let sizes: Vec<(f32, f32)> = lines
        .iter()
        .map(|l| {
            let w = l.iter().map(|l| width(l)).max().unwrap_or(0);
            (w as f32 + 2.0, l.len() as f32)
        })
        .collect();
    (Fields::new(record, &sizes, 1.0), lines)
}

/// The columns a drawing takes in a terminal: its widest line, measured as it was drawn.
///
/// ```
/// assert_eq!(sirene_core::ascii::columns("ab\n┌─┐\n名前\n"), 4);
/// ```
pub fn columns(drawing: &str) -> usize {
    drawing
        .lines()
        .map(|l| width(l).max(0) as usize)
        .max()
        .unwrap_or(0)
}

/// The columns `Canvas::text` gives `s`: each character's own width, so emoji sequences that
/// a string width would join measure as drawn.
fn width(s: &str) -> i32 {
    s.chars().map(cell_width).sum()
}

/// The most spaces added to line one row up with the others (ASCIIR-1), so one long label
/// cannot multiply the output by the number of rows. Labels are kept whole.
const MAX_ALIGNMENT_PADDING: i32 = 256;

/// The spaces that pad `used` columns out to `to`, at most [`MAX_ALIGNMENT_PADDING`].
fn padding(used: i32, to: i32) -> String {
    " ".repeat((to - used).clamp(0, MAX_ALIGNMENT_PADDING) as usize)
}

/// What a control character in label text is shown as (ASCIIR-2), as flowchart labels already
/// clean them.
const CONTROL: char = ' ';

/// The columns `c` takes as drawn: a control character other than a line break is shown as
/// [`CONTROL`], so it takes one.
fn cell_width(c: char) -> i32 {
    match c {
        '\n' => 0,
        c if c.is_control() => 1,
        c => UnicodeWidthChar::width(c).unwrap_or(0) as i32,
    }
}

/// `drawing` with each control character other than a line break (C0, DEL, and C1, as in
/// label text) replaced by [`CONTROL`], so a label cannot send terminal escape sequences
/// (ASCIIR-2). Renderers measure these characters as one column, so alignment is kept.
pub(crate) fn sanitize(drawing: String) -> String {
    if !drawing.chars().any(|c| c != '\n' && c.is_control()) {
        return drawing;
    }
    drawing
        .chars()
        .map(|c| {
            if c != '\n' && c.is_control() {
                CONTROL
            } else {
                c
            }
        })
        .collect()
}

/// Display lines of a label, with markdown emphasis markers dropped (ASCIIR-3). A line with a
/// `$$...$$` formula is as many rows as the formula has (LEMB-4), set in `rows` (once each).
fn lines_in(rows: &Rows, label: &Label) -> Vec<String> {
    let lines = mathtext::rows(rows, label).unwrap_or_else(|| label.lines());
    if label.listed() {
        return mathtext::left(mathtext::bullets(lines, rows.charset()));
    }
    lines
}

/// The rows of a note: PlantUML aligns them at their left.
fn note_lines_in(rows: &Rows, label: &Label) -> Vec<String> {
    let lines = lines_in(rows, label);
    if label.delim == Delim::Latex {
        return mathtext::left(lines);
    }
    lines
}

/// The rows of a subgraph's title: a row for each line, or as many as a line's formula has.
fn title_rows(rows: &Rows, s: &Subgraph) -> Vec<String> {
    lines_in(rows, &s.title_label())
}

/// Writes the rows of a subgraph's title from `(x, y)`, the first on the border and the others
/// below it, with a space on each side and each centered on the widest.
fn draw_title(canvas: &mut Canvas, rows: &[String], x: i32, y: i32) {
    let w = rows.iter().map(|r| width(r)).max().unwrap_or(0);
    if w > 0 {
        let rows: Vec<String> = rows.iter().map(|r| format!(" {r} ")).collect();
        draw_lines(canvas, &rows, x, w + 2, y);
    }
}

/// The lines of a compartment node's title or an end of an edge: the label's rows when it has a
/// formula, else its text lines (LEMB-1, LEMB-2).
fn plantuml_lines(rows: &Rows, label: &Label) -> Vec<String> {
    lines_in(rows, label)
}

/// A compartment's rows, each as the lines it takes: one, or several for a PlantUML row with a
/// formula in a cell (LANGS-3).
fn section_blocks(cache: &Rows, node: &Node, rows: &[Row]) -> Vec<Vec<String>> {
    if let Some(blocks) = mathtext::section_rows(cache, rows, node.label.delim) {
        return blocks;
    }
    text_lines(rows, node.label.delim)
        .into_iter()
        .map(|l| vec![l])
        .collect()
}

/// The lines of a compartment of `node`.
fn section_lines(cache: &Rows, node: &Node, rows: &[Row]) -> Vec<String> {
    section_blocks(cache, node, rows)
        .into_iter()
        .flatten()
        .collect()
}

/// A compartment's rows with their cells padded into columns (LANGS-3).
fn text_lines(rows: &[Row], delim: Delim) -> Vec<String> {
    // A cell without its PlantUML markup.
    let clean = |c: &str| -> String {
        let runs = delim.runs(&clean(c));
        runs.into_iter().map(|s| s.text).collect()
    };
    let mut cols: Vec<i32> = Vec::new();
    for row in rows {
        for (k, c) in row.cells.iter().enumerate() {
            let w = width(&clean(c));
            match cols.get_mut(k) {
                Some(x) => *x = (*x).max(w),
                None => cols.push(w),
            }
        }
    }
    rows.iter()
        .map(|row| {
            let mut line = String::new();
            for (k, c) in row.cells.iter().enumerate() {
                let c = clean(c);
                if cols[k] == 0 {
                    continue;
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(&c);
                line.push_str(&" ".repeat((cols[k] - width(&c)).max(0) as usize));
            }
            line.trim_end().to_owned()
        })
        .collect()
}

/// Writes `lines` centered in the columns `x..x+w`, from row `y`.
fn draw_lines(canvas: &mut Canvas, lines: &[String], x: i32, w: i32, y: i32) {
    for (i, l) in lines.iter().enumerate() {
        canvas.text(x + (w - width(l)) / 2, y + i as i32, l);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Frame {
    Plain,
    Rounded,
    Round,
    Double,
    Diamond,
    Hexagon,
    Odd,
    LeanRight,
    LeanLeft,
    TrapBottom,
    TrapTop,
    Framed,
    Cylinder,
    /// A collapsed subgraph: rounded, with a dotted rule and three dots under the label.
    Collapsed,
    Text,
    /// One character and no label.
    Glyph(Glyph),
    /// A heavy bar along the rect's long side, and no label.
    Bar,
}

/// A node's frame: its shape's, except that an unlabeled diamond (a state diagram's choice) is
/// one character.
fn frame_of(node: &Node) -> Frame {
    if node.shape == Shape::Diamond && node.label.text.is_empty() {
        Frame::Glyph(glyph('◇', '?'))
    } else {
        frame(node.shape)
    }
}

fn frame(shape: Shape) -> Frame {
    match shape {
        Shape::Rounded => Frame::Rounded,
        Shape::SmallCircle | Shape::FilledCircle => Frame::Glyph(glyph('●', '*')),
        Shape::FramedCircle => Frame::Glyph(glyph('◉', '@')),
        // Mermaid's `crossedCircle` clears the label.
        Shape::CrossedCircle => Frame::Glyph(glyph('⊗', 'x')),
        Shape::Fork => Frame::Bar,
        Shape::Stadium | Shape::Circle | Shape::Ellipse | Shape::UseCase => Frame::Round,
        Shape::DoubleCircle => Frame::Double,
        Shape::Diamond => Frame::Diamond,
        Shape::Hexagon => Frame::Hexagon,
        Shape::Odd => Frame::Odd,
        Shape::LeanRight => Frame::LeanRight,
        Shape::LeanLeft => Frame::LeanLeft,
        Shape::TrapezoidBottom => Frame::TrapBottom,
        Shape::TrapezoidTop => Frame::TrapTop,
        Shape::FramedRect => Frame::Framed,
        Shape::Cylinder | Shape::HorizontalCylinder | Shape::LinedCylinder => Frame::Cylinder,
        Shape::Text => Frame::Text,
        Shape::Collapsed => Frame::Collapsed,
        _ => Frame::Plain,
    }
}

fn draw_box(canvas: &mut Canvas, r: Rect, line: Line) {
    canvas.hline(r.x, r.right(), r.y, line);
    canvas.hline(r.x, r.right(), r.bottom(), line);
    canvas.vline(r.x, r.y, r.bottom(), line);
    canvas.vline(r.right(), r.y, r.bottom(), line);
}

const ROUND: [Glyph; 4] = [
    glyph('╭', '.'),
    glyph('╮', '.'),
    glyph('╰', '\''),
    glyph('╯', '\''),
];
const SLANT: [Glyph; 4] = [
    glyph('╱', '/'),
    glyph('╲', '\\'),
    glyph('╲', '\\'),
    glyph('╱', '/'),
];
const FORWARD: Glyph = glyph('╱', '/');
const BACK: Glyph = glyph('╲', '\\');

fn draw_node_frame(canvas: &mut Canvas, node: &Node, r: Rect, rows: &Rows) {
    let f = frame_of(node);
    match f {
        Frame::Text => return,
        Frame::Glyph(g) => {
            // Over any edge end that reaches the cell.
            canvas.arrow(r.x + r.w / 2, r.y + r.h / 2, g);
            return;
        }
        Frame::Bar => {
            if r.w >= r.h {
                canvas.hline(r.x, r.right(), r.y + r.h / 2, Line::Heavy);
            } else {
                canvas.vline(r.x + r.w / 2, r.y, r.bottom(), Line::Heavy);
            }
            return;
        }
        _ => {}
    }
    draw_box(
        canvas,
        r,
        if f == Frame::Double || node.peripheries > 1 {
            Line::Double
        } else {
            Line::Light
        },
    );
    let corners = match f {
        Frame::Rounded | Frame::Round | Frame::Cylinder | Frame::Collapsed => Some(ROUND),
        Frame::Diamond | Frame::Hexagon => Some(SLANT),
        _ => None,
    };
    if let Some([tl, tr, bl, br]) = corners {
        canvas.glyph(r.x, r.y, tl);
        canvas.glyph(r.right(), r.y, tr);
        canvas.glyph(r.x, r.bottom(), bl);
        canvas.glyph(r.right(), r.bottom(), br);
    }
    // A note's folded corner, as notes beside nodes draw it.
    if node.shape == Shape::Note {
        canvas.glyph(r.right(), r.y, glyph('╮', '.'));
    }
    let sides = match f {
        Frame::Round => Some((glyph('(', '('), glyph(')', ')'))),
        Frame::Hexagon => Some((glyph('<', '<'), glyph('>', '>'))),
        Frame::Odd => Some((glyph('>', '>'), glyph('│', '|'))),
        Frame::LeanRight => Some((FORWARD, FORWARD)),
        Frame::LeanLeft => Some((BACK, BACK)),
        Frame::TrapBottom => Some((FORWARD, BACK)),
        Frame::TrapTop => Some((BACK, FORWARD)),
        _ => None,
    };
    if let Some((left, right)) = sides {
        for y in r.y + 1..r.bottom() {
            canvas.glyph(r.x, y, left);
            canvas.glyph(r.right(), y, right);
        }
    }
    match f {
        Frame::Framed => {
            canvas.vline(r.x + 1, r.y, r.bottom(), Line::Light);
            canvas.vline(r.right() - 1, r.y, r.bottom(), Line::Light);
        }
        Frame::Cylinder => canvas.hline(r.x, r.right(), r.y + 1, Line::Light),
        Frame::Collapsed => {
            canvas.hline(r.x + 1, r.right() - 1, r.bottom() - 2, Line::Dotted);
            let dots = glyph('·', '.');
            for dx in -1..=1 {
                canvas.glyph(r.x + r.w / 2 + dx, r.bottom() - 1, dots);
            }
        }
        _ => {}
    }
    if let Some(record) = &node.record {
        for rule in record_fields(record, rows).0.place(inside(r)).1 {
            // A rule joins the border or the rules at its ends.
            match rule {
                Rule::Down(a) => {
                    let (x, y) = (a.x as i32, a.y as i32);
                    canvas.vline(x, y - 1, y + a.h as i32, Line::Light);
                }
                Rule::Across(a) => {
                    let (x, y) = (a.x as i32, a.y as i32);
                    canvas.hline(x - 1, x + a.w as i32, y, Line::Light);
                }
            }
        }
        return;
    }
    // A rule above each compartment, joining the sides.
    // An untitled node's first section starts at the top border.
    let mut y = if node.untitled() {
        r.y
    } else if node.sections.is_empty() {
        // No compartments: nothing below uses it.
        r.y + 1
    } else {
        r.y + 1 + title_lines(node, rows).len() as i32
    };
    for (i, section) in node.sections.iter().enumerate() {
        if i > 0 || !node.untitled() {
            canvas.hline(r.x, r.right(), y, Line::Light);
        }
        y += 1 + section_lines(rows, node, section).len() as i32;
    }
}

/// The lines of a node's title: none for an untitled compartment node, and the text as
/// written for a compartment node.
fn title_lines(node: &Node, rows: &Rows) -> Vec<String> {
    if node.untitled() {
        Vec::new()
    } else if node.sections.is_empty() {
        lines_in(rows, &node.label)
    } else {
        plantuml_lines(rows, &node.label)
    }
}

fn draw_node_text_in(canvas: &mut Canvas, node: &Node, r: Rect, rows: &Rows) {
    if let Some(record) = &node.record {
        let (fields, texts) = record_fields(record, rows);
        let areas = fields.place(inside(r)).0;
        for ((a, lines), (label, align)) in areas.iter().zip(&texts).zip(record.texts()) {
            let (x, w) = (a.x as i32, a.w as i32);
            let y = a.y as i32 + (a.h as i32 - lines.len() as i32) / 2;
            // A formula's rows are one centered block.
            let formula = label.has_formula();
            for (k, l) in lines.iter().enumerate() {
                let align = align.get(k).copied().filter(|_| !formula);
                let at = match align.unwrap_or_default() {
                    Align::Center => x + (w - width(l)) / 2,
                    Align::Left => x + 1,
                    Align::Right => x + w - 1 - width(l),
                };
                canvas.text(at, y + k as i32, l);
            }
        }
        return;
    }
    let lines = title_lines(node, rows);
    if !node.sections.is_empty() {
        draw_lines(canvas, &lines, r.x + 1, r.w - 2, r.y + 1);
        let mut y = if node.untitled() {
            r.y + 1
        } else {
            r.y + 2 + lines.len() as i32
        };
        for section in &node.sections {
            for row in section_lines(rows, node, section) {
                canvas.text(r.x + 2, y, &row);
                y += 1;
            }
            y += 1;
        }
        return;
    }
    // The interior: columns `x..x+w`, rows `y..y+h`.
    let (x, w, y, h) = match frame_of(node) {
        Frame::Glyph(_) | Frame::Bar => return,
        Frame::Text => (r.x, r.w, r.y, r.h),
        Frame::Framed => (r.x + 2, r.w - 4, r.y + 1, r.h - 2),
        Frame::Cylinder => (r.x + 1, r.w - 2, r.y + 2, r.h - 3),
        Frame::Collapsed => (r.x + 1, r.w - 2, r.y + 1, r.h - 4),
        _ => (r.x + 1, r.w - 2, r.y + 1, r.h - 2),
    };
    draw_lines(canvas, &lines, x, w, y + (h - lines.len() as i32) / 2);
}

/// Every cell along an orthogonal path, in order, within one cell of a `width` by `height`
/// canvas. Past that, a run keeps only its corners. Drawing goes by [`Path`]'s runs instead;
/// this lists the cells they cover, for tests.
#[cfg(test)]
fn cells(points: &[Point], width: i32, height: i32) -> Vec<Point> {
    let mut out = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        if i == 0 {
            out.push(p);
            continue;
        }
        // Across, then down: a diagonal step is taken as two runs.
        let a = points[i - 1];
        let corner = Point { x: p.x, y: a.y };
        run(&mut out, a, corner, width, height);
        run(&mut out, corner, p, width, height);
    }
    out
}

/// Pushes the cells after `a` up to `b` on a straight run: those within one cell of the
/// canvas, and `b`.
#[cfg(test)]
fn run(out: &mut Vec<Point>, a: Point, b: Point, width: i32, height: i32) {
    let (ex, ey) = (
        i64::from(b.x) - i64::from(a.x),
        i64::from(b.y) - i64::from(a.y),
    );
    let (dx, dy) = (ex.signum() as i32, ey.signum() as i32);
    let n = ex.abs().max(ey.abs());
    if n == 0 {
        return;
    }
    // The steps `k` in 1..=n whose cell is near the canvas, one axis at a time.
    let near = |c: i32, d: i32, hi: i32| -> (i64, i64) {
        let (c, lo, hi) = (i64::from(c), -1, i64::from(hi));
        match d {
            0 if (lo..=hi).contains(&c) => (1, n),
            0 => (1, 0),
            1 => (lo - c, hi - c),
            _ => (c - hi, c - lo),
        }
    };
    let (x0, x1) = near(a.x, dx, width);
    let (y0, y1) = near(a.y, dy, height);
    let (k0, k1) = (x0.max(y0).max(1), x1.min(y1).min(n));
    let at = |k: i64| Point {
        x: (i64::from(a.x) + i64::from(dx) * k) as i32,
        y: (i64::from(a.y) + i64::from(dy) * k) as i32,
    };
    for k in k0..=k1 {
        out.push(at(k));
    }
    if k0 > k1 || k1 < n {
        out.push(b);
    }
}

/// A straight run of an edge's path: the cells `a + d * k` for steps `k` in `0..=n`, `n >= 1`.
#[derive(Debug, Clone, Copy)]
struct Run {
    a: Point,
    dx: i32,
    dy: i32,
    n: i64,
}

impl Run {
    /// The cell `k` steps along. Steps in `0..=n` lie between the run's ends, so in `i32`.
    fn at(&self, k: i64) -> Point {
        Point {
            x: (i64::from(self.a.x) + i64::from(self.dx) * k) as i32,
            y: (i64::from(self.a.y) + i64::from(self.dy) * k) as i32,
        }
    }

    /// The steps whose cell is in `r`, as an inclusive range; empty when the first is past the
    /// last.
    fn inside(&self, r: Rect) -> (i64, i64) {
        let axis = |c: i32, d: i32, lo: i32, len: i32| -> (i64, i64) {
            let (c, lo) = (i64::from(c), i64::from(lo));
            let hi = lo + i64::from(len) - 1;
            match d {
                0 if (lo..=hi).contains(&c) => (i64::MIN, i64::MAX),
                0 => (1, 0),
                1 => (lo - c, hi - c),
                _ => (c - hi, c - lo),
            }
        };
        let (x0, x1) = axis(self.a.x, self.dx, r.x, r.w);
        let (y0, y1) = axis(self.a.y, self.dy, r.y, r.h);
        (x0.max(y0), x1.min(y1))
    }
}

/// A position on a [`Path`]: a run and a step along it. `(0, 0)` is the start; each run's steps
/// `1..=n` follow in order.
type Pos = (usize, i64);

/// An edge's path as straight runs, each starting where the one before ends. Work on it goes
/// by runs, not cells, so a long edge costs no more than a short one (ASCIIR-4).
struct Path {
    start: Point,
    runs: Vec<Run>,
}

impl Path {
    fn new(points: &[Point]) -> Option<Path> {
        let &start = points.first()?;
        let mut runs = Vec::new();
        for w in points.windows(2) {
            let &[a, p] = w else {
                continue;
            };
            // Across, then down: a diagonal step is taken as two runs.
            let corner = Point { x: p.x, y: a.y };
            for (from, to) in [(a, corner), (corner, p)] {
                let (ex, ey) = (
                    i64::from(to.x) - i64::from(from.x),
                    i64::from(to.y) - i64::from(from.y),
                );
                let n = ex.abs().max(ey.abs());
                if n > 0 {
                    runs.push(Run {
                        a: from,
                        dx: ex.signum() as i32,
                        dy: ey.signum() as i32,
                        n,
                    });
                }
            }
        }
        Some(Path { start, runs })
    }

    /// The first step of run `r` that is a position: the start on the first run, and past the
    /// corner it shares with the run before on the others.
    fn first_step(r: usize) -> i64 {
        i64::from(r > 0)
    }

    fn cell(&self, (r, k): Pos) -> Point {
        self.runs.get(r).map_or(self.start, |run| run.at(k))
    }

    /// The start of a path with no runs, if it is outside `rect`.
    fn lone_outside(&self, rect: Rect) -> Option<Pos> {
        let within = |c: i32, lo: i32, len: i32| {
            (i64::from(lo)..i64::from(lo) + i64::from(len)).contains(&i64::from(c))
        };
        let inside = within(self.start.x, rect.x, rect.w) && within(self.start.y, rect.y, rect.h);
        (!inside).then_some((0, 0))
    }

    /// The first position whose cell is outside `rect`.
    fn first_outside(&self, rect: Rect) -> Option<Pos> {
        if self.runs.is_empty() {
            return self.lone_outside(rect);
        }
        self.runs.iter().enumerate().find_map(|(r, run)| {
            let lo = Self::first_step(r);
            let (i0, i1) = run.inside(rect);
            if !(i0..=i1).contains(&lo) {
                Some((r, lo))
            } else if i1 < run.n {
                Some((r, i1 + 1))
            } else {
                None
            }
        })
    }

    /// The last position whose cell is outside `rect`.
    fn last_outside(&self, rect: Rect) -> Option<Pos> {
        if self.runs.is_empty() {
            return self.lone_outside(rect);
        }
        self.runs.iter().enumerate().rev().find_map(|(r, run)| {
            let lo = Self::first_step(r);
            let (i0, i1) = run.inside(rect);
            if !(i0..=i1).contains(&run.n) {
                Some((r, run.n))
            } else if i0 > lo {
                Some((r, i0 - 1))
            } else {
                None
            }
        })
    }

    /// The first and last positions of an edge between `from` and `to`, if any is outside them.
    fn outside(&self, from: Rect, to: Rect) -> Option<(Pos, Pos)> {
        let first = self.first_outside(from)?;
        let last = self.last_outside(to)?;
        (first <= last).then_some((first, last))
    }

    /// The cell after `pos`, if any.
    fn after(&self, (r, k): Pos) -> Option<Point> {
        let run = self.runs.get(r)?;
        if k < run.n {
            Some(run.at(k + 1))
        } else {
            self.runs.get(r + 1).map(|next| next.at(1))
        }
    }

    /// The cell before `pos`, if any.
    fn before(&self, (r, k): Pos) -> Option<Point> {
        let run = self.runs.get(r)?;
        (k > 0).then(|| run.at(k - 1))
    }
}

/// Line bits for the cells `lo..=hi` of row `at`, or of column `at`.
#[derive(Debug, Clone, Copy)]
struct Span {
    column: bool,
    at: i32,
    line: Line,
    bit: u8,
    lo: i32,
    hi: i32,
}

/// Edge lines gathered as spans, merged before drawing so that edges over the same cells cost
/// those cells once, not once per edge (ASCIIR-4).
#[derive(Default)]
struct Pen {
    spans: Vec<Span>,
}

impl Pen {
    /// Adds the steps `lo..=hi` of `run`, each joining a cell to the one before it, leaving out
    /// the cells in `skip`.
    fn run(&mut self, run: &Run, lo: i64, hi: i64, line: Line, skip: Option<Rect>) {
        if lo > hi {
            return;
        }
        let (ahead, back) = bits(run.at(0), run.at(1));
        let (s0, s1) = skip.map_or((1, 0), |r| run.inside(r));
        // A step's first cell points ahead, its second back.
        for (bit, j0, j1) in [(ahead, lo - 1, hi - 1), (back, lo, hi)] {
            let pieces = if s0 > s1 {
                [(j0, j1), (1, 0)]
            } else {
                [(j0, j1.min(s0 - 1)), (j0.max(s1 + 1), j1)]
            };
            for (p0, p1) in pieces {
                if p0 > p1 {
                    continue;
                }
                let (a, b) = (run.at(p0), run.at(p1));
                let column = run.dx == 0;
                let (at, lo, hi) = if column {
                    (a.x, a.y.min(b.y), a.y.max(b.y))
                } else {
                    (a.y, a.x.min(b.x), a.x.max(b.x))
                };
                self.spans.push(Span {
                    column,
                    at,
                    line,
                    bit,
                    lo,
                    hi,
                });
            }
        }
    }

    /// Draws the spans gathered, each cell once per row or column, line style, and bit.
    fn flush(&mut self, canvas: &mut Canvas) {
        let mut spans = std::mem::take(&mut self.spans);
        spans.sort_unstable_by_key(|s| (s.column, s.at, s.line as u8, s.bit, s.lo));
        let same = |a: &Span, b: &Span| {
            (a.column, a.at, a.line, a.bit) == (b.column, b.at, b.line, b.bit)
                && i64::from(b.lo) <= i64::from(a.hi) + 1
        };
        let mut open: Option<Span> = None;
        for s in spans {
            match &mut open {
                Some(o) if same(o, &s) => o.hi = o.hi.max(s.hi),
                _ => {
                    if let Some(o) = open.replace(s) {
                        canvas.add_span(o.column, o.at, o.lo, o.hi, o.bit, o.line);
                    }
                }
            }
        }
        if let Some(o) = open {
            canvas.add_span(o.column, o.at, o.lo, o.hi, o.bit, o.line);
        }
    }
}

/// The direction bits from `a` to `b`, the next cell along a run, and back.
fn bits(a: Point, b: Point) -> (u8, u8) {
    match (b.x.cmp(&a.x) as i32, b.y.cmp(&a.y) as i32) {
        (1, _) => (RIGHT, LEFT),
        (-1, _) => (LEFT, RIGHT),
        (_, 1) => (DOWN, UP),
        _ => (UP, DOWN),
    }
}

fn arrow_glyph(arrow: Arrow, toward: u8) -> Glyph {
    let back = |toward: u8| match toward {
        DOWN => UP,
        UP => DOWN,
        RIGHT => LEFT,
        _ => RIGHT,
    };
    match arrow {
        Arrow::Cross => glyph('x', 'x'),
        Arrow::Circle | Arrow::HollowCircle => glyph('o', 'o'),
        Arrow::CirclePlus => glyph('⊕', '+'),
        Arrow::Square => glyph('■', '#'),
        Arrow::HollowSquare => glyph('□', '#'),
        Arrow::Tee => match toward {
            DOWN => glyph('┴', '-'),
            UP => glyph('┬', '-'),
            RIGHT => glyph('┤', '|'),
            _ => glyph('├', '|'),
        },
        Arrow::Point => match toward {
            DOWN => glyph('▼', 'v'),
            UP => glyph('▲', '^'),
            RIGHT => glyph('►', '>'),
            _ => glyph('◄', '<'),
        },
        Arrow::Triangle => match toward {
            DOWN => glyph('▽', 'v'),
            UP => glyph('△', '^'),
            RIGHT => glyph('▷', '>'),
            _ => glyph('◁', '<'),
        },
        Arrow::Inverted => arrow_glyph(Arrow::Point, back(toward)),
        Arrow::HollowInverted => arrow_glyph(Arrow::Triangle, back(toward)),
        Arrow::Diamond => glyph('◆', '*'),
        Arrow::HollowDiamond => glyph('◇', 'o'),
        // Crow's feet as multiplicities.
        Arrow::One => glyph('1', '1'),
        Arrow::ZeroOne => glyph('?', '?'),
        Arrow::ZeroMany => glyph('*', '*'),
        Arrow::OneMany => glyph('+', '+'),
    }
}

/// Draws an edge, clipped to the outside of its endpoints and label (ASCIIR-4). A line without
/// an arrowhead joins its endpoint's border, unless that endpoint is a glyph.
#[cfg(test)]
fn draw_edge(
    canvas: &mut Canvas,
    edge: &Edge,
    points: &[Point],
    from: (Rect, bool),
    to: (Rect, bool),
    label: Option<Rect>,
) {
    let mut pen = Pen::default();
    draw_edge_in(
        canvas,
        &mut pen,
        edge,
        points,
        [from, to],
        label,
        &Rows::default(),
    );
    pen.flush(canvas);
}

/// [`draw_edge`] with the formulas of the end labels already set in `rows`, and the line left
/// in `pen` to draw with the other edges'.
fn draw_edge_in(
    canvas: &mut Canvas,
    pen: &mut Pen,
    edge: &Edge,
    points: &[Point],
    [(from, from_glyph), (to, to_glyph)]: [(Rect, bool); 2],
    label: Option<Rect>,
    rows: &Rows,
) {
    let line = match edge.stroke {
        Stroke::Thick => Line::Heavy,
        Stroke::Dotted => Line::Dotted,
        _ => Line::Light,
    };
    let Some(path) = Path::new(points) else {
        return;
    };
    let Some((first, last)) = path.outside(from, to) else {
        return;
    };
    // The steps after `first` up to `last`, each joining a cell to the one before it.
    for (r, run) in path.runs.iter().enumerate().take(last.0 + 1).skip(first.0) {
        let lo = if r == first.0 { first.1 + 1 } else { 1 };
        let hi = if r == last.0 { last.1 } else { run.n };
        pen.run(run, lo, hi, line, label);
    }
    // Each end: the endpoint cell next to the outermost drawn cell, if the path reaches one.
    let ends = [
        (path.before(first), path.cell(first), edge.start, from_glyph),
        (path.after(last), path.cell(last), edge.end, to_glyph),
    ];
    for (inside, o, arrow, glyph) in ends {
        let Some(i) = inside else {
            continue;
        };
        match arrow {
            None if glyph => {}
            None => {
                let (oi, io) = bits(o, i);
                canvas.add(o.x, o.y, oi, line);
                canvas.add(i.x, i.y, io, line);
            }
            Some(a) => canvas.arrow(o.x, o.y, arrow_glyph(a, bits(o, i).0)),
        }
    }
    for (at, text) in end_labels(edge, &path, (first, last), rows) {
        canvas.text(at.x, at.y, &text);
    }
}

/// An end label's rows of text: one, or a PlantUML formula's.
fn end_lines(rows: &Rows, label: &Label) -> Vec<String> {
    if label.has_formula() {
        lines_in(rows, label)
    } else {
        vec![label.lines().join(" ")]
    }
}

/// The rows of text of an edge's end labels, and where each starts: beside the line's outermost
/// cells, right of a vertical run and above a horizontal one (LANGS-3), or inside a loop
/// (LAYOUT-9).
fn end_labels(
    edge: &Edge,
    path: &Path,
    (first, last): (Pos, Pos),
    rows: &Rows,
) -> Vec<(Point, String)> {
    let mut out = Vec::new();
    let (start, end) = (path.cell(first), path.cell(last));
    for (label, p, next, other) in [
        (&edge.start_label, start, path.after(first), end),
        (&edge.end_label, end, path.before(last), start),
    ] {
        let Some(l) = label else {
            continue;
        };
        let text = end_lines(rows, l);
        let looped = edge.from == edge.to;
        let vertical = next.is_none_or(|q| q.x == p.x);
        let rows_above = text.len() as i32;
        for (i, text) in text.into_iter().enumerate() {
            let i = i as i32;
            let at = if vertical && looped && other.x < p.x {
                Point::new(p.x - width(&text), p.y + i)
            } else if vertical {
                Point::new(p.x + 1, p.y + i)
            } else if looped && other.y > p.y {
                Point::new(p.x, p.y + 1 + i)
            } else {
                let x = if next.is_some_and(|q| q.x < p.x) {
                    p.x - width(&text) + 1
                } else {
                    p.x
                };
                // Above the line, the last row next to it.
                Point::new(x, p.y - rows_above + i)
            };
            out.push((at, text));
        }
    }
    out
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod draw_tests {
    use super::*;
    use std::fmt::Write as _;

    fn ascii(src: &str) -> String {
        crate::diagram::lower(src)
            .diagram
            .ascii(&Options::ASCII)
            .unwrap()
    }

    /// The label of an edge's end is drawn whole where it is the rightmost text.
    #[test]
    fn end_labels_have_room() {
        for src in [
            "digraph { a -> b [headlabel=\"a long head\", taillabel=\"a long tail\"] }",
            "classDiagram\n  A \"a long tail\" --> \"a long head\" B\n",
        ] {
            let out = ascii(src);
            assert!(out.contains("a long head"), "{out}");
            assert!(out.contains("a long tail"), "{out}");
        }
        // A label too wide for the canvas is cut, not the rows of the drawing.
        let long = "x".repeat(canvas::MAX_CELLS / 4);
        let out = ascii(&format!(
            "digraph {{ a -> b [headlabel=\"{long}\"]; b -> c }}"
        ));
        assert!(out.contains("( c )"));
    }

    /// Each note's connector stops at the note before it on that side, so earlier note boxes
    /// keep their borders, and many notes draw in near-linear time.
    #[test]
    fn notes_on_one_side_chain_their_connectors() {
        let out = ascii(
            "stateDiagram-v2\na --> b\nnote right of a : n0\nnote right of a : n1\nnote right of a : n2\n",
        );
        let row = out.lines().find(|l| l.contains("n0")).unwrap_or_default();
        assert!(row.contains("| a |..| n0 |..| n1 |..| n2 |"), "{out}");

        let mut src = String::from("stateDiagram-v2\na --> b\n");
        for i in 0..12_000 {
            let _ = writeln!(src, "note right of a : n{i}");
        }
        let started = cpu_time::ThreadTime::now();
        let out = ascii(&src);
        assert!(started.elapsed().as_secs() < 10);
        assert!(out.contains("| n11999 |"));
    }

    /// Long edges over the same cells cost the canvas, not the sum of their lengths.
    #[test]
    fn overlapping_edges_draw_in_linear_time() {
        const W: i32 = 100_000;
        let chart = crate::flowchart::parse("flowchart\nA --- B\n")
            .lower()
            .flowchart;
        let e = &chart.edges[0];
        let away = (Rect::new(-9, -9, 1, 1), false);
        let mut canvas = Canvas::new(W, 3);
        let mut pen = Pen::default();
        let started = cpu_time::ThreadTime::now();
        for i in 0..20_000 {
            let line = [Point::new(0, 1), Point::new(W - 1 - i, 1)];
            draw_edge_in(
                &mut canvas,
                &mut pen,
                e,
                &line,
                [away, away],
                None,
                &Rows::default(),
            );
        }
        pen.flush(&mut canvas);
        assert!(started.elapsed().as_secs() < 5);
        let out = canvas.render(Charset::Ascii);
        assert_eq!(out, format!("\n{}\n\n", "-".repeat(W as usize)));
    }

    /// An edge drawn cell by cell along `cells`, as before spans: the reference for
    /// `spans_match_cells`.
    fn cell_by_cell(
        canvas: &mut Canvas,
        edge: &Edge,
        points: &[Point],
        (from, from_glyph): (Rect, bool),
        (to, to_glyph): (Rect, bool),
        label: Option<Rect>,
    ) {
        let line = match edge.stroke {
            Stroke::Thick => Line::Heavy,
            Stroke::Dotted => Line::Dotted,
            _ => Line::Light,
        };
        let path = cells(points, canvas.width(), canvas.height());
        let Some(first) = path.iter().position(|&p| !from.contains(p)) else {
            return;
        };
        let Some(last) = path.iter().rposition(|&p| !to.contains(p)) else {
            return;
        };
        if first > last {
            return;
        }
        let in_label = |p: Point| label.is_some_and(|r| r.contains(p));
        for i in first..last {
            let (a, b) = (path[i], path[i + 1]);
            let (ab, ba) = bits(a, b);
            if !in_label(a) {
                canvas.add(a.x, a.y, ab, line);
            }
            if !in_label(b) {
                canvas.add(b.x, b.y, ba, line);
            }
        }
        let ends = [
            (first.checked_sub(1), first, edge.start, from_glyph),
            (
                (last + 1 < path.len()).then_some(last + 1),
                last,
                edge.end,
                to_glyph,
            ),
        ];
        for (inside, outside, arrow, glyph) in ends {
            let (Some(i), o) = (inside.map(|i| path[i]), path[outside]) else {
                continue;
            };
            match arrow {
                None if glyph => {}
                None => {
                    let (oi, io) = bits(o, i);
                    canvas.add(o.x, o.y, oi, line);
                    canvas.add(i.x, i.y, io, line);
                }
                Some(a) => canvas.arrow(o.x, o.y, arrow_glyph(a, bits(o, i).0)),
            }
        }
    }

    /// Random edges drawn as spans look as they do drawn cell by cell.
    #[test]
    fn spans_match_cells() {
        let chart = crate::flowchart::parse(
            "flowchart\nA --> B\nA --- B\nA <--> B\nA -.- B\nA ==> B\nA o--x B\n",
        )
        .lower()
        .flowchart;
        let mut seed: u64 = 7;
        let mut next = |n: i32| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) % n as u64) as i32
        };
        let (w, h) = (12, 9);
        let rect = |next: &mut dyn FnMut(i32) -> i32| {
            Rect::new(next(w + 4) - 2, next(h + 4) - 2, next(4), next(4))
        };
        for round in 0..2_000 {
            let mut old = Canvas::new(w, h);
            let mut new = Canvas::new(w, h);
            let mut pen = Pen::default();
            for _ in 0..1 + next(5) {
                let e = &chart.edges[next(chart.edges.len() as i32) as usize];
                let points: Vec<Point> = (0..1 + next(4))
                    .map(|_| Point::new(next(w), next(h)))
                    .collect();
                let from = (rect(&mut next), next(4) == 0);
                let to = (rect(&mut next), next(4) == 0);
                let label = (next(2) == 0).then(|| rect(&mut next));
                cell_by_cell(&mut old, e, &points, from, to, label);
                draw_edge_in(
                    &mut new,
                    &mut pen,
                    e,
                    &points,
                    [from, to],
                    label,
                    &Rows::default(),
                );
            }
            pen.flush(&mut new);
            assert_eq!(
                new.render(Charset::Unicode),
                old.render(Charset::Unicode),
                "round {round}"
            );
        }
    }

    /// Spans merge only within a row and line style; a label's cells are left out, and a
    /// crossing makes a junction as drawing cell by cell does.
    #[test]
    fn spans_draw_as_cells() {
        let chart = crate::flowchart::parse("flowchart\nA --- B\nC -.- D\n")
            .lower()
            .flowchart;
        let away = (Rect::new(-9, -9, 1, 1), false);
        let mut canvas = Canvas::new(7, 3);
        let p = Point::new;
        let label = Some(Rect::new(2, 1, 2, 1));
        draw_edge(
            &mut canvas,
            &chart.edges[0],
            &[p(0, 1), p(6, 1)],
            away,
            away,
            label,
        );
        draw_edge(
            &mut canvas,
            &chart.edges[1],
            &[p(5, 0), p(5, 2)],
            away,
            away,
            None,
        );
        assert_eq!(canvas.render(Charset::Unicode), "     ┆\n──  ─┼─\n     ┆\n");
    }
}
