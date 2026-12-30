//! Block diagram as text (MBLOCK-4): the grid of boxes, groups with their titles on the top
//! border, and the edges listed below, since edges go straight between blocks.

use super::canvas::{Canvas, Line, glyph};
use super::mathtext::Rows;
use super::{CellsIn, Options, draw_box, draw_lines, draw_node_frame, draw_node_text_in};
use super::{draw_title, lines_in, title_over, title_rows, width};
use crate::block::layout::{self, Sizes};
use crate::block::{Block, Heading};
use crate::flowchart::{Arrow, Edge, Measure, Stroke};
use crate::layout::Rect;

pub fn render(b: &Block, options: &Options) -> String {
    let chart = &b.chart;
    // The formulas set to size the layout are the ones drawn.
    let rows = Rows::new(options.charset);
    let node = |i: usize| -> (f64, f64) {
        let s = CellsIn(&rows).node(&chart.nodes[i]);
        match &b.arrows[i] {
            // A box with the heads on its sides.
            Some(_) => {
                let w = lines_in(&rows, &chart.nodes[i].label)
                    .iter()
                    .map(|l| width(l))
                    .max()
                    .unwrap_or(0);
                (f64::from(w + 4), f64::from(s.h.max(3)))
            }
            None => (f64::from(s.w), f64::from(s.h)),
        }
    };
    // A title takes a row for each line, and as many as a line's formula has, and across, a
    // space, a cell of border, and the corner on each side of it.
    let title = |g: usize| -> (f64, f64) {
        match b.groups[g].subgraph {
            _ if g == 0 => (0.0, 0.0),
            Some(s) => {
                let t = title_rows(&rows, &chart.subgraphs[s]);
                let w = t.iter().map(|r| width(r)).max().unwrap_or(0);
                let w = if w > 0 { f64::from(w + 6) } else { 0.0 };
                (w, t.len().max(1) as f64)
            }
            None => (0.0, 1.0),
        }
    };
    let placed = layout::layout(
        b,
        &Sizes {
            node: &node,
            title: &title,
            pad_x: 2.0,
            pad_y: 1.0,
        },
    );
    // Nested groups can lay out past `i32`; the canvas keeps far less than `MAX_SIZE`, so clamping
    // there only moves what is cut off anyway, and keeps the sums below in range.
    let cells = |v: f64| v.round().clamp(-layout::MAX_SIZE, layout::MAX_SIZE) as i32;
    // The edges are rounded, not the size, so blocks of a fraction of a cell keep their gaps.
    let rect = |r: layout::Rect| {
        let (x, y) = (cells(r.x), cells(r.y));
        Rect {
            x,
            y,
            w: cells(r.right()) - x,
            h: cells(r.bottom()) - y,
        }
    };
    let mut canvas = Canvas::new(cells(placed.width), cells(placed.height));

    for (g, group) in b.groups.iter().enumerate().skip(1) {
        let r = rect(placed.groups[g]);
        let line = match group.subgraph {
            Some(s) if chart.subgraphs[s].region => Line::Dotted,
            _ => Line::Light,
        };
        draw_box(&mut canvas, r, line);
    }
    for (i, n) in chart.nodes.iter().enumerate() {
        let Some(r) = placed.nodes[i].map(rect) else {
            continue;
        };
        match &b.arrows[i] {
            Some(dirs) => {
                draw_box(&mut canvas, r, Line::Light);
                draw_heads(&mut canvas, r, dirs);
                let l = lines_in(&rows, &n.label);
                let y = r.y + (r.h - l.len() as i32) / 2;
                draw_lines(&mut canvas, &l, r.x + 1, r.w - 2, y);
            }
            None => {
                draw_node_frame(&mut canvas, n, r, &rows);
                draw_node_text_in(&mut canvas, n, r, &rows);
            }
        }
    }
    for (g, group) in b.groups.iter().enumerate().skip(1) {
        let Some(s) = group.subgraph else { continue };
        let r = rect(placed.groups[g]);
        let t = title_rows(&rows, &chart.subgraphs[s]);
        draw_title(&mut canvas, &t, r.x + 2, r.y);
    }

    let mut out = String::new();
    let delim = chart.title_formulas();
    if let Some(t) = title_over(&rows, chart.title.as_deref(), delim, canvas.width()) {
        out.push_str(&t);
        out.push('\n');
    }
    out.push_str(&canvas.render(options.charset));
    let edges: Vec<String> = chart
        .edges
        .iter()
        .filter(|e| e.stroke != Stroke::Invisible)
        .map(|e| edge(e, &rows))
        .collect();
    if !edges.is_empty() {
        out.push('\n');
        for e in edges {
            out.push_str(&e);
            out.push('\n');
        }
    }
    out
}

/// The arrowheads of a block arrow, on the middle of the sides it points out of.
fn draw_heads(canvas: &mut Canvas, r: Rect, dirs: &[Heading]) {
    let has = |h: Heading| dirs.contains(&h);
    let (cx, cy) = (r.x + (r.w - 1) / 2, r.y + (r.h - 1) / 2);
    let x = has(Heading::X);
    let y = has(Heading::Y);
    let (left, right) = (x || has(Heading::Left), x || has(Heading::Right));
    let (up, down) = (y || has(Heading::Up), y || has(Heading::Down));
    if left {
        canvas.arrow(r.x, cy, glyph('◄', '<'));
    }
    if right || !(left || up || down) {
        canvas.arrow(r.right(), cy, glyph('►', '>'));
    }
    if up {
        canvas.arrow(cx, r.y, glyph('▲', '^'));
    }
    if down {
        canvas.arrow(cx, r.bottom(), glyph('▼', 'v'));
    }
}

/// An edge as Mermaid writes it: `a --> b`, `a -- label --> b`.
fn edge(e: &Edge, rows: &Rows) -> String {
    let head = |a: Option<Arrow>, point: &'static str| match a {
        Some(Arrow::Point) => point,
        Some(Arrow::Cross) => "x",
        Some(Arrow::Circle) => "o",
        _ => "",
    };
    let (start, end) = (head(e.start, "<"), head(e.end, ">"));
    let body = match (e.stroke, end.is_empty()) {
        (Stroke::Thick, true) => "===",
        (Stroke::Thick, false) => "==",
        (Stroke::Dotted, _) => "-.-",
        (_, true) => "---",
        (_, false) => "--",
    };
    let link = format!("{start}{body}{end}");
    match e.label.as_ref().map(|l| lines_in(rows, l).join(" ")) {
        Some(l) if !l.is_empty() => format!("{} {link} {}: {l}", e.from, e.to),
        _ => format!("{} {link} {}", e.from, e.to),
    }
}

#[cfg(test)]
mod tests {
    use crate::diagram::{self, Diagram};

    fn ascii(src: &str) -> String {
        let Diagram::Block(b) = diagram::lower(src).diagram else {
            panic!("not a block diagram")
        };
        super::render(&b, &super::Options::UNICODE)
    }

    #[test]
    fn edges_list_below_the_grid() {
        let out = ascii("block-beta\na b\na --> b\nb -- \"go\" --- a\n");
        assert!(out.ends_with("\na --> b\nb --- a: go\n"), "{out}");
    }

    /// A title wider than its group's blocks widens them rather than being cut off.
    #[test]
    fn a_long_title_is_whole() {
        let out = ascii("block-beta\nblock:g[\"Group title\"]\nb\nend\n");
        let rows: Vec<&str> = out.lines().map(str::trim_end).collect();
        assert_eq!(
            rows,
            [
                "┌─ Group title ─┐",
                "│               │",
                "│ ┌───────────┐ │",
                "│ │     b     │ │",
                "│ └───────────┘ │",
                "└───────────────┘",
            ],
            "{out}"
        );
        // Blocks that do not divide the width evenly keep their gaps.
        let out = ascii("block-beta\nblock:g[\"Group titles\"]\nb c\nend\n");
        let rows: Vec<&str> = out.lines().map(str::trim_end).collect();
        assert_eq!(rows[0], "┌─ Group titles ─┐", "{out}");
        assert!(
            rows[2].starts_with("│ ┌") && rows[2].ends_with("┐ │"),
            "{out}"
        );
        assert!(rows[2].contains("┐  ┌"), "{out}");
    }

    /// Nested groups laid out wider than `i32` are cut off, not overflowed.
    #[test]
    fn wider_than_i32_is_cut_off() {
        let mut src = String::from("block-beta\n");
        for g in 0..6 {
            src.push_str(&format!("block:g{g}\n"));
            for k in 0..40 {
                src.push_str(&format!("c{g}_{k} "));
            }
            src.push('\n');
        }
        src.push_str(&"end\n".repeat(6));
        let out = ascii(&src);
        assert!(out.contains("... cut off"), "{} bytes", out.len());
        // The box helpers saturate too.
        let r = crate::layout::Rect::new(i32::MAX, i32::MIN, i32::MAX, 0);
        assert_eq!((r.right(), r.bottom()), (i32::MAX, i32::MIN));
    }
}
