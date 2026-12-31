//! Flowchart to scene (DISPLA-8).

use std::collections::{HashMap, HashSet};

use super::mathtext::{self, Formulas, Title, style_of};
use super::shapes::{self, BoxF, Outline};
use super::style::{self, Resolved};
use super::{
    Accessible, Color, Element, Link, Owner, Primitive, Pt, Scene, Segment, Stroke, TextMetrics,
    TextStyle, Theme,
};
use crate::flowchart::record::{Area, Fields, Rule};
use crate::flowchart::{
    Align, Arrow, Delim, Edge, Flowchart, Label, Measure, Node, Origin, Record, Row, Shape, Span,
    Stroke as Line, Subgraph, formula,
};
use crate::layout::{self, Config, Layout, Rect, Size, Spacing};

/// Spacing in pixels.
pub const CONFIG: Config = Config {
    vertical: Spacing {
        node_gap: 30,
        edge_gap: 12,
        rank_gap: 20,
        track_gap: 10,
        cluster_cross_pad: 16,
        cluster_main_pad: 12,
        port_inset: 10,
        loop_size: 20,
        turn: SWING as i32,
        loop_inset: 8,
        loop_gap: 12,
    },
    horizontal: Spacing {
        node_gap: 20,
        edge_gap: 12,
        rank_gap: 24,
        track_gap: 10,
        cluster_cross_pad: 12,
        cluster_main_pad: 16,
        port_inset: 8,
        loop_size: 20,
        turn: SWING as i32,
        loop_inset: 8,
        loop_gap: 12,
    },
};

/// The room beside an end label's text: its distance from the line and the node, and a little
/// space on its far side.
const END_ROOM: Pt = Pt::new(16.0, 12.0);

/// Between two outlines of a node (`Node::peripheries`), as in a double circle.
const RING: f32 = 5.0;
/// How much nearer to its node text with no box is than a note, which has room for a line.
const ASIDE: f32 = 16.0;

/// Space around the drawing.
const MARGIN: f32 = 16.0;
/// Length of a pointed arrowhead.
const ARROW: f32 = 9.0;
/// Radius of edge corners.
const CORNER: f32 = 8.0;
/// Jogs shorter than this between parallel runs are drawn as S-curves.
const JOG: f32 = 24.0;
/// How far an S-curve reaches into the runs on either side of its jog.
const SWING: f32 = 14.0;
/// The straight run kept between a curve and an arrowhead.
const LEAD: f32 = 4.0;

/// Sizes in pixels. Layout rects span `x..=x+w-1`, so each size is one more than the drawn
/// extent.
pub(super) struct Px<'a, M> {
    pub metrics: &'a M,
    pub theme: &'a Theme,
    /// The formulas typeset so far in this render.
    pub formulas: Formulas,
}

impl<'a, M> Px<'a, M> {
    pub(super) fn new(metrics: &'a M, theme: &'a Theme) -> Self {
        Px {
            metrics,
            theme,
            formulas: Formulas::default(),
        }
    }
}

/// The most cells a size is given, leaving the layout room to add gaps and positions without
/// overflowing `i32`; wider text runs past its box.
pub(super) const MAX_CELLS: i32 = 1 << 24;

pub(super) fn cells(v: f32) -> i32 {
    (v.ceil() as i32).saturating_add(1).min(MAX_CELLS)
}

/// Labels wider than this wrap at spaces, as in mermaid.
const WRAP: f32 = 200.0;
/// One-line labels of diamond-like shapes wider than this wrap to keep the shape compact.
const SQUARE_WRAP: f32 = 120.0;

impl<M: TextMetrics> Px<'_, M> {
    fn line_width(&self, line: &[Span]) -> f32 {
        mathtext::line_width(self.metrics, &self.formulas, self.theme.font_size, line)
    }

    /// The height of a line: a line height, or its own for a line with a tall formula or text of
    /// its own size.
    fn line_height(&self, line: &[Span]) -> f32 {
        mathtext::line_box(&self.formulas, self.theme, line)
            .map_or(self.theme.line_height, |(a, d)| a + d)
    }

    pub(super) fn text_size(&self, lines: &[Vec<Span>]) -> (f32, f32) {
        let w = lines.iter().map(|l| self.line_width(l)).fold(0.0, f32::max);
        if mathtext::tall(lines) {
            let h = lines.iter().map(|l| self.line_height(l)).sum();
            return (w, h);
        }
        (w, lines.len() as f32 * self.theme.line_height)
    }

    /// `lines` with each line wider than `max` broken at spaces; a word wider than `max` keeps
    /// a line of its own.
    pub(super) fn wrap(&self, lines: &[Vec<Span>], max: f32) -> Vec<Vec<Span>> {
        mathtext::wrap(
            self.metrics,
            &self.formulas,
            self.theme.font_size,
            lines,
            max,
        )
    }

    /// A label's lines as drawn: wrapped at `WRAP`, and for a diamond-like `shape` at the width
    /// that makes the smallest shape.
    fn label_lines(&self, label: &Label, shape: Option<Shape>) -> Vec<Vec<Span>> {
        self.fit_lines(label.runs(), shape)
    }

    /// `lines` as `label_lines` sets them.
    fn fit_lines(&self, lines: Vec<Vec<Span>>, shape: Option<Shape>) -> Vec<Vec<Span>> {
        let mut best = self.wrap(&lines, WRAP);
        if let Some(shape) = shape.filter(|&s| shapes::grows_square(s))
            && let [line] = lines.as_slice()
            && self.line_width(line) > SQUARE_WRAP
        {
            let area = |ls: &[Vec<Span>]| {
                let (tw, th) = self.text_size(ls);
                let (w, h) = shapes::size(shape, tw, th);
                w * h
            };
            let total = self.line_width(line);
            for k in 2..=4 {
                let candidate = self.wrap(&lines, total / k as f32);
                if area(&candidate) < area(&best) {
                    best = candidate;
                }
            }
        }
        best
    }
}

/// How far inside a node's box its innermost outline is.
fn rings(node: &Node) -> f32 {
    f32::from(node.peripheries.saturating_sub(1)) * RING
}

impl<M: TextMetrics> Px<'_, M> {
    /// The size of a node's innermost outline.
    fn inner(&self, node: &Node) -> Size {
        if let Some(record) = &node.record {
            let (w, h) = record_fields(record, self.metrics, self.theme, &self.formulas)
                .0
                .size();
            return Size::new(cells(w), cells(h));
        }
        if !node.sections.is_empty() {
            let c = Compartments::of(node, self.metrics, self.theme, &self.formulas);
            return Size::new(cells(c.width), cells(c.height));
        }
        // An unlabeled diamond, such as a state diagram's choice, is a small square one.
        if node.shape == Shape::Diamond && node.label.text.is_empty() {
            return Size::new(cells(28.0), cells(28.0));
        }
        // An unlabeled crossed circle, a PlantUML activity's `end`, is the size of its
        // `FtileCircleEnd`.
        if node.shape == Shape::CrossedCircle && node.label.text.is_empty() {
            return Size::new(cells(20.0), cells(20.0));
        }
        let (tw, th) = if shapes::has_label(node.shape) {
            self.text_size(&self.label_lines(&node.label, Some(node.shape)))
        } else {
            (0.0, 0.0)
        };
        let (w, h) = shapes::size(node.shape, tw, th);
        Size::new(cells(w), cells(h))
    }
}

impl<M: TextMetrics> Measure for Px<'_, M> {
    fn node(&self, node: &Node) -> Size {
        let (size, around) = (self.inner(node), (2.0 * rings(node)) as i32);
        Size::new(size.w + around, size.h + around)
    }

    fn edge_label(&self, label: &Label) -> Option<Size> {
        let (tw, th) = self.text_size(&self.label_lines(label, None));
        (tw > 0.0).then(|| Size::new(cells(tw + 8.0), cells(th + 4.0)))
    }

    fn end_label(&self, label: &Label) -> Size {
        let (w, h) = end_label_size(
            self.metrics,
            &self.formulas,
            self.theme,
            &plantuml_runs(label),
        );
        if w == 0.0 {
            return Size::default();
        }
        Size::new(cells(w + END_ROOM.x), cells(h + END_ROOM.y))
    }

    fn leads(&self, edge: &Edge) -> [i32; 2] {
        let scale = arrow_scale(line_style(edge.stroke).0);
        [edge.start, edge.end].map(|a| a.map_or(0, |a| cells(cap_len(a, scale) + LEAD)))
    }

    fn head(&self, edge: &Edge, end: usize, node: &Node) -> i32 {
        let arrow = if end == 0 { edge.start } else { edge.end };
        arrow.filter(|_| shapes::widens(node.shape)).map_or(0, |a| {
            cells(cap_width(a, arrow_scale(line_style(edge.stroke).0)))
        })
    }

    fn subgraph_title(&self, subgraph: &Subgraph) -> Size {
        let (tw, th) = self.text_size(&subgraph.title_label().runs());
        if tw == 0.0 {
            return Size::default();
        }
        Size::new(cells(tw + 12.0), cells(th + 6.0))
    }

    fn note(&self, label: &Label) -> Size {
        let (tw, th) = self.text_size(&self.label_lines(label, None));
        Size::new(
            cells(tw + 2.0 * shapes::PAD_X + FOLD),
            cells(th + 2.0 * shapes::PAD_Y),
        )
    }

    fn row(&self, node: &Node, row: usize) -> Option<i32> {
        self.row_middles(node).get(row).copied()
    }

    fn rows(&self, node: &Node) -> Option<Vec<i32>> {
        Some(self.row_middles(node))
    }

    fn fields(&self, node: &Node) -> Vec<(i32, i32)> {
        let Some(record) = &node.record else {
            return Vec::new();
        };
        let fields = record_fields(record, self.metrics, self.theme, &self.formulas).0;
        let (w, h) = fields.size();
        let area = Area {
            x: rings(node),
            y: rings(node),
            w,
            h,
        };
        let middle = |a: &Area| {
            let (x, y) = (a.x + a.w / 2.0, a.y + a.h / 2.0);
            (x.round() as i32, y.round() as i32)
        };
        fields.place(area).0.iter().map(middle).collect()
    }
}

impl<M: TextMetrics> Px<'_, M> {
    /// The middle of each line of a node, as [`Measure::row`] numbers them. The label's lines
    /// are centered in the node, or in the title area of a compartment node; each section's
    /// rows follow its padding.
    fn row_middles(&self, node: &Node) -> Vec<i32> {
        let around = rings(node) as i32;
        let inner = self.inner_middles(node);
        inner.into_iter().map(|y| y + around).collect()
    }

    /// [`row_middles`](Self::row_middles) from the top of the innermost outline.
    fn inner_middles(&self, node: &Node) -> Vec<i32> {
        let lh = self.theme.line_height;
        let title = if node.untitled() {
            0
        } else {
            node.label.spans().len()
        };
        let mut out = Vec::new();
        if title > 0 {
            let height = if node.sections.is_empty() {
                (self.inner(node).h - 1) as f32
            } else {
                Compartments::title(node, self.theme, &self.formulas)
            };
            let lines = if node.sections.is_empty() {
                node.label.runs()
            } else {
                Vec::new()
            };
            if mathtext::tall(&lines) {
                // Lines with formulas are taller: the row's middle is its line box's.
                let heights: Vec<f32> = lines.iter().map(|l| self.line_height(l)).collect();
                let all = heights.iter().sum::<f32>();
                let mut above = 0.0;
                for row in 0..title {
                    let h = heights.get(row).copied().unwrap_or(lh);
                    let mid = height / 2.0 - all / 2.0 + above + h / 2.0;
                    out.push(mid.round() as i32);
                    above += heights.get(row).copied().unwrap_or(0.0);
                }
            } else {
                for row in 0..title {
                    let mid = height / 2.0 + (row as f32 - (title as f32 - 1.0) / 2.0) * lh;
                    out.push(mid.round() as i32);
                }
            }
        }
        let mut y = Compartments::title(node, self.theme, &self.formulas);
        if tall_rows(node) {
            // Rows with formulas or large text are taller: the row's middle is its box's.
            let c = Compartments::of(node, self.metrics, self.theme, &self.formulas);
            // One height per row of each section.
            for heights in &c.rows {
                // `total_height` of the rows above, kept as a running sum.
                let (mut sum, mut plain) = (0.0, true);
                for (k, &h) in heights.iter().enumerate() {
                    let above = if plain { k as f32 * lh } else { sum };
                    out.push((y + SECTION_PAD + above + h / 2.0).round() as i32);
                    sum += h;
                    plain &= h == lh;
                }
                y += total_height(heights, lh) + 2.0 * SECTION_PAD;
            }
            return out;
        }
        for section in &node.sections {
            for k in 0..section.len() {
                out.push((y + SECTION_PAD + k as f32 * lh + lh / 2.0).round() as i32);
            }
            y += section.len() as f32 * lh + 2.0 * SECTION_PAD;
        }
        out
    }
}

/// Space beside, and above and below, the text of a record's field.
const FIELD_PAD: (f32, f32) = (8.0, 6.0);

/// The fields of `record` with their sizes, and the lines of each text field.
fn record_fields(
    record: &Record,
    metrics: &(impl TextMetrics + ?Sized),
    theme: &Theme,
    formulas: &Formulas,
) -> (Fields, Vec<Vec<Vec<Span>>>) {
    let lines: Vec<Vec<Vec<Span>>> = record.texts().iter().map(|(l, _)| l.runs()).collect();
    let sizes: Vec<(f32, f32)> = lines
        .iter()
        .map(|l| {
            let (w, h) = mathtext::block_size(metrics, formulas, theme, l);
            (w + 2.0 * FIELD_PAD.0, h + 2.0 * FIELD_PAD.1)
        })
        .collect();
    (Fields::new(record, &sizes, 0.0), lines)
}

/// The size of a note's folded corner.
const FOLD: f32 = 8.0;
/// Space between the columns of a compartment's rows.
const COLUMN_GAP: f32 = 12.0;
/// Space above and below the rows of a compartment.
const SECTION_PAD: f32 = 6.0;

fn row_style(r: &Row) -> TextStyle {
    TextStyle {
        bold: r.bold,
        italic: r.italic,
    }
}

/// Whether some row of `node` may be taller than a line: it holds a formula, or text of its own
/// size.
fn tall_rows(node: &Node) -> bool {
    let delim = node.label.delim;
    let sized = |cell: &str| delim == Delim::Latex && crate::plantuml::creole::sized(cell);
    (node.sections.iter().flatten()).any(|r| {
        (r.cells.iter()).any(|c| formula::has(c, delim) || sized(c))
            || r.rich.iter().flatten().any(Span::tall)
    })
}

/// The runs of cell `k` of a compartment's row, text in the row's style, when it has styles of its
/// own, a formula, or PlantUML markup; `None` for a cell that is text.
fn cell_runs(node: &Node, row: &Row, k: usize) -> Option<Vec<Span>> {
    let delim = node.label.delim;
    let mut line = match row.rich.get(k).filter(|runs| !runs.is_empty()) {
        Some(runs) => runs.clone(),
        None => {
            let cell = row.cells.get(k).filter(|c| delim.styled(c))?;
            delim.runs(cell)
        }
    };
    for s in line.iter_mut().filter(|s| !s.math) {
        s.bold |= row.bold;
        s.italic |= row.italic;
    }
    Some(line)
}

/// The sum of `heights`, which are `lh` each for a section of text, as `len * lh` is.
fn total_height(heights: &[f32], lh: f32) -> f32 {
    if heights.iter().all(|&h| h == lh) {
        heights.len() as f32 * lh
    } else {
        heights.iter().sum()
    }
}

/// The measured parts of a compartment node (LANGS-3).
struct Compartments {
    width: f32,
    height: f32,
    /// Height of the title area.
    title: f32,
    /// Column widths of each section.
    columns: Vec<Vec<f32>>,
    /// Height of each row of each section: a line height, or more for a row with a tall formula.
    rows: Vec<Vec<f32>>,
}

impl Compartments {
    fn of(
        node: &Node,
        metrics: &(impl TextMetrics + ?Sized),
        theme: &Theme,
        formulas: &Formulas,
    ) -> Self {
        let size = theme.font_size;
        let lh = theme.line_height;
        let title_w = plantuml_runs(&node.label)
            .iter()
            .map(|l| mathtext::line_width(metrics, formulas, size, l))
            .fold(0.0, f32::max);
        let title = Self::title(node, theme, formulas);
        let mut width = title_w;
        let mut height = title;
        let mut columns = Vec::new();
        let mut rows = Vec::new();
        for section in &node.sections {
            let mut cols: Vec<f32> = Vec::new();
            let mut heights = Vec::new();
            for row in section {
                let mut h = lh;
                for (k, cell) in row.cells.iter().enumerate() {
                    let w = match cell_runs(node, row, k) {
                        Some(line) => {
                            h = h.max(
                                mathtext::line_box(formulas, theme, &line)
                                    .map_or(lh, |(a, d)| a + d),
                            );
                            mathtext::line_width(metrics, formulas, size, &line)
                        }
                        None => metrics.styled_width(cell, size, row_style(row)),
                    };
                    match cols.get_mut(k) {
                        Some(c) => *c = c.max(w),
                        None => cols.push(w),
                    }
                }
                heights.push(h);
            }
            let used = cols.iter().filter(|&&w| w > 0.0).count();
            let w = cols.iter().sum::<f32>() + COLUMN_GAP * used.saturating_sub(1) as f32;
            width = width.max(w);
            height += total_height(&heights, lh) + 2.0 * SECTION_PAD;
            columns.push(cols);
            rows.push(heights);
        }
        Compartments {
            width: width + 2.0 * shapes::PAD_X,
            height,
            title,
            columns,
            rows,
        }
    }

    /// Height of `node`'s title area, without measuring its rows.
    fn title(node: &Node, theme: &Theme, formulas: &Formulas) -> f32 {
        if node.untitled() {
            return 0.0;
        }
        let lines = plantuml_runs(&node.label);
        let text = if mathtext::tall(&lines) {
            lines
                .iter()
                .map(|l| {
                    mathtext::line_box(formulas, theme, l).map_or(theme.line_height, |(a, d)| a + d)
                })
                .sum()
        } else {
            lines.len() as f32 * theme.line_height
        };
        text + 2.0 * shapes::PAD_Y
    }
}

/// The size of the lines of a label beside an edge's end.
fn end_label_size(
    metrics: &(impl TextMetrics + ?Sized),
    formulas: &Formulas,
    theme: &Theme,
    lines: &[Vec<Span>],
) -> (f32, f32) {
    let (w, h) = mathtext::block_size(metrics, formulas, theme, lines);
    if mathtext::tall(lines) {
        (w, h)
    } else {
        (w, lines.len() as f32 * theme.line_height)
    }
}

/// The lines of a label of a compartment node's title or an end of an edge: its runs, whose
/// formulas are in the label's delimiters (LEMB-1, LEMB-2).
fn plantuml_runs(label: &Label) -> Vec<Vec<Span>> {
    label.runs()
}

/// Draws `chart`, measuring text with `metrics` (DISPLA-1).
pub fn flowchart(
    chart: &Flowchart,
    metrics: &impl TextMetrics,
    theme: &Theme,
) -> crate::Result<Scene> {
    let fonts = style::fonts(chart);
    let chart = fonts.as_ref().unwrap_or(chart);
    // The formulas typeset to size the layout are the ones drawn.
    let px = Px::new(metrics, theme);
    let formulas = px.formulas.clone();
    let Some(c) = chart.collapsed() else {
        let layout = layout::layout(&chart.layout_graph(&px)?, &CONFIG)?;
        return Ok(draw_with(chart, &layout, metrics, theme, formulas, Titles::Under)?.0);
    };
    chart.validate_edge_endpoints()?;
    // Collapsed subgraphs (FLOWMO-15): draw the folded chart, owned by the original's elements.
    let layout = layout::layout(&c.chart.layout_graph(&px)?, &CONFIG)?;
    let mut scene = draw_with(&c.chart, &layout, metrics, theme, formulas, Titles::Under)?.0;
    let original = |owner: Owner| match owner {
        Owner::Node(i) => match c.nodes[i] {
            Origin::Node(n) => Owner::Node(n),
            Origin::Subgraph(s) => Owner::Cluster(s),
        },
        Owner::Edge(i) => Owner::Edge(c.edges[i]),
        Owner::Cluster(i) => Owner::Cluster(c.subgraphs[i]),
        Owner::Diagram => Owner::Diagram,
    };
    for e in &mut scene.elements {
        e.owner = original(e.owner);
    }
    for l in &mut scene.links {
        l.owner = original(l.owner);
    }
    Ok(scene)
}

/// The box `b` with corners of `radius`, as far as it has room; 0 is square.
fn corners(b: BoxF, radius: f32) -> Vec<Segment> {
    if radius > 0.0 {
        shapes::rounded(b, radius.min(b.h / 2.0).min(b.w / 2.0))
    } else {
        rect(b)
    }
}

/// The links of `chart`'s items (DISPLA-14).
fn links(chart: &Flowchart) -> Vec<Link> {
    let nodes =
        (chart.nodes.iter().enumerate()).map(|(i, n)| (Owner::Node(i), &n.click, &n.tooltip));
    let edges =
        (chart.edges.iter().enumerate()).map(|(i, e)| (Owner::Edge(i), &e.click, &e.tooltip));
    let clusters = (chart.subgraphs.iter().enumerate())
        .map(|(i, s)| (Owner::Cluster(i), &s.click, &s.tooltip));
    let mut out: Vec<Link> = (nodes.chain(edges).chain(clusters))
        .filter_map(|(owner, click, tooltip)| Link::of(owner, click.as_ref(), tooltip.as_deref()))
        .collect();
    if !out.is_empty() {
        let noted: HashSet<Owner> = (chart.placed_notes())
            .map(|(target, _)| match target {
                layout::Item::Node(i) => Owner::Node(i),
                layout::Item::Cluster(c) => Owner::Cluster(c),
            })
            .collect();
        for l in &mut out {
            l.first_run = noted.contains(&l.owner);
        }
    }
    out
}

/// Where the titles of clusters are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Titles {
    /// With their clusters, under the edges: the layout keeps edges off them.
    Under,
    /// Over the edges, on a background of their own.
    Over,
}

/// Draws `chart` where `layout` placed it: node `i` at `layout.nodes[i]`, and so on, as
/// `Flowchart::layout_graph` numbers them. Also returns where the layout's origin is in the
/// scene.
pub(super) fn draw(
    chart: &Flowchart,
    layout: &Layout,
    metrics: &impl TextMetrics,
    theme: &Theme,
    titles: Titles,
) -> crate::Result<(Scene, Pt)> {
    draw_with(chart, layout, metrics, theme, Formulas::default(), titles)
}

/// [`draw`] with the formulas already typeset in `formulas` (the layout's measuring).
pub(super) fn draw_with(
    chart: &Flowchart,
    layout: &Layout,
    metrics: &impl TextMetrics,
    theme: &Theme,
    formulas: Formulas,
    titles: Titles,
) -> crate::Result<(Scene, Pt)> {
    let px = Px {
        metrics,
        theme,
        formulas: formulas.clone(),
    };
    let defs = style::Defs::new(&chart.classes);
    let title = Title::new(
        chart.title.as_deref(),
        chart.title_formulas(),
        metrics,
        &formulas,
        theme,
    );
    let (title_w, title_h) = title.as_ref().map_or((0.0, 0.0), |t| (t.w, t.h + 12.0));
    let content_w = (layout.size.w - 1).max(0) as f32;
    let content_h = (layout.size.h - 1).max(0) as f32;
    let width = content_w.max(title_w) + 2.0 * MARGIN;
    let height = content_h + title_h + 2.0 * MARGIN;
    let off = Pt::new((width - content_w) / 2.0, MARGIN + title_h);
    let at = |r: Rect| BoxF {
        x: r.x as f32 + off.x,
        y: r.y as f32 + off.y,
        w: (r.w - 1) as f32,
        h: (r.h - 1) as f32,
    };

    // The title comes first.
    let elements = title.map_or_else(Vec::new, |t| {
        t.draw(metrics, &formulas, (width / 2.0, MARGIN))
    });
    let title_elements = elements.len();
    let mut p = Painter {
        theme,
        metrics,
        elements,
        formulas,
    };

    // Outer clusters first, so nested ones paint over them.
    let mut order: Vec<usize> = (0..chart.subgraphs.len()).collect();
    order.sort_by_key(|&i| {
        std::cmp::Reverse(i64::from(layout.clusters[i].w) * i64::from(layout.clusters[i].h))
    });
    // The titles that go over the edges: the cluster, its center, and its colors.
    let mut over = Vec::new();
    for i in order {
        let s = &chart.subgraphs[i];
        let classes: Vec<&str> = s.classes.iter().map(String::as_str).collect();
        let r = style::resolve(&[], &classes, &s.styles, &defs);
        let b = at(layout.clusters[i]);
        if chart.agentflow {
            // An agentflow `flow`: unfilled, rounded, thin (MAGF-2).
            p.path(
                Owner::Cluster(i),
                shapes::rounded(b, 10.0),
                r.fill,
                Some(stroke(&r, theme.cluster_stroke, 0.75, None)),
            );
        } else {
            let (fill, dash) = if s.region {
                (r.fill, Some((5.0, 4.0)))
            } else {
                (Some(r.fill.unwrap_or(theme.cluster_fill)), None)
            };
            p.path(
                Owner::Cluster(i),
                r.radius
                    .map_or_else(|| rect(b), |radius| corners(b, radius)),
                fill,
                Some(stroke(&r, theme.cluster_stroke, 1.0, dash)),
            );
        }
        if let Some(t) = layout.titles[i] {
            let t = at(t);
            let color = text_color(&r, theme);
            if titles == Titles::Over {
                let own = (!s.region).then_some(theme.cluster_fill);
                let fill = r.fill.or(own).unwrap_or(theme.background);
                over.push((i, t.center(), color, fill));
            } else {
                let runs = s.title_label().runs();
                p.lines(Owner::Cluster(i), &runs, t.center(), color);
            }
            // A use case `package` boundary: a tab around its title.
            if s.metadata
                .iter()
                .any(|(k, v)| k == "type" && v == "package")
            {
                let (left, right) = (t.x.max(b.x), t.right().min(b.right()));
                let bottom = t.bottom().min(b.bottom());
                p.path(
                    Owner::Cluster(i),
                    vec![
                        Segment::Move(Pt::new(left, b.y)),
                        Segment::Line(Pt::new(left, bottom)),
                        Segment::Line(Pt::new(right, bottom)),
                        Segment::Line(Pt::new(right, b.y)),
                    ],
                    None,
                    Some(stroke(&r, theme.cluster_stroke, 1.0, None)),
                );
            }
        }
    }

    let outlines: Vec<Outline> = chart
        .nodes
        .iter()
        .zip(&layout.nodes)
        .map(|(n, &r)| shapes::outline(n.shape, at(r)))
        .collect();
    // A subgraph's id wins over a node's, as in the layout.
    let mut endpoints: HashMap<&str, Result<usize, usize>> = HashMap::new();
    for (i, n) in chart.nodes.iter().enumerate() {
        endpoints.entry(&n.id).or_insert(Ok(i));
    }
    for (i, s) in chart.subgraphs.iter().enumerate().rev() {
        endpoints.insert(&s.id, Err(i));
    }
    let boundary = |id: &str| -> crate::Result<Vec<Pt>> {
        match endpoints.get(id) {
            Some(Err(i)) => Ok(shapes::flatten(&rect(at(layout.clusters[*i])))),
            Some(Ok(i)) => Ok(outlines[*i].boundary.clone()),
            None => Err(crate::Error::new(format!("unknown edge endpoint `{id}`"))),
        }
    };
    let edge_styles: Vec<Resolved> = chart
        .edges
        .iter()
        .map(|e| {
            let classes: Vec<&str> = e.classes.iter().map(String::as_str).collect();
            style::resolve(&chart.default_edge_styles, &classes, &e.styles, &defs)
        })
        .collect();
    let mut routes = Vec::new();
    for (i, (e, route)) in chart.edges.iter().zip(&layout.edges).enumerate() {
        let Some(route) = route else { continue };
        if e.stroke == Line::Invisible {
            continue;
        }
        let mut points: Vec<Pt> = route
            .points
            .iter()
            .map(|q| Pt::new(q.x as f32 + off.x, q.y as f32 + off.y))
            .collect();
        points.dedup();
        routes.push((i, e, points));
    }
    let mut sides = Sides::new(routes.iter().map(|(i, e, points)| {
        let at = [&e.from, &e.to].map(|id| endpoints.get(id.as_str()).copied());
        let width = stroke(&edge_styles[*i], theme.edge, line_style(e.stroke).0, None).width;
        let half = [e.start, e.end].map(|a| {
            a.map_or(0.0, |a| cap_width(a, arrow_scale(width)))
                .max(width)
                / 2.0
        });
        (*i, points.as_slice(), at, half)
    }));
    let mut reach = Reach::default();
    for (i, e, mut points) in routes {
        let (from, to) = (boundary(&e.from)?, boundary(&e.to)?);
        let ends: [&[Pt]; 2] = [&from, &to];
        // An end on a field or a compass point stays on it.
        let outlines: [&[Pt]; 2] = [0, 1].map(|end| {
            let fixed = e.rows[end].is_some() || e.ports[end].is_some();
            if fixed { &[] } else { ends[end] }
        });
        straighten(&mut points, outlines, |end, by| sides.shift(i, end, by));
        p.edge(i, e, &edge_styles[i], points, ends, &mut reach);
    }
    for (i, center, color, fill) in over {
        let runs = chart.subgraphs[i].title_label().runs();
        let (w, h) = px.text_size(&runs);
        // No taller than the text, so it leaves the arrowheads of edges to what is just below.
        let h = h - (theme.line_height - theme.font_size);
        let b = BoxF {
            x: center.x - w / 2.0 - 4.0,
            y: center.y - h / 2.0,
            w: w + 8.0,
            h,
        };
        p.path(Owner::Cluster(i), rect(b), Some(fill), None);
        p.lines(Owner::Cluster(i), &runs, center, color);
    }

    for (i, ((n, &r), o)) in chart
        .nodes
        .iter()
        .zip(&layout.nodes)
        .zip(outlines)
        .enumerate()
    {
        let mut classes = vec!["default"];
        classes.extend(n.classes.iter().map(String::as_str));
        let s = style::resolve(&[], &classes, &n.styles, &defs);
        // A compartment node's title is measured unwrapped (`Compartments::title`).
        let lines = if n.sections.is_empty() {
            px.label_lines(&n.label, Some(n.shape))
        } else {
            px.fit_lines(plantuml_runs(&n.label), Some(n.shape))
        };
        // The outer outlines are lines alone, and what the node is drawn in is inside them.
        let (whole, b) = (at(r), shapes::inset(at(r), rings(n)));
        let round = (s.radius).filter(|_| matches!(n.shape, Shape::Rect | Shape::Rounded));
        for k in 0..n.peripheries.saturating_sub(1) {
            let ring = shapes::inset(whole, f32::from(k) * RING);
            let path = match round {
                Some(radius) => corners(ring, radius),
                None => shapes::ring(n.shape, ring),
            };
            let line = stroke(&s, theme.node_stroke, 1.0, None);
            p.path(Owner::Node(i), path, None, Some(line));
        }
        let mut o = if n.peripheries > 1 {
            shapes::outline(n.shape, b)
        } else {
            o
        };
        if let Some(radius) = round {
            o.body = corners(b, radius);
        }
        if chart.agentflow && n.shape == Shape::Collapsed {
            // An agentflow collapsed flow is drawn like an open one: unfilled, rx 10, thin
            // (MAGF-2).
            o.body = shapes::rounded(b, 10.0);
            o.hollow = true;
        }
        p.node(i, n, &lines, &s, b, o);
    }

    for (note, &r) in chart.placed_notes().zip(&layout.notes) {
        let (target, note) = note;
        let (nb, owner) = match target {
            layout::Item::Node(i) => (at(layout.nodes[i]), Owner::Node(i)),
            layout::Item::Cluster(c) => (at(layout.clusters[c]), Owner::Cluster(c)),
        };
        let b = at(r);
        if note.bare {
            let s = style::resolve(&[], &[], &note.styles, &defs);
            let mut center = b.center();
            if b.x > nb.right() {
                center.x -= ASIDE;
            } else if b.right() < nb.x {
                center.x += ASIDE;
            } else if b.y > nb.bottom() {
                center.y -= ASIDE;
            } else {
                center.y += ASIDE;
            }
            let lines = px.label_lines(&note.label, None);
            p.lines(owner, &lines, center, s.color.unwrap_or(theme.text));
            continue;
        }
        // A dashed line from the node's side to the note's, through the node's center.
        let c = nb.center();
        let (a, z) = if b.x > nb.right() {
            (Pt::new(nb.right(), c.y), Pt::new(b.x, c.y))
        } else if b.right() < nb.x {
            (Pt::new(nb.x, c.y), Pt::new(b.right(), c.y))
        } else if b.y > nb.bottom() {
            (Pt::new(c.x, nb.bottom()), Pt::new(c.x, b.y))
        } else {
            (Pt::new(c.x, nb.y), Pt::new(c.x, b.bottom()))
        };
        p.path(
            owner,
            vec![Segment::Move(a), Segment::Line(z)],
            None,
            Some(Stroke {
                width: 1.0,
                color: theme.edge,
                dash: Some((3.0, 3.0)),
            }),
        );
        let s = style::resolve(&[], &[], &note.styles, &defs);
        let ink = match (s.color, s.fill) {
            (Some(c), _) => c,
            (None, Some(fill)) => text_on(fill, theme),
            (None, None) => theme.text,
        };
        let (right, bottom) = (b.right(), b.bottom());
        let line = Stroke {
            width: s.stroke_width.unwrap_or(1.0),
            color: s.stroke.unwrap_or(theme.cluster_stroke),
            dash: s.dash.flatten(),
        };
        p.path(
            owner,
            shapes::polygon(&[
                (b.x, b.y),
                (right - FOLD, b.y),
                (right, b.y + FOLD),
                (right, bottom),
                (b.x, bottom),
            ]),
            Some(s.fill.unwrap_or(theme.cluster_fill)),
            Some(line),
        );
        p.path(
            owner,
            vec![
                Segment::Move(Pt::new(right - FOLD, b.y)),
                Segment::Line(Pt::new(right - FOLD, b.y + FOLD)),
                Segment::Line(Pt::new(right, b.y + FOLD)),
            ],
            None,
            Some(line),
        );
        let text = BoxF { w: b.w - FOLD, ..b };
        let lines = px.label_lines(&note.label, None);
        if note.label.delim == crate::flowchart::Delim::Latex {
            // PlantUML aligns a note's lines at their left.
            p.lines_left(owner, &lines, text.center(), ink);
        } else {
            p.lines(owner, &lines, text.center(), ink);
        }
    }

    for (i, (e, route)) in chart.edges.iter().zip(&layout.edges).enumerate() {
        let label = route.as_ref().and_then(|r| r.label).zip(e.label.as_ref());
        if let Some((r, l)) = label
            && e.stroke != Line::Invisible
        {
            let b = at(r);
            p.path(Owner::Edge(i), rect(b), Some(theme.edge_label_fill), None);
            let color = edge_styles[i].color.unwrap_or(theme.text);
            p.lines(Owner::Edge(i), &px.label_lines(l, None), b.center(), color);
        }
    }

    // The labels at an edge's ends sit beside its route, and a wide line and its markers reach
    // past it, outside what the layout measured: the scene grows to hold them (DISPLA-1).
    let mut elements = p.elements;
    let (left, top, right, bottom) = reach.beyond(width, height);
    if left > 0.0 || top > 0.0 {
        for e in &mut elements {
            e.primitive.translate(Pt::new(left, top));
        }
    }
    // The title stays centered on the grown scene.
    if left != right {
        for e in &mut elements[..title_elements] {
            e.primitive.translate(Pt::new((right - left) / 2.0, 0.0));
        }
    }
    let (width, height) = (width + left + right, height + top + bottom);
    let off = Pt::new(off.x + left, off.y + top);

    log::debug!(
        "drew a {width}x{height} scene of {} elements",
        elements.len()
    );
    Ok((
        Scene {
            width,
            height,
            background: theme.page_color(),
            elements,
            links: links(chart),
            accessible: Accessible::default(),
        },
        off,
    ))
}

/// The box around what is drawn outside the layout's area.
#[derive(Default)]
struct Reach(Option<(Pt, Pt)>);

impl Reach {
    /// Space kept between a label and the scene's edge.
    const PAD: f32 = 4.0;

    /// Takes in the box that reaches `rx` to each side of `center` and `ry` above and below.
    fn add(&mut self, center: Pt, rx: f32, ry: f32) {
        let (lo, hi) = (
            Pt::new(center.x - rx, center.y - ry),
            Pt::new(center.x + rx, center.y + ry),
        );
        self.0 = Some(match self.0 {
            Some((min, max)) => (
                Pt::new(min.x.min(lo.x), min.y.min(lo.y)),
                Pt::new(max.x.max(hi.x), max.y.max(hi.y)),
            ),
            None => (lo, hi),
        });
    }

    /// How far the box passes the left, top, right, and bottom of a `width` by `height` scene.
    fn beyond(&self, width: f32, height: f32) -> (f32, f32, f32, f32) {
        let Some((min, max)) = self.0 else {
            return (0.0, 0.0, 0.0, 0.0);
        };
        (
            (-min.x).max(0.0),
            (-min.y).max(0.0),
            (max.x - width).max(0.0),
            (max.y - height).max(0.0),
        )
    }
}

fn rect(b: BoxF) -> Vec<Segment> {
    shapes::polygon(&[
        (b.x, b.y),
        (b.right(), b.y),
        (b.right(), b.bottom()),
        (b.x, b.bottom()),
    ])
}

/// The text color for a style: its `color`, or else one that reads on its `fill`. The theme's
/// text color is kept unless it is hard to read there, as dark-theme text on a light fill is.
fn text_color(r: &Resolved, theme: &Theme) -> Color {
    if let Some(c) = r.color {
        return c;
    }
    r.fill.map_or(theme.text, |fill| text_on(fill, theme))
}

/// The theme's text color, or else one that reads on `fill`.
pub(super) fn text_on(fill: Color, theme: &Theme) -> Color {
    let fill = fill.over(theme.background);
    if contrast(theme.text, fill) >= 3.0 {
        return theme.text;
    }
    let (dark, light) = (Theme::LIGHT.text, Theme::DARK.text);
    if contrast(dark, fill) >= contrast(light, fill) {
        dark
    } else {
        light
    }
}

/// The WCAG contrast ratio of two opaque colors, from 1 to 21.
pub(crate) fn contrast(a: Color, b: Color) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// WCAG relative luminance.
fn luminance(c: Color) -> f32 {
    let channel = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

fn stroke(r: &Resolved, color: Color, width: f32, dash: Option<(f32, f32)>) -> Stroke {
    Stroke {
        width: r.stroke_width.unwrap_or(width),
        color: r.stroke.unwrap_or(color),
        dash: r.dash.unwrap_or(dash),
    }
}

pub(super) struct Painter<'a> {
    pub theme: &'a Theme,
    pub metrics: &'a dyn TextMetrics,
    pub elements: Vec<Element>,
    /// The formulas typeset so far in this render.
    pub formulas: Formulas,
}

impl<'a> Painter<'a> {
    pub(super) fn new(theme: &'a Theme, metrics: &'a dyn TextMetrics) -> Self {
        Painter {
            theme,
            metrics,
            elements: Vec::new(),
            formulas: Formulas::default(),
        }
    }
}

impl Painter<'_> {
    fn push(&mut self, owner: Owner, primitive: Primitive) {
        self.elements.push(Element { owner, primitive });
    }

    pub(super) fn path(
        &mut self,
        owner: Owner,
        segments: Vec<Segment>,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    ) {
        self.push(
            owner,
            Primitive::Path {
                clip: None,
                segments,
                fill,
                stroke,
            },
        );
    }

    fn text(
        &mut self,
        owner: Owner,
        text: String,
        center: Pt,
        size: f32,
        color: Color,
        style: TextStyle,
    ) {
        self.push(
            owner,
            Primitive::Text {
                text,
                center,
                size,
                color,
                style,
            },
        );
    }

    /// Lines of styled spans centered as a block on `center`, one text run per span.
    pub(super) fn lines(&mut self, owner: Owner, lines: &[Vec<Span>], center: Pt, color: Color) {
        if lines.iter().flatten().any(Span::marked) {
            return self.rich_lines(owner, lines, center, color);
        }
        let (lh, size) = (self.theme.line_height, self.theme.font_size);
        let width = |text: &str, style| self.metrics.styled_width(text, size, style);
        let top = center.y - lh * (lines.len() as f32 - 1.0) / 2.0;
        let mut runs = Vec::new();
        for (k, line) in lines.iter().enumerate() {
            let y = top + lh * k as f32;
            let total: f32 = line.iter().map(|s| width(&s.text, style_of(s))).sum();
            let mut x = center.x - total / 2.0;
            for span in line {
                let style = style_of(span);
                let trimmed = span.text.trim();
                if !trimmed.is_empty() {
                    let lead = &span.text[..span.text.len() - span.text.trim_start().len()];
                    let left = x + width(lead, style);
                    let mid = left + width(trimmed, style) / 2.0;
                    let color = span.color.unwrap_or(color);
                    runs.push((trimmed.to_owned(), Pt::new(mid, y), style, color));
                }
                x += width(&span.text, style);
            }
        }
        for (text, at, style, color) in runs {
            self.text(owner, text, at, size, color, style);
        }
    }

    /// [`lines`](Self::lines) with their left edges on one line.
    fn lines_left(&mut self, owner: Owner, lines: &[Vec<Span>], center: Pt, color: Color) {
        let (m, f) = (self.metrics, &self.formulas);
        let out = mathtext::draw_lines_left(m, f, self.theme, lines, center, color);
        for primitive in out {
            self.push(owner, primitive);
        }
    }

    /// `lines` with formulas or marked text: each line is a row of runs on one baseline, as tall
    /// as `mathtext::line_box` says, and the block is centered on `center`. A line of plain text
    /// is a line height tall with its text on the line's center.
    fn rich_lines(&mut self, owner: Owner, lines: &[Vec<Span>], center: Pt, color: Color) {
        let out = mathtext::draw_lines(
            self.metrics,
            &self.formulas,
            self.theme,
            lines,
            center,
            color,
        );
        for primitive in out {
            self.push(owner, primitive);
        }
    }

    fn node(
        &mut self,
        i: usize,
        node: &Node,
        lines: &[Vec<Span>],
        s: &Resolved,
        b: BoxF,
        o: Outline,
    ) {
        let owner = Owner::Node(i);
        let theme = self.theme;
        let hollow = o.hollow;
        // A collapsed subgraph keeps its cluster colors (FLOWMO-15), and a note is drawn in
        // them as notes beside nodes are.
        let (fill, border, ink) = if matches!(node.shape, Shape::Collapsed | Shape::Note) {
            (
                theme.cluster_fill,
                theme.cluster_stroke,
                theme.cluster_stroke,
            )
        } else {
            (theme.node_fill, theme.node_stroke, theme.edge)
        };
        let line = stroke(s, border, if hollow { 0.75 } else { 1.0 }, None);
        let ink = Some(s.stroke.unwrap_or(ink));
        if !o.body.is_empty() {
            if hollow {
                self.path(owner, o.body, s.fill, Some(line));
            } else if o.solid {
                self.path(owner, o.body, Some(s.fill.unwrap_or(theme.edge)), None);
            } else if o.ghost {
                self.path(owner, o.body, None, None);
            } else if o.bare {
                self.path(owner, o.body, Some(s.fill.unwrap_or(fill)), None);
            } else {
                self.path(owner, o.body, Some(s.fill.unwrap_or(fill)), Some(line));
            }
        }
        for p in o.parts {
            self.path(owner, p, Some(s.fill.unwrap_or(fill)), Some(line));
        }
        for l in o.lines {
            self.path(owner, l, None, Some(line));
        }
        let dashed = Stroke {
            dash: Some((3.0, 3.0)),
            ..line
        };
        for l in o.dashed {
            self.path(owner, l, None, Some(dashed));
        }
        for d in o.dots {
            self.path(owner, d, ink, None);
        }
        if node
            .metadata
            .iter()
            .any(|(k, v)| k == "business" && v == "true")
            && let Some(slash) = shapes::business_marker(node.shape, b)
        {
            self.path(owner, slash, None, Some(line));
        }
        if let Some(record) = &node.record {
            self.record(owner, record, s, b);
        } else if !node.sections.is_empty() {
            self.compartments(owner, node, lines, s, b);
        } else if shapes::has_label(node.shape) {
            let center = shapes::text_box(node.shape, b).center();
            let color = match node.shape {
                // The label is under the figure, on the page.
                Shape::Actor | Shape::AwesomeActor | Shape::HollowActor => {
                    s.color.unwrap_or(theme.text)
                }
                _ => text_color(s, theme),
            };
            if node.label.listed()
                || (node.shape == Shape::Note && node.label.delim == crate::flowchart::Delim::Latex)
            {
                self.lines_left(owner, lines, center, color);
            } else {
                self.lines(owner, lines, center, color);
            }
        }
    }

    /// The fields of a DOT record and the rules between them (DOT-3).
    fn record(&mut self, owner: Owner, record: &Record, s: &Resolved, b: BoxF) {
        let theme = self.theme;
        let (fields, texts) = record_fields(record, self.metrics, theme, &self.formulas);
        let color = text_color(s, theme);
        let rule = stroke(s, theme.node_stroke, 1.0, None);
        let (areas, rules) = fields.place(Area {
            x: b.x,
            y: b.y,
            w: b.w,
            h: b.h,
        });
        for r in rules {
            let (Rule::Across(r) | Rule::Down(r)) = r;
            let line = vec![
                Segment::Move(Pt::new(r.x, r.y)),
                Segment::Line(Pt::new(r.x + r.w, r.y + r.h)),
            ];
            self.path(owner, line, None, Some(rule));
        }
        for ((a, lines), (_, align)) in areas.iter().zip(&texts).zip(record.texts()) {
            let size = |lines: &[Vec<Span>]| {
                mathtext::block_size(self.metrics, &self.formulas, theme, lines)
            };
            let mut y = a.y + (a.h - size(lines).1) / 2.0;
            let placed: Vec<(Pt, &[Vec<Span>])> = lines
                .chunks(1)
                .enumerate()
                .map(|(k, line)| {
                    let (w, h) = size(line);
                    let x = match align.get(k).copied().unwrap_or_default() {
                        Align::Center => a.x + a.w / 2.0,
                        Align::Left => a.x + FIELD_PAD.0 + w / 2.0,
                        Align::Right => a.x + a.w - FIELD_PAD.0 - w / 2.0,
                    };
                    y += h;
                    (Pt::new(x, y - h / 2.0), line)
                })
                .collect();
            for (center, line) in placed {
                self.lines(owner, line, center, color);
            }
        }
    }

    /// The title, rules, and rows of a compartment node (LANGS-3).
    fn compartments(
        &mut self,
        owner: Owner,
        node: &Node,
        title: &[Vec<Span>],
        s: &Resolved,
        b: BoxF,
    ) {
        let theme = self.theme;
        let c = Compartments::of(node, self.metrics, theme, &self.formulas);
        let color = text_color(s, theme);
        let rule = stroke(s, theme.node_stroke, 1.0, None);
        let center = Pt::new(b.x + b.w / 2.0, b.y + c.title / 2.0);
        self.lines(owner, title, center, color);
        let size = theme.font_size;
        let mut y = b.y + c.title;
        for (i, ((section, cols), heights)) in node
            .sections
            .iter()
            .zip(&c.columns)
            .zip(&c.rows)
            .enumerate()
        {
            // An untitled node's first section starts at its top border.
            if i > 0 || !node.untitled() {
                self.path(
                    owner,
                    vec![
                        Segment::Move(Pt::new(b.x, y)),
                        Segment::Line(Pt::new(b.right(), y)),
                    ],
                    None,
                    Some(rule),
                );
            }
            y += SECTION_PAD;
            for (row, &row_h) in section.iter().zip(heights) {
                let style = row_style(row);
                let mid = y + row_h / 2.0;
                let mut x = b.x + shapes::PAD_X;
                for (k, cell) in row.cells.iter().enumerate() {
                    let runs = cell_runs(node, row, k);
                    let w = match &runs {
                        Some(line) => {
                            mathtext::line_width(self.metrics, &self.formulas, size, line)
                        }
                        None => self.metrics.styled_width(cell, size, style),
                    };
                    if !cell.is_empty() {
                        match runs {
                            // Runs on one baseline, centered on the row.
                            Some(line) => {
                                self.rich_lines(owner, &[line], Pt::new(x + w / 2.0, mid), color)
                            }
                            None => self.text(
                                owner,
                                cell.clone(),
                                Pt::new(x + w / 2.0, mid),
                                size,
                                color,
                                style,
                            ),
                        }
                        if row.underline {
                            let under = mid + size * 0.55;
                            self.path(
                                owner,
                                vec![
                                    Segment::Move(Pt::new(x, under)),
                                    Segment::Line(Pt::new(x + w, under)),
                                ],
                                None,
                                Some(Stroke {
                                    width: 1.0,
                                    color,
                                    dash: None,
                                }),
                            );
                        }
                    }
                    let col = cols.get(k).copied().unwrap_or(w);
                    if col > 0.0 {
                        x += col + COLUMN_GAP;
                    }
                }
                y += row_h;
            }
            y += SECTION_PAD;
        }
    }

    fn edge(
        &mut self,
        i: usize,
        e: &Edge,
        s: &Resolved,
        mut points: Vec<Pt>,
        [from, to]: [&[Pt]; 2],
        reach: &mut Reach,
    ) {
        if points.len() < 2 {
            return;
        }
        let (width, dash) = line_style(e.stroke);
        let line = stroke(s, self.theme.edge, width, dash);
        let n = points.len();
        points[0] = clip(points[1], points[0], from);
        points[n - 1] = clip(points[n - 2], points[n - 1], to);
        let scale = arrow_scale(line.width);
        for (at_end, arrow) in [(false, e.start), (true, e.end)] {
            if let Some(a) = arrow {
                make_room(&mut points, at_end, cap_len(a, scale) + LEAD + SWING);
            }
        }
        let n = points.len();
        let owner = Owner::Edge(i);
        let first = self.elements.len();
        let solid = Stroke { dash: None, ..line };
        // Labels beside each end, before the markers move the line's ends (LANGS-3).
        let ends = [
            (e.start_label.as_ref(), points[0], points[1], points[n - 1]),
            (
                e.end_label.as_ref(),
                points[n - 1],
                points[n - 2],
                points[0],
            ),
        ];
        // The markers of class and ER diagrams go over the line.
        let mut late = Vec::new();
        for (at_end, arrow) in [(false, e.start), (true, e.end)] {
            if let Some(a) = arrow {
                let (end, prev) = if at_end { (n - 1, n - 2) } else { (0, 1) };
                let (marks, inner) = cap(a, points[prev], points[end], line.width);
                if matches!(a, Arrow::Point | Arrow::Cross | Arrow::Circle) {
                    for m in marks {
                        self.mark(owner, m, line.color, solid);
                    }
                } else {
                    late.extend(marks);
                }
                points[end] = inner;
            }
        }
        self.path(owner, rounded_polyline(&points, CORNER), None, Some(line));
        for m in late {
            self.mark(owner, m, line.color, solid);
        }
        for (label, tip, toward, other) in ends {
            if let Some(l) = label {
                let d = unit(tip, toward);
                let spans = plantuml_runs(l);
                let (w, h) = end_label_size(self.metrics, &self.formulas, self.theme, &spans);
                // Back from the end and off to one side of the line, past any marker, in the
                // room `Measure::end_label` asks for. A loop's are inside it (LAYOUT-9).
                let inward = if e.from == e.to {
                    Pt::new(other.x - tip.x, other.y - tip.y)
                } else {
                    Pt::new(-d.y, d.x)
                };
                let center = if d.y.abs() > d.x.abs() {
                    Pt::new(
                        tip.x + d.x * 22.0 + inward.x.signum() * (12.0 + w / 2.0),
                        tip.y + d.y.signum() * (10.0 + h / 2.0),
                    )
                } else {
                    Pt::new(
                        tip.x + d.x.signum() * (8.0 + w / 2.0),
                        tip.y + d.y * 22.0 + inward.y.signum() * (6.0 + h / 2.0),
                    )
                };
                reach.add(center, w / 2.0 + Reach::PAD, h / 2.0 + Reach::PAD);
                self.lines(owner, &spans, center, self.theme.text);
            }
        }
        // A wide line and its markers pass the layout's area too.
        for e in &self.elements[first..] {
            if let Primitive::Path {
                segments, stroke, ..
            } = &e.primitive
            {
                let half = stroke.map_or(0.0, |s| s.width / 2.0);
                for s in segments {
                    match *s {
                        Segment::Move(p) | Segment::Line(p) => reach.add(p, half, half),
                        Segment::Arc { radii, to, .. } => {
                            reach.add(to, radii.x + half, radii.y + half);
                        }
                        Segment::Cubic { c1, c2, to } => {
                            for p in [c1, c2, to] {
                                reach.add(p, half, half);
                            }
                        }
                        Segment::Close => {}
                    }
                }
            }
        }
    }

    fn mark(
        &mut self,
        owner: Owner,
        (segments, mark): (Vec<Segment>, Mark),
        ink: Color,
        line: Stroke,
    ) {
        match mark {
            Mark::Fill => self.path(owner, segments, Some(ink), None),
            Mark::Stroke => self.path(owner, segments, None, Some(line)),
            Mark::Hollow => self.path(owner, segments, Some(self.theme.background), Some(line)),
        }
    }
}

/// How a marker's path is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    /// Filled with the line's color.
    Fill,
    /// Stroked like the line, solid.
    Stroke,
    /// Filled with the background and stroked, hiding the line under it.
    Hollow,
}

/// Where the edges end on each side of each node and subgraph.
struct Sides {
    /// The ends on each side, in order along it.
    ends: Vec<Vec<SideEnd>>,
    /// The side and the place in it of each edge's ends.
    places: HashMap<(usize, usize), (usize, usize)>,
}

struct SideEnd {
    /// Where it is along the side.
    at: f32,
    /// How far its arrowhead or line reaches to either side of that.
    half: f32,
    /// The edge, and which end of it.
    of: (usize, usize),
}

impl Sides {
    /// From each edge's index, route, endpoints, and how far each end reaches to either side.
    fn new<'a, K: Copy + Eq + std::hash::Hash>(
        edges: impl Iterator<Item = (usize, &'a [Pt], [K; 2], [f32; 2])>,
    ) -> Self {
        let mut sides: HashMap<(K, [bool; 2]), Vec<SideEnd>> = HashMap::new();
        for (i, points, at, half) in edges {
            let n = points.len();
            if n < 2 {
                continue;
            }
            for (end, tip, prev) in [(0, points[0], points[1]), (1, points[n - 1], points[n - 2])] {
                let d = unit(prev, tip);
                let upright = d.y.abs() > d.x.abs();
                let (at_side, forward) = if upright { (tip.x, d.y) } else { (tip.y, d.x) };
                sides
                    .entry((at[end], [upright, forward > 0.0]))
                    .or_default()
                    .push(SideEnd {
                        at: at_side,
                        half: half[end],
                        of: (i, end),
                    });
            }
        }
        let mut places = HashMap::new();
        let mut ends: Vec<Vec<SideEnd>> = sides.into_values().collect();
        for (side, ends) in ends.iter_mut().enumerate() {
            ends.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.of.cmp(&b.of)));
            for (k, end) in ends.iter().enumerate() {
                places.insert(end.of, (side, k));
            }
        }
        Self { ends, places }
    }

    /// Moves an end of an edge along its side, unless it would come too near the one beside it.
    fn shift(&mut self, edge: usize, end: usize, by: Pt) -> bool {
        let Some(&(side, k)) = self.places.get(&(edge, end)) else {
            return true;
        };
        let ends = &mut self.ends[side];
        let by = by.x + by.y;
        let SideEnd { at, half, .. } = ends[k];
        let next = if by > 0.0 {
            ends.get(k + 1)
        } else {
            k.checked_sub(1).and_then(|k| ends.get(k))
        };
        if next.is_some_and(|next| (next.at - at).abs() - by.abs() < half + next.half) {
            return false;
        }
        ends[k].at = at + by;
        true
    }
}

/// Removes a short jog between parallel runs at either end of a route, by moving the end run onto
/// the line of the run before it, so near-aligned nodes connect straight. `from` and `to` are the
/// outlines of the shapes at the ends: the wider one is across the run, the longer the jog may be.
/// An empty outline allows the least. `shift` moves an end (0 or 1) if it has room there.
fn straighten(
    points: &mut Vec<Pt>,
    [from, to]: [&[Pt]; 2],
    mut shift: impl FnMut(usize, Pt) -> bool,
) {
    let jog = |p: &[Pt], [a, b, c, d]: [usize; 4], outline: &[Pt]| {
        let shift = Pt::new(p[b].x - p[c].x, p[b].y - p[c].y);
        let parallel = unit(p[a], p[b]) == unit(p[c], p[d]);
        let across = |of: fn(&Pt) -> f32| {
            let (lo, hi) = (outline.iter().map(of))
                .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
            (hi - lo).max(0.0)
        };
        let size = if shift.x.abs() > shift.y.abs() {
            across(|p| p.x)
        } else {
            across(|p| p.y)
        };
        let limit = (size * NUDGE_SHARE).clamp(NUDGE, MAX_NUDGE);
        (parallel && shift.x.hypot(shift.y) < limit).then_some(shift)
    };
    let n = points.len();
    if n >= 4
        && let Some(s) = jog(points, [n - 4, n - 3, n - 2, n - 1], to)
        && shift(1, s)
    {
        for p in &mut points[n - 2..] {
            *p = Pt::new(p.x + s.x, p.y + s.y);
        }
        points.dedup();
    }
    let n = points.len();
    if n >= 4
        && let Some(s) = jog(points, [3, 2, 1, 0], from)
        && shift(0, s)
    {
        for p in &mut points[..2] {
            *p = Pt::new(p.x + s.x, p.y + s.y);
        }
        points.dedup();
    }
    // Drop the corners that straightening left in the middle of a straight run.
    let mut k = 1;
    while k + 1 < points.len() {
        if unit(points[k - 1], points[k]) == unit(points[k], points[k + 1]) {
            points.remove(k);
        } else {
            k += 1;
        }
    }
}

/// Moves the last jog of a route (the first when `at_end` is false) back from that end until
/// the run after it is at least `need` long, so its curve does not bend under the arrowhead.
fn make_room(points: &mut Vec<Pt>, at_end: bool, need: f32) {
    if !at_end {
        points.reverse();
    }
    loop {
        let n = points.len();
        if n < 4 {
            break;
        }
        let (a, b, c, d) = (points[n - 4], points[n - 3], points[n - 2], points[n - 1]);
        let din = unit(a, b);
        let run = dist(c, d);
        if din != unit(c, d) || run >= need {
            break;
        }
        let shift = (need - run).min((dist(a, b) - SWING).max(0.0));
        points[n - 3] = step(b, din, -shift);
        points[n - 2] = step(c, din, -shift);
        if shift >= need - run || n < 6 {
            break;
        }
        // The run before the jog is too short to move it back: fold it and the jog before it
        // into one jog, from where that one starts.
        let (j, k) = (points[n - 6], points[n - 5]);
        if unit(j, k) != din {
            break;
        }
        // Both jogs together, starting where the first one does.
        let (b, c) = (points[n - 3], points[n - 2]);
        let corner = Pt::new(a.x + c.x - b.x, a.y + c.y - b.y);
        points.splice(n - 5..n - 1, [k, corner]);
        points.dedup();
    }
    if !at_end {
        points.reverse();
    }
}

/// The width and dashes of an edge without a style of its own.
fn line_style(line: Line) -> (f32, Option<(f32, f32)>) {
    match line {
        Line::Thick => (3.5, None),
        Line::Dotted => (2.0, Some((3.0, 3.0))),
        _ => (1.5, None),
    }
}

/// How much an edge's arrowheads grow with its width.
fn arrow_scale(width: f32) -> f32 {
    1.0 + (width - 1.5).max(0.0) / 4.0
}

/// How far back from the tip an arrowhead reaches.
fn cap_len(arrow: Arrow, scale: f32) -> f32 {
    match arrow {
        Arrow::Point => ARROW * scale,
        Arrow::Circle | Arrow::HollowCircle | Arrow::Square | Arrow::HollowSquare => 8.0 * scale,
        Arrow::CirclePlus => 12.0 * scale,
        Arrow::Tee => 5.0 * scale,
        Arrow::Cross => 7.0 * scale + 1.0,
        Arrow::Triangle | Arrow::HollowInverted => TRIANGLE * scale,
        Arrow::Inverted => ARROW * scale,
        Arrow::Diamond | Arrow::HollowDiamond => DIAMOND * scale,
        Arrow::ZeroOne | Arrow::One | Arrow::ZeroMany | Arrow::OneMany => CROW * scale,
    }
}

/// How wide an arrowhead is across its line.
fn cap_width(arrow: Arrow, scale: f32) -> f32 {
    let w = match arrow {
        Arrow::Point | Arrow::Inverted => ARROW,
        Arrow::Circle | Arrow::HollowCircle | Arrow::Square | Arrow::HollowSquare => 8.0,
        Arrow::CirclePlus | Arrow::Tee | Arrow::One | Arrow::ZeroOne => 12.0,
        Arrow::Cross => 7.0,
        Arrow::Triangle | Arrow::HollowInverted => 1.1 * TRIANGLE,
        Arrow::Diamond | Arrow::HollowDiamond => 0.7 * DIAMOND,
        Arrow::ZeroMany | Arrow::OneMany => 14.0,
    };
    w * scale
}

/// Length of a hollow triangle.
const TRIANGLE: f32 = 13.0;
/// Length of a diamond.
const DIAMOND: f32 = 16.0;
/// How far back from the end a crow's-foot marker reaches.
const CROW: f32 = 22.0;

/// The longest jog `straighten` removes: this share of the shape's size across the run, from
/// `NUDGE` to `MAX_NUDGE`.
const NUDGE_SHARE: f32 = 0.1;
const NUDGE: f32 = 2.0;
const MAX_NUDGE: f32 = 10.0;

/// Moves the end `end` of the segment from `prev` along its direction onto `boundary`.
fn clip(prev: Pt, end: Pt, boundary: &[Pt]) -> Pt {
    let dir = unit(prev, end);
    shapes::ray_hit(boundary, prev, dir, 0.0).unwrap_or(end)
}

fn unit(a: Pt, b: Pt) -> Pt {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy).max(f32::EPSILON);
    Pt::new(dx / len, dy / len)
}

/// The marks of an arrowhead at `tip`, pointing away from `prev`, and the point where the line
/// should stop.
fn cap(arrow: Arrow, prev: Pt, tip: Pt, width: f32) -> (Vec<(Vec<Segment>, Mark)>, Pt) {
    let d = unit(prev, tip);
    let n = Pt::new(-d.y, d.x);
    let scale = arrow_scale(width);
    let along =
        |k: f32, side: f32| Pt::new(tip.x - d.x * k + n.x * side, tip.y - d.y * k + n.y * side);
    let poly = |pts: &[Pt]| shapes::polygon(&pts.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
    let bar = |k: f32| -> Vec<Segment> {
        vec![
            Segment::Move(along(k, 6.0 * scale)),
            Segment::Line(along(k, -6.0 * scale)),
        ]
    };
    let ring = |k: f32| {
        let r = 4.0 * scale;
        (shapes::ellipse(along(k, 0.0), r, r), Mark::Hollow)
    };
    // Three lines from a point on the line out to the end, spread across it.
    let foot = || -> Vec<(Vec<Segment>, Mark)> {
        let root = along(11.0 * scale, 0.0);
        [-7.0, 0.0, 7.0]
            .into_iter()
            .map(|side| {
                (
                    vec![Segment::Move(root), Segment::Line(along(0.0, side * scale))],
                    Mark::Stroke,
                )
            })
            .collect()
    };
    match arrow {
        Arrow::Point => {
            let len = ARROW * scale;
            let half = len / 2.0;
            let head = poly(&[tip, along(len, half), along(len, -half)]);
            (vec![(head, Mark::Fill)], along(len - 1.0, 0.0))
        }
        Arrow::Circle => {
            let r = 4.0 * scale;
            (
                vec![(shapes::ellipse(along(r, 0.0), r, r), Mark::Fill)],
                along(r, 0.0),
            )
        }
        Arrow::HollowCircle => (vec![ring(4.0 * scale)], along(8.0 * scale, 0.0)),
        Arrow::CirclePlus => {
            let r = 6.0 * scale;
            let line = |a: Pt, b: Pt| (vec![Segment::Move(a), Segment::Line(b)], Mark::Stroke);
            (
                vec![
                    (shapes::ellipse(along(r, 0.0), r, r), Mark::Hollow),
                    line(tip, along(2.0 * r, 0.0)),
                    line(along(r, r), along(r, -r)),
                ],
                along(2.0 * r, 0.0),
            )
        }
        Arrow::Square | Arrow::HollowSquare => {
            let (len, half) = (8.0 * scale, 4.0 * scale);
            let head = poly(&[
                along(0.0, half),
                along(len, half),
                along(len, -half),
                along(0.0, -half),
            ]);
            let mark = if arrow == Arrow::Square {
                Mark::Fill
            } else {
                Mark::Hollow
            };
            (vec![(head, mark)], along(len, 0.0))
        }
        Arrow::Tee => (vec![(bar(4.0 * scale), Mark::Stroke)], tip),
        Arrow::Triangle => {
            let len = TRIANGLE * scale;
            let half = len * 0.55;
            let head = poly(&[tip, along(len, half), along(len, -half)]);
            (vec![(head, Mark::Hollow)], along(len, 0.0))
        }
        Arrow::Inverted | Arrow::HollowInverted => {
            let (len, half, mark) = if arrow == Arrow::Inverted {
                (ARROW * scale, ARROW * scale / 2.0, Mark::Fill)
            } else {
                (TRIANGLE * scale, TRIANGLE * scale * 0.55, Mark::Hollow)
            };
            let head = poly(&[along(len, 0.0), along(0.0, half), along(0.0, -half)]);
            (vec![(head, mark)], along(len, 0.0))
        }
        Arrow::Diamond | Arrow::HollowDiamond => {
            let len = DIAMOND * scale;
            let half = len * 0.35;
            let head = poly(&[
                tip,
                along(len / 2.0, half),
                along(len, 0.0),
                along(len / 2.0, -half),
            ]);
            let mark = if arrow == Arrow::Diamond {
                Mark::Fill
            } else {
                Mark::Hollow
            };
            (vec![(head, mark)], along(len, 0.0))
        }
        Arrow::One => (
            vec![
                (bar(6.0 * scale), Mark::Stroke),
                (bar(11.0 * scale), Mark::Stroke),
            ],
            tip,
        ),
        Arrow::ZeroOne => (
            vec![(bar(6.0 * scale), Mark::Stroke), ring(16.0 * scale)],
            tip,
        ),
        Arrow::OneMany => {
            let mut marks = foot();
            marks.push((bar(15.0 * scale), Mark::Stroke));
            (marks, tip)
        }
        Arrow::ZeroMany => {
            let mut marks = foot();
            marks.push(ring(17.0 * scale));
            (marks, tip)
        }
        Arrow::Cross => {
            let r = 3.5 * scale;
            let c = along(r + 1.0, 0.0);
            let arm = |k: f32| -> Vec<Segment> {
                vec![
                    Segment::Move(Pt::new(
                        c.x + (d.x + n.x * k) * r,
                        c.y + (d.y + n.y * k) * r,
                    )),
                    Segment::Line(Pt::new(
                        c.x - (d.x + n.x * k) * r,
                        c.y - (d.y + n.y * k) * r,
                    )),
                ]
            };
            (
                vec![(arm(1.0), Mark::Stroke), (arm(-1.0), Mark::Stroke)],
                tip,
            )
        }
    }
}

fn dist(a: Pt, b: Pt) -> f32 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn step(p: Pt, d: Pt, k: f32) -> Pt {
    Pt::new(p.x + d.x * k, p.y + d.y * k)
}

/// A polyline whose corners are rounded with radius up to `radius`. A short jog between two
/// parallel runs becomes one S-curve.
pub(super) fn rounded_polyline(points: &[Pt], radius: f32) -> Vec<Segment> {
    let n = points.len();
    let mut out = vec![Segment::Move(points[0])];
    let mut k = 1;
    while k + 1 < n {
        let (a, b, c) = (points[k - 1], points[k], points[k + 1]);
        let (din, dout) = (unit(a, b), unit(b, c));
        let cross = din.x * dout.y - din.y * dout.x;
        // The run before this corner may already be half used by the previous corner.
        let len_in = if k == 1 { dist(a, b) } else { dist(a, b) / 2.0 };
        if k + 2 < n && dist(b, c) < JOG {
            let d = points[k + 2];
            let len_out = if k + 3 == n {
                dist(c, d)
            } else {
                dist(c, d) / 2.0
            };
            if unit(c, d) == din && cross.abs() > 1e-3 {
                let s = step(b, din, -SWING.min(len_in));
                let e = step(c, din, SWING.min(len_out));
                out.push(Segment::Line(s));
                out.push(Segment::Cubic {
                    c1: b,
                    c2: c,
                    to: e,
                });
                k += 2;
                continue;
            }
        }
        let r = radius.min(len_in).min(dist(b, c) / 2.0);
        if cross.abs() < 1e-3 || r <= 0.0 {
            out.push(Segment::Line(b));
        } else {
            out.push(Segment::Line(step(b, din, -r)));
            out.push(Segment::Arc {
                radii: Pt::new(r, r),
                large: false,
                sweep: cross > 0.0,
                to: step(b, dout, r),
            });
        }
        k += 1;
    }
    out.push(Segment::Line(points[n - 1]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Approx;

    #[test]
    fn long_labels_wrap_quickly() {
        let theme = Theme::default();
        let px = Px::new(&Approx, &theme);
        let words: Vec<String> = (0..100_000).map(|i| format!("word{i}")).collect();
        let start = cpu_time::ThreadTime::now();
        let lines = px.wrap(&[vec![Span::plain(words.join(" "))]], WRAP);
        assert!(lines.len() > 1_000, "{}", lines.len());
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }

    /// Every row of a table, plain or with a formula, has a middle, top to bottom, and `row`
    /// agrees with `rows`.
    #[test]
    fn row_middles_cover_every_row() {
        let theme = Theme::default();
        let px = Px::new(&Approx, &theme);
        for src in [
            "@startjson\n{\"a\": 1, \"b\": \"x\", \"c\": {\"d\": 1}}\n@endjson\n",
            "@startjson\n{\"a\": 1, \"b\": \"<latex>\\\\frac{x}{y}</latex>\", \"c\": 2}\n@endjson\n",
            "classDiagram\n  class A[\"two\\nlines\"] {\n    +x\n    +y()\n  }\n",
        ] {
            let lowered = crate::diagram::lower(src);
            let crate::diagram::Diagram::Graph(chart) = &lowered.diagram else {
                panic!("not a graph: {src}");
            };
            let node = chart
                .nodes
                .iter()
                .find(|n| !n.sections.is_empty())
                .expect("a table");
            let all = px.rows(node).expect("rows");
            let title = if node.untitled() {
                0
            } else {
                node.label.spans().len()
            };
            let rows: usize = node.sections.iter().map(Vec::len).sum();
            assert_eq!(all.len(), title + rows, "{src}");
            assert!(all.windows(2).all(|w| w[0] < w[1]), "{all:?} {src}");
            for (k, &mid) in all.iter().enumerate() {
                assert_eq!(px.row(node, k), Some(mid));
            }
            assert_eq!(px.row(node, all.len()), None);
        }
    }
}
