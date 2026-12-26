//! Formulas inside label lines (LEMB-4): a line is a row of text runs and formula runs on a
//! common baseline.
//!
//! Text is placed by the center of its line (`dominant-baseline: central`), so a formula, which
//! is placed by its baseline, needs the baseline's distance below that center. `TextMetrics`
//! has no ascent, so the distance is the constant [`BASELINE`]. Text of its own size
//! (PlantUML's `<size:20>`) is set on the same baseline.
//!
//! A formula is typeset for its width, its height, and its paths, and a diagram asks for each
//! many times, so a render keeps a [`Formulas`] cache of what it has typeset.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::decor::{hline, rect};
use super::git::ink;
use super::{Color, Element, Owner, Primitive, Pt, TextMetrics, TextStyle, Theme};
use crate::flowchart::{Delim, Label, Span, trim_lines};

/// The text style of a span.
pub(super) fn style_of(s: &Span) -> TextStyle {
    TextStyle {
        bold: s.bold,
        italic: s.italic,
    }
}

/// The formulas of one render, typeset once each. A handle: clones share the cache. It is keyed
/// on the span's text, which holds the delimiters and so says the language and style too.
#[derive(Clone, Default)]
pub(super) struct Formulas(Rc<RefCell<HashMap<String, Option<Rc<Inline>>>>>);

impl Formulas {
    /// The typeset formula of a formula span; `None` for a text span, a formula that does not
    /// typeset, and a build without the `math` feature.
    pub(super) fn inline(&self, span: &Span) -> Option<Rc<Inline>> {
        if !span.math {
            return None;
        }
        if let Some(hit) = self.0.borrow().get(&span.text) {
            return hit.clone();
        }
        let made = typeset(span).map(Rc::new);
        self.0.borrow_mut().insert(span.text.clone(), made.clone());
        made
    }

    /// How many distinct formulas are held.
    #[cfg(all(test, feature = "math"))]
    fn len(&self) -> usize {
        self.0.borrow().len()
    }
}

/// The width of a span in text of `size`: a formula that typesets is its own width, anything
/// else is text, of its own size if it has one.
pub(super) fn span_width(
    metrics: &(impl TextMetrics + ?Sized),
    formulas: &Formulas,
    size: f32,
    s: &Span,
) -> f32 {
    match formulas.inline(s) {
        Some(f) => f.width * size,
        None => metrics.styled_width(&s.text, own_size(s, size), style_of(s)),
    }
}

/// The size of a span's text in text of `size`.
fn own_size(s: &Span, size: f32) -> f32 {
    s.size.map_or(size, |n| n as f32)
}

/// The width of a row of runs in text of `size`.
pub(super) fn line_width(
    metrics: &(impl TextMetrics + ?Sized),
    formulas: &Formulas,
    size: f32,
    line: &[Span],
) -> f32 {
    line.iter()
        .map(|s| span_width(metrics, formulas, size, s))
        .sum()
}

/// Whether some line of `lines` may not be a line height tall ([`Span::tall`]).
pub(super) fn tall(lines: &[Vec<Span>]) -> bool {
    lines.iter().flatten().any(Span::tall)
}

/// Appends `text` in the style of `like` to `line`, merging it into the last span when the style
/// matches.
fn push_span(line: &mut Vec<Span>, text: &str, like: &Span) {
    match line.last_mut() {
        Some(s) if s.same_style(like) => s.text.push_str(text),
        // The style alone: cloning `like` would copy its text, the whole line when wrapping.
        _ => line.push(like.like(text)),
    }
}

/// `lines` with each line wider than `max` broken at spaces; a word wider than `max` keeps
/// a line of its own.
pub(super) fn wrap(
    metrics: &(impl TextMetrics + ?Sized),
    formulas: &Formulas,
    size: f32,
    lines: &[Vec<Span>],
    max: f32,
) -> Vec<Vec<Span>> {
    let width = |line: &[Span]| line_width(metrics, formulas, size, line);
    let mut out = Vec::new();
    for line in lines {
        if width(line) <= max {
            out.push(line.clone());
            continue;
        }
        // Words, each a run of spans without spaces.
        let mut words: Vec<Vec<Span>> = vec![Vec::new()];
        for span in line {
            // A formula is one unbreakable piece of the word it touches.
            if span.math {
                let last = words.len() - 1;
                words[last].push(span.clone());
                continue;
            }
            for (k, part) in span.text.split(' ').enumerate() {
                if k > 0 && !words.last().is_some_and(Vec::is_empty) {
                    words.push(Vec::new());
                }
                if !part.is_empty() {
                    let last = words.len() - 1;
                    push_span(&mut words[last], part, span);
                }
            }
        }
        let plain = Span::plain(" ");
        let space = width(std::slice::from_ref(&plain));
        let mut cur: Vec<Span> = Vec::new();
        let mut cur_w = 0.0;
        for word in words.into_iter().filter(|w| !w.is_empty()) {
            let ww = width(&word);
            // The space between two words of a style that shows on it is in that style.
            let (gap, gap_w) = match cur.last() {
                Some(s) if s.marked() && s.same_style(&word[0]) => {
                    let gap = s.like(" ");
                    let w = width(std::slice::from_ref(&gap));
                    (gap, w)
                }
                _ => (plain.clone(), space),
            };
            if !cur.is_empty() && cur_w + gap_w + ww > max {
                out.push(std::mem::take(&mut cur));
                cur_w = 0.0;
            }
            if !cur.is_empty() {
                push_span(&mut cur, " ", &gap);
                cur_w += gap_w;
            }
            for s in &word {
                if s.math {
                    cur.push(s.clone());
                } else {
                    push_span(&mut cur, &s.text, s);
                }
            }
            cur_w += ww;
        }
        out.push(cur);
    }
    out
}

/// The runs of `lines` when some line holds a formula or PlantUML markup, else `None` (the lines
/// are plain text). For diagrams whose text is kept as source lines (sequence diagrams).
pub(super) fn source_runs(lines: &[String], delim: Delim) -> Option<Vec<Vec<Span>>> {
    lines
        .iter()
        .any(|l| delim.styled(l))
        .then(|| lines.iter().map(|l| delim.runs(l)).collect())
}

/// The runs of `text`, the plain string of a painter that keeps its text as strings (Gantt,
/// timing, chronology; PCREO-3), when `tags` says it is PlantUML text and it holds a formula,
/// markup, or a line break; else `None` and the painter draws the string as it always has.
pub(super) fn tag_runs(text: &str, tags: bool) -> Option<Vec<Vec<Span>>> {
    if !tags {
        return None;
    }
    let label = Label {
        text: text.to_owned(),
        markdown: false,
        delim: Delim::Latex,
        ..Label::default()
    };
    (label.styled() || text.contains('\n')).then(|| label.runs())
}

/// `theme` at font size `size`: the formulas of a text drawn at another size than the theme's.
pub(super) fn sized(theme: &Theme, size: f32) -> Theme {
    Theme {
        font_size: size,
        ..*theme
    }
}

/// The theme a diagram's title is set in: 1.2 times the text size.
pub(super) fn title_theme(theme: &Theme) -> Theme {
    Theme {
        font_size: theme.font_size * 1.2,
        line_height: theme.line_height * 1.2,
        ..*theme
    }
}

/// A diagram's title: its lines, set in [`title_theme`].
pub(super) struct Title {
    lines: Vec<Vec<Span>>,
    big: Theme,
    pub w: f32,
    pub h: f32,
}

impl Title {
    /// The title `text`, with the formulas and markup of `delim` read; `None` without a text.
    pub(super) fn new(
        text: Option<&str>,
        delim: Option<Delim>,
        metrics: &(impl TextMetrics + ?Sized),
        formulas: &Formulas,
        theme: &Theme,
    ) -> Option<Title> {
        let text = trim_lines(text?);
        if text.is_empty() {
            return None;
        }
        let lines: Vec<Vec<Span>> = match delim {
            Some(delim) => Label {
                text,
                delim,
                ..Label::default()
            }
            .runs(),
            None => text.split('\n').map(|l| vec![Span::plain(l)]).collect(),
        };
        let big = title_theme(theme);
        let (w, h) = block_size(metrics, formulas, &big, &lines);
        // One line of text takes a line of the diagram's.
        let plain = matches!(lines.as_slice(), [l] if line_box(formulas, &big, l).is_none());
        let h = if plain { theme.line_height } else { h };
        Some(Title { lines, big, w, h })
    }

    /// The title centered on `cx` with its top at `top`.
    pub(super) fn draw(
        &self,
        metrics: &(impl TextMetrics + ?Sized),
        formulas: &Formulas,
        (cx, top): (f32, f32),
    ) -> Vec<Element> {
        let center = Pt::new(cx, top + self.h / 2.0);
        draw_lines(
            metrics,
            formulas,
            &self.big,
            &self.lines,
            center,
            self.big.text,
        )
        .into_iter()
        .map(|primitive| Element {
            owner: Owner::Diagram,
            primitive,
        })
        .collect()
    }
}

/// The size of `lines` of runs: the widest line and the lines' heights added up.
pub(super) fn block_size(
    metrics: &(impl TextMetrics + ?Sized),
    formulas: &Formulas,
    theme: &Theme,
    lines: &[Vec<Span>],
) -> (f32, f32) {
    let width = |l: &Vec<Span>| line_width(metrics, formulas, theme.font_size, l);
    let w = lines.iter().map(width).fold(0.0, f32::max);
    let h = lines
        .iter()
        .map(|l| line_box(formulas, theme, l).map_or(theme.line_height, |(a, d)| a + d))
        .sum();
    (w, h)
}

/// How far below the center of a text line its baseline is, in em: half the x-height of a
/// typical sans face plus a little, as `dominant-baseline: central` places it.
pub(super) const BASELINE: f32 = 0.35;

/// Space added above and below a formula in its line, in pixels.
const PAD: f32 = 1.0;

/// A typeset formula run and its size in em.
///
/// `width` is the formula's box widened by the ink that reaches left of it (`Formula::left`), and
/// `place` moves the formula right by that much, so the ink lies inside the run's box.
#[cfg(feature = "math")]
pub(super) struct Inline {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    formula: crate::math::Formula,
}

#[cfg(not(feature = "math"))]
#[allow(dead_code)]
pub(super) struct Inline {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
}

/// The formula of a formula span, typeset in the style of its delimiters (display for Mermaid's
/// `$$`, text for PlantUML's `<latex>`); `None` for a text span, a formula that does not
/// typeset, and a build without the `math` feature.
#[cfg(feature = "math")]
fn typeset(span: &Span) -> Option<Inline> {
    let formula = span.typeset()?.ok()?;
    Some(Inline {
        width: formula.left + formula.width,
        ascent: formula.ascent,
        descent: formula.descent.max(0.0),
        formula,
    })
}

#[cfg(not(feature = "math"))]
fn typeset(_: &Span) -> Option<Inline> {
    None
}

#[cfg(feature = "math")]
impl Inline {
    /// The formula's primitives, the left edge of its ink on the baseline at `origin`.
    pub(super) fn place(
        &self,
        origin: super::Pt,
        size: f32,
        color: super::Color,
    ) -> Vec<super::Primitive> {
        let at = super::Pt::new(origin.x + self.formula.left * size, origin.y);
        self.formula.place(at, size, color)
    }
}

#[cfg(not(feature = "math"))]
#[allow(dead_code)]
impl Inline {
    pub(super) fn place(&self, _: super::Pt, _: f32, _: super::Color) -> Vec<super::Primitive> {
        Vec::new()
    }
}

/// The height of `line` above and below its baseline, or `None` when it has no formula that
/// typesets and no text of its own size (the line is then plain text, one line height tall and
/// centered).
///
/// Each side is the largest of its texts' (half a line height for the size of the text, shifted
/// by [`BASELINE`]) and its formulas' (plus [`PAD`]), so a line with a formula is at least a line
/// height tall and holds every formula.
pub(super) fn line_box(formulas: &Formulas, theme: &Theme, line: &[Span]) -> Option<(f32, f32)> {
    if !line.iter().any(Span::tall) {
        return None;
    }
    let size = theme.font_size;
    let (mut above, mut below) = (0.0_f32, 0.0_f32);
    let mut any = false;
    for s in line {
        let own = own_size(s, size);
        let half = theme.line_height / 2.0 * (own / size);
        above = above.max(half + BASELINE * own);
        below = below.max(half - BASELINE * own);
        any |= s.size.is_some();
        if let Some(f) = formulas.inline(s) {
            any = true;
            above = above.max(f.ascent * size + PAD);
            below = below.max(f.descent * size + PAD);
        }
    }
    any.then_some((above, below))
}

/// The primitives of `lines` as [`draw_lines`] places them, with their left edges on one line
/// instead of centered.
pub(super) fn draw_lines_left(
    metrics: &(impl TextMetrics + ?Sized),
    formulas: &Formulas,
    theme: &Theme,
    lines: &[Vec<Span>],
    center: Pt,
    color: Color,
) -> Vec<Primitive> {
    let size = |l: &[Vec<Span>]| block_size(metrics, formulas, theme, l);
    let (w, h) = size(lines);
    let mut top = center.y - h / 2.0;
    let mut out = Vec::new();
    for line in lines.chunks(1) {
        let (lw, lh) = size(line);
        let at = Pt::new(center.x - (w - lw) / 2.0, top + lh / 2.0);
        out.extend(draw_lines(metrics, formulas, theme, line, at, color));
        top += lh;
    }
    out
}

/// The primitives of `lines`, each a row of text and formula runs on one baseline, as tall as
/// [`line_box`] says, the block centered on `center`. A line with no formula that typesets is a
/// line height tall with its text on the line's center.
pub(super) fn draw_lines(
    metrics: &(impl TextMetrics + ?Sized),
    formulas: &Formulas,
    theme: &Theme,
    lines: &[Vec<Span>],
    center: Pt,
    color: Color,
) -> Vec<Primitive> {
    let boxes: Vec<Option<(f32, f32)>> =
        lines.iter().map(|l| line_box(formulas, theme, l)).collect();
    let height = |b: &Option<(f32, f32)>| b.map_or(theme.line_height, |(a, d)| a + d);
    let mut top = center.y - boxes.iter().map(height).sum::<f32>() / 2.0;
    let mut out = Vec::new();
    for (line, sides) in lines.iter().zip(&boxes) {
        let x = center.x - line_width(metrics, formulas, theme.font_size, line) / 2.0;
        let at = (x, top);
        out.extend(draw_line(
            metrics, formulas, theme, line, *sides, at, color, None,
        ));
        top += height(sides);
    }
    out
}

/// The primitives of `line`, a row of runs from `x` with its top at `top`, as tall as `sides`, its
/// [`line_box`], says. Text without a color of its own is drawn in `color`, or, on a color of its
/// own or on `behind`, in black or white, whichever reads on it.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_line(
    metrics: &(impl TextMetrics + ?Sized),
    formulas: &Formulas,
    theme: &Theme,
    line: &[Span],
    sides: Option<(f32, f32)>,
    (mut x, top): (f32, f32),
    color: Color,
    behind: Option<Color>,
) -> Vec<Primitive> {
    let mut out = Vec::new();
    let baseline = top + sides.map_or(theme.line_height / 2.0, |(above, _)| above);
    for span in line {
        let color = (span.color).unwrap_or_else(|| span.back.or(behind).map_or(color, ink));
        if let Some(f) = formulas.inline(span) {
            let size = theme.font_size;
            out.extend(f.place(Pt::new(x, baseline), size, color));
            x += f.width * size;
            continue;
        }
        let (size, style) = (own_size(span, theme.font_size), style_of(span));
        // A line of plain text is centered on its middle.
        let mid = match sides {
            Some(_) => baseline - BASELINE * size,
            None => baseline,
        };
        let width = |text: &str| metrics.styled_width(text, size, style);
        let w = width(&span.text);
        if let Some(fill) = span.back {
            let half = theme.line_height / 2.0 * (size / theme.font_size);
            out.push(rect(x, mid - half, w, 2.0 * half, Some(fill), None));
        }
        let trimmed = span.text.trim();
        if !trimmed.is_empty() {
            let lead = &span.text[..span.text.len() - span.text.trim_start().len()];
            let left = x + width(lead);
            out.push(Primitive::Text {
                text: trimmed.to_owned(),
                center: Pt::new(left + width(trimmed) / 2.0, mid),
                size,
                color,
                style,
            });
            if span.underline {
                out.push(hline(x, x + w, mid + size * 0.55, 1.0, color, None));
            }
            if span.strike {
                out.push(hline(x, x + w, mid, 1.0, color, None));
            }
        }
        x += w;
    }
    out
}

#[cfg(all(test, feature = "math"))]
mod tests {
    use super::*;
    use crate::scene::Approx;

    fn formula(text: &str) -> Span {
        Span {
            text: text.to_owned(),
            math: true,
            ..Span::default()
        }
    }

    #[test]
    fn a_formula_is_typeset_once_however_often_it_is_asked_for() {
        let cache = Formulas::default();
        let theme = Theme::LIGHT;
        let line = vec![
            Span::plain("a "),
            formula("$$x^2$$"),
            formula("$$y$$"),
            formula("$$x^2$$"),
        ];
        crate::equation::count::reset();
        for _ in 0..5 {
            block_size(&Approx, &cache, &theme, std::slice::from_ref(&line));
            draw_lines(
                &Approx,
                &cache,
                &theme,
                std::slice::from_ref(&line),
                Pt::new(0.0, 0.0),
                theme.text,
            );
        }
        assert_eq!(crate::equation::count::get(), 2);
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn a_failing_formula_is_not_retried() {
        let cache = Formulas::default();
        let span = formula(r"$$\foo$$");
        crate::equation::count::reset();
        for _ in 0..4 {
            assert!(cache.inline(&span).is_none());
        }
        assert_eq!(crate::equation::count::get(), 1);
    }

    #[test]
    fn clones_share_the_cache() {
        let cache = Formulas::default();
        let span = formula("$$x$$");
        crate::equation::count::reset();
        let a = cache.inline(&span);
        let b = cache.clone().inline(&span);
        assert!(a.is_some() && b.is_some());
        assert_eq!(crate::equation::count::get(), 1);
    }

    /// A flowchart of `n` formula labels, rectangles, diamonds (which size their label many
    /// times over), and edge labels, every formula distinct.
    fn many(n: usize) -> crate::flowchart::Flowchart {
        let mut src = String::from("flowchart TD\n");
        for i in 0..n {
            let (open, close) = if i % 2 == 0 { ('[', ']') } else { ('{', '}') };
            src += &format!("    N{i}{open}\"$$x^{{{i}}}$$\"{close}\n");
        }
        src += &format!("    N0 -- \"$$e^{{{n}}}$$\" --> N1\n");
        crate::flowchart::parse(&src).lower().flowchart
    }

    /// A formula is typeset a bounded number of times however many shapes and passes ask for
    /// its size: once to check it when lowering and once to draw it, not once per pass (a
    /// diamond's label alone was sized about forty times). Counted, not timed.
    #[test]
    fn a_flowchart_typesets_each_formula_once_per_render() {
        let n = 200;
        crate::equation::count::reset();
        let chart = many(n);
        assert_eq!(crate::equation::count::get(), n + 1, "lowering checks each");
        crate::equation::count::reset();
        let scene = super::super::flowchart(&chart, &Approx, &Theme::LIGHT).unwrap();
        assert_eq!(crate::equation::count::get(), n + 1, "drawing sets each");
        assert!(scene.elements.len() > n);
    }

    /// PlantUML rows, titles, and end labels share the render's cache: each formula is typeset
    /// once to check it when lowering and once to draw it, however often a pass measures it.
    #[test]
    fn plantuml_rows_titles_and_ends_typeset_each_formula_once_per_render() {
        let src = "@startuml\npackage \"<latex>t</latex>\" {\n  class A {\n    +f : <latex>a_1</latex>\n    +g : <latex>a_2</latex>\n  }\n  class B\n}\nA \"<latex>m</latex>\" --> \"<latex>n</latex>\" B\n@enduml\n";
        crate::equation::count::reset();
        let lowered = crate::diagram::lower(src);
        assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
        assert_eq!(crate::equation::count::get(), 5, "lowering checks each");
        crate::equation::count::reset();
        let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
        assert_eq!(crate::equation::count::get(), 5, "drawing sets each");
        assert!(!scene.elements.is_empty());
    }

    /// A Mermaid sequence's block labels and section titles share the render's cache: each
    /// formula is typeset once to check it and once to draw it, however often a pass sizes it.
    #[test]
    fn sequence_block_labels_typeset_each_formula_once_per_render() {
        let src = "sequenceDiagram\n    participant A\n    participant B\n    alt $$a_1$$\n        A->>B: $$c_3$$\n    else $$b_2$$\n        B->>A: no\n    end\n";
        crate::equation::count::reset();
        let lowered = crate::diagram::lower(src);
        assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
        assert_eq!(crate::equation::count::get(), 3, "lowering checks each");
        crate::equation::count::reset();
        let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
        assert_eq!(crate::equation::count::get(), 3, "drawing sets each");
        assert!(!scene.elements.is_empty());
    }

    /// A PlantUML mindmap's node text shares the render's cache: each formula is typeset once to
    /// check it when lowering and once to draw it, in the scene and as text.
    #[test]
    fn plantuml_mindmap_typesets_each_formula_once_per_render() {
        let src = "@startmindmap\n* a <latex>a_1</latex>\n** b <latex>b_2</latex>\n*** <math>c</math> and <latex>d_4</latex>\n@endmindmap\n";
        crate::equation::count::reset();
        let lowered = crate::diagram::lower(src);
        assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
        assert_eq!(crate::equation::count::get(), 4, "lowering checks each");
        crate::equation::count::reset();
        let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
        assert_eq!(crate::equation::count::get(), 4, "drawing sets each");
        assert!(!scene.elements.is_empty());
        crate::equation::count::reset();
        let text = lowered
            .diagram
            .ascii(&crate::ascii::Options::UNICODE)
            .unwrap();
        assert_eq!(crate::equation::count::get(), 4, "text sets each");
        assert!(!text.contains("<latex>"), "{text}");
    }

    /// The Mermaid fixtures with a formula in each label position of the kinds that read `$$`, and
    /// how many formulas each has (all distinct).
    const MERMAID: [(&str, &str, usize); 11] = [
        (
            "flowchart subgraph",
            include_str!("../../tests/fixtures/mermaid/valid/flowchart_subgraph.mmd"),
            3,
        ),
        (
            "state",
            include_str!("../../tests/fixtures/mermaid/valid/state_labels.mmd"),
            6,
        ),
        (
            "class",
            include_str!("../../tests/fixtures/mermaid/valid/class_labels.mmd"),
            7,
        ),
        (
            "er",
            include_str!("../../tests/fixtures/mermaid/valid/er_labels.mmd"),
            3,
        ),
        (
            "requirement",
            include_str!("../../tests/fixtures/mermaid/valid/requirement_labels.mmd"),
            4,
        ),
        (
            "block",
            include_str!("../../tests/fixtures/mermaid/valid/block_labels.mmd"),
            5,
        ),
        (
            "mindmap",
            include_str!("../../tests/fixtures/mermaid/valid/mindmap_labels.mmd"),
            5,
        ),
        (
            "kanban",
            include_str!("../../tests/fixtures/mermaid/valid/kanban_labels.mmd"),
            6,
        ),
        (
            "agentflow",
            include_str!("../../tests/fixtures/mermaid/valid/agentflow_labels.mmd"),
            4,
        ),
        (
            "swimlane",
            include_str!("../../tests/fixtures/mermaid/valid/swimlane_labels.mmd"),
            4,
        ),
        (
            "use case",
            include_str!("../../tests/fixtures/mermaid/valid/usecase_labels.mmd"),
            5,
        ),
    ];

    /// Mermaid labels of every kind that reads `$$` besides sequence: each formula is typeset
    /// once to check it when lowering and once to draw it, in the scene and as text.
    #[test]
    fn mermaid_labels_typeset_each_formula_once_per_render() {
        for (kind, src, n) in MERMAID {
            crate::equation::count::reset();
            let lowered = crate::diagram::lower(src);
            assert!(
                lowered.diagnostics.is_empty(),
                "{kind}: {:?}",
                lowered.diagnostics
            );
            assert_eq!(
                crate::equation::count::get(),
                n,
                "{kind}: lowering checks each"
            );
            crate::equation::count::reset();
            let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
            assert_eq!(
                crate::equation::count::get(),
                n,
                "{kind}: drawing sets each"
            );
            assert!(!scene.elements.is_empty(), "{kind}");
            crate::equation::count::reset();
            let options = crate::ascii::Options::UNICODE;
            let text = lowered.diagram.ascii(&options).unwrap();
            assert_eq!(crate::equation::count::get(), n, "{kind}: text sets each");
            assert!(!text.contains("$$"), "{kind}:\n{text}");
        }
    }

    /// The left of the ink of `prims` (a clipped path counts inside its clip), `None` with none.
    fn left_of(prims: impl IntoIterator<Item = Primitive>) -> Option<f32> {
        super::super::equation::ink(&prims.into_iter().collect::<Vec<_>>()).map(|b| b.0)
    }

    /// A diagram whose left label of a first-column arrow reaches left of its formula's box.
    const WIDE_LEFT: &str = r"$$\begin{CD} A \\ @V{\text{a very long label}}VV \\ B \end{CD}$$";

    #[test]
    fn a_formula_overhanging_left_keeps_its_ink_in_its_run() {
        let cache = Formulas::default();
        let theme = Theme::LIGHT;
        let span = formula(WIDE_LEFT);
        let f = cache.inline(&span).expect("typesets");
        let size = theme.font_size;
        let line = vec![Span::plain("p"), span.clone()];
        let center = Pt::new(200.0, 100.0);
        let prims = draw_lines(
            &Approx,
            &cache,
            &theme,
            std::slice::from_ref(&line),
            center,
            theme.text,
        );
        let total = f.width * size + Approx.styled_width("p", size, TextStyle::default());
        let line_left = center.x - total / 2.0;
        let ink = left_of(prims).expect("ink");
        // Control points may pass the glyph's outline by a pixel.
        assert!(ink >= line_left - 1.0, "{ink} {line_left}");
        let plain = cache.inline(&formula("$$A$$")).expect("typesets");
        assert!(f.width > plain.width + 1.0, "the run holds the overhang");
    }

    #[test]
    fn a_formula_with_no_overhang_is_placed_as_before() {
        let cache = Formulas::default();
        let f = cache.inline(&formula("$$x^2$$")).expect("typesets");
        assert_eq!(f.formula.left, 0.0);
        assert_eq!(f.width, f.formula.width);
        let origin = Pt::new(7.0, 20.0);
        assert_eq!(
            f.place(origin, 16.0, Theme::LIGHT.text),
            f.formula.place(origin, 16.0, Theme::LIGHT.text)
        );
    }

    #[test]
    fn a_flowchart_node_holds_a_left_overhanging_label() {
        for label in [
            WIDE_LEFT,
            r"$$\begin{CD} A @<{\text{a very long label}}<< B \end{CD}$$",
            r"$$\begin{CD} A @>{\text{a very long label}}>> B \end{CD}$$",
        ] {
            let src = format!("flowchart LR\n    N[\"{label}\"]\n");
            let chart = crate::flowchart::parse(&src).lower().flowchart;
            let scene = super::super::flowchart(&chart, &Approx, &Theme::LIGHT).unwrap();
            let outline = left_of(
                scene
                    .elements
                    .iter()
                    .filter(|e| {
                        matches!(
                            &e.primitive,
                            Primitive::Path {
                                stroke: Some(_),
                                ..
                            }
                        )
                    })
                    .map(|e| e.primitive.clone()),
            )
            .expect("an outline");
            let ink = left_of(
                scene
                    .elements
                    .iter()
                    .filter(|e| matches!(&e.primitive, Primitive::Path { stroke: None, .. }))
                    .map(|e| e.primitive.clone()),
            )
            .expect("ink");
            assert!(
                ink >= 0.0 && ink >= outline - 1.0,
                "{label}: {ink} {outline}"
            );
        }
    }

    /// The formulas of a sequence's title, group title, frame labels, divider, separator, and
    /// delay, and of a graph's title, are checked once when lowering and typeset once when
    /// drawing, however often a pass measures them.
    #[test]
    fn plantuml_titles_and_frame_labels_typeset_each_formula_once_per_render() {
        let sources = [
            (
                "@startuml\ntitle <latex>t_1</latex>\nbox \"<latex>g_1</latex>\"\nparticipant A\nend box\nA -> A : go\nalt <latex>a_1</latex>\n  A -> A : x\nelse <latex>b_1</latex>\n  A -> A : y\nend\n== <latex>s_1</latex> ==\n... <latex>d_1</latex> ...\n@enduml\n",
                6,
            ),
            (
                "@startuml\ntitle <latex>t_1</latex> <math>x^2</math>\nclass A\n@enduml\n",
                2,
            ),
        ];
        for (src, formulas) in sources {
            crate::equation::count::reset();
            let lowered = crate::diagram::lower(src);
            assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
            assert_eq!(
                crate::equation::count::get(),
                formulas,
                "lowering checks each"
            );
            crate::equation::count::reset();
            let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
            assert_eq!(crate::equation::count::get(), formulas, "drawing sets each");
            assert!(!scene.elements.is_empty());
        }
    }

    /// The plain strings of a Gantt chart, a chronology, and a timing diagram (PCREO-3): each
    /// formula is typeset once to check it when lowering and once to draw it, in the scene and
    /// as text, however often a pass measures it (a Gantt name is sized for its row and for its
    /// bar, a chronology event is wrapped and measured).
    #[test]
    fn plain_string_kinds_typeset_each_formula_once_per_render() {
        let sources = [
            (
                "@startgantt\ntitle <latex>t_1</latex>\nProject starts 2026-01-05\n-- <math>s_1</math> --\n[<latex>\\frac{a}{b}</latex> one] lasts 3 days\nthen [<latex>x^2</latex> two] lasts 2 days\n@endgantt\n",
                4,
            ),
            (
                "@startchronology\ntitle <latex>t_1</latex>\n[A <latex>\\frac{a}{b}</latex> b c d e f g h i j k l m n o p q r s t u v w] happens on 2024-01-15\n[B <math>x^2</math>] happens on 2024-02-01\n@endchronology\n",
                3,
            ),
            (
                "@startuml\ntitle <latex>t_1</latex>\nrobust \"B\" as B\n@0\nB is Idle\n@enduml\n",
                1,
            ),
            // Every text position of a timing diagram, each formula distinct.
            (
                include_str!("../../tests/fixtures/plantuml/valid/latex_inline_timing_all.puml"),
                13,
            ),
            // Every label position of a DOT graph: the graph, nodes, record fields, edge and end
            // labels, and a cluster.
            (
                include_str!("../../tests/fixtures/dot/math/math_labels.dot"),
                10,
            ),
        ];
        for (src, formulas) in sources {
            crate::equation::count::reset();
            let lowered = crate::diagram::lower(src);
            assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
            assert_eq!(
                crate::equation::count::get(),
                formulas,
                "{src}: lowering checks each"
            );
            crate::equation::count::reset();
            let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
            assert_eq!(
                crate::equation::count::get(),
                formulas,
                "{src}: drawing sets each"
            );
            assert!(!scene.elements.is_empty());
            crate::equation::count::reset();
            let rows = lowered.diagram.ascii(&crate::ascii::Options::UNICODE);
            assert!(rows.is_ok());
            assert_eq!(
                crate::equation::count::get(),
                formulas,
                "{src}: the text renderer sets each"
            );
        }
    }

    #[test]
    fn text_spans_are_never_cached() {
        let cache = Formulas::default();
        assert!(cache.inline(&Span::plain("$$x$$")).is_none());
        assert_eq!(cache.len(), 0);
    }
}
