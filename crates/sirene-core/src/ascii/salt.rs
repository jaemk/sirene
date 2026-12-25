//! Salt wireframes as text (PSALT-1, PSALT-2): each widget as a bracketed mark, and each grid
//! as its cells in columns with the lines its style asks for.

use super::canvas::MAX_CELLS;
use super::{Charset, Options, width};
use crate::salt::{Grid, GridKind, Lines, Widget, Wireframe};

/// A rectangle of text: lines padded to `w` columns.
struct Block {
    lines: Vec<String>,
    w: i32,
}

impl Block {
    fn line(text: String) -> Block {
        let w = width(&text);
        Block {
            lines: vec![text],
            w,
        }
    }
}

struct Marks {
    h: char,
    v: char,
    /// Top left, top right, bottom left, bottom right.
    corners: [char; 4],
    /// Left tee, right tee, top tee, bottom tee, cross.
    tees: [char; 5],
}

impl Marks {
    fn of(charset: Charset) -> Marks {
        match charset {
            Charset::Unicode | Charset::UnicodeMath => Marks {
                h: '─',
                v: '│',
                corners: ['┌', '┐', '└', '┘'],
                tees: ['├', '┤', '┬', '┴', '┼'],
            },
            Charset::Ascii => Marks {
                h: '-',
                v: '|',
                corners: ['+'; 4],
                tees: ['+'; 5],
            },
        }
    }
}

fn pad(s: &str, w: i32) -> String {
    let n = (w - width(s)).max(0) as usize;
    format!("{s}{}", " ".repeat(n))
}

fn widget(w: &Widget, marks: &Marks, cut: &mut bool) -> Block {
    match w {
        Widget::Empty | Widget::Rule(_) => Block::line(String::new()),
        Widget::Text(t) => Block::line(t.clone()),
        Widget::Button(t) => Block::line(format!("[ {t} ]")),
        Widget::Check { checked, label } => Block::line(
            format!("[{}] {label}", if *checked { 'X' } else { ' ' })
                .trim_end()
                .to_owned(),
        ),
        Widget::Radio { checked, label } => Block::line(
            format!("({}) {label}", if *checked { 'X' } else { ' ' })
                .trim_end()
                .to_owned(),
        ),
        Widget::Field(t) => {
            let inner = pad(t, 8);
            Block::line(format!("{v}{inner}{v}", v = marks.v))
        }
        Widget::Drop(t) => Block::line(format!("<{} v>", pad(t, 6))),
        Widget::Node { depth, text } => Block::line(format!(
            "{}{}{} {text}",
            "   ".repeat(depth.saturating_sub(1)),
            if *depth > 0 { "+" } else { "" },
            marks.h
        )),
        Widget::Grid(g) => grid(g, marks, cut),
    }
}

/// A line of `h` across the columns `widths`, with `cross` where a separator falls.
fn rule(widths: &[i32], vlines: bool, h: char, cross: char, edges: Option<(char, char)>) -> String {
    let mut out = String::new();
    if let Some((l, _)) = edges {
        out.push(l);
        out.push(h);
    }
    for (i, w) in widths.iter().enumerate() {
        out.extend(std::iter::repeat_n(h, *w as usize));
        if i + 1 < widths.len() {
            if vlines {
                out.push(h);
                out.push(cross);
                out.push(h);
            } else {
                out.push(h);
                out.push(h);
            }
        }
    }
    if let Some((_, r)) = edges {
        out.push(h);
        out.push(r);
    }
    out
}

/// `g` as text. A grid whose text passes [`MAX_CELLS`] characters keeps its top rows and sets
/// `cut`.
fn grid(g: &Grid, marks: &Marks, cut: &mut bool) -> Block {
    let n = g.rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut blocks: Vec<Vec<Block>> = Vec::new();
    let mut widths = vec![0i32; n];
    for (r, row) in g.rows.iter().enumerate() {
        let mut cells = Vec::new();
        for (c, w) in row.iter().enumerate() {
            let mut b = widget(w, marks, cut);
            if r == 0 && g.kind == GridKind::Tabs {
                // A nested grid with no rows and no border has no lines.
                let first = b.lines.first().map_or("", String::as_str);
                b = Block::line(format!("/ {first} \\"));
            }
            if !matches!(w, Widget::Rule(_)) {
                widths[c] = widths[c].max(b.w);
            }
            cells.push(b);
        }
        blocks.push(cells);
    }
    let vlines = matches!(g.lines, Lines::All | Lines::Vertical);
    let hlines = matches!(g.lines, Lines::All | Lines::Horizontal);
    let outer = matches!(g.lines, Lines::All | Lines::Outside)
        || g.group.is_some()
        || matches!(g.kind, GridKind::Scroll { .. });
    let sep = if vlines {
        format!(" {} ", marks.v)
    } else {
        "  ".to_owned()
    };
    let inner: i32 = widths.iter().sum::<i32>()
        + (n.saturating_sub(1) as i32) * 3.min(sep.chars().count() as i32);
    // Each line, and whether it is a separator drawn with line characters.
    let mut body: Vec<(String, bool)> = Vec::new();
    let (mut chars, mut counted) = (0usize, 0);
    for (r, cells) in blocks.iter().enumerate() {
        chars += body[counted..].iter().map(|(l, _)| l.len()).sum::<usize>();
        counted = body.len();
        if chars > MAX_CELLS {
            *cut = true;
            break;
        }
        if hlines && r > 0 {
            body.push((rule(&widths, vlines, marks.h, marks.tees[4], None), true));
        }
        if let Some(Widget::Rule(ch)) = g.rows[r].iter().find(|w| matches!(w, Widget::Rule(_))) {
            let mark = if *ch == '-' { marks.h } else { *ch };
            body.push((mark.to_string().repeat(inner.max(1) as usize), false));
            continue;
        }
        let height = cells.iter().map(|b| b.lines.len()).max().unwrap_or(1);
        // Without separators, the columns after the row's last cell would only be trimmed.
        let shown = if vlines { widths.len() } else { cells.len() };
        for l in 0..height {
            let mut line = String::new();
            for (c, w) in widths.iter().enumerate().take(shown) {
                if c > 0 {
                    line.push_str(&sep);
                }
                let text = cells
                    .get(c)
                    .and_then(|b| b.lines.get(l))
                    .map_or("", String::as_str);
                line.push_str(&pad(text, *w));
            }
            body.push((line.trim_end().to_owned(), false));
        }
        if r == 0 && matches!(g.kind, GridKind::Tabs | GridKind::Menu) {
            body.push((marks.h.to_string().repeat(inner.max(1) as usize), false));
        }
    }
    if let GridKind::Scroll {
        vertical,
        horizontal,
    } = g.kind
    {
        let bw = body
            .iter()
            .map(|(l, _)| width(l))
            .max()
            .unwrap_or(0)
            .max(inner);
        let last = body.len().saturating_sub(1);
        if vertical {
            for (i, (l, _)) in body.iter_mut().enumerate() {
                let mark = match (i, i == last) {
                    (0, _) => '^',
                    (_, true) => 'v',
                    _ => '#',
                };
                *l = format!("{} {mark}", pad(l, bw));
            }
        }
        if horizontal {
            let span = (bw + if vertical { 2 } else { 0 }).max(2) as usize;
            body.push((format!("<{}>", "=".repeat(span - 2)), false));
        }
    }
    let label = g
        .group
        .as_deref()
        .filter(|t| !t.is_empty())
        .map(|t| format!(" {t} "));
    let w = body
        .iter()
        .map(|(l, _)| width(l))
        .max()
        .unwrap_or(0)
        .max(inner)
        .max(label.as_deref().map_or(0, width));
    let mut lines = Vec::new();
    if outer {
        let [tl, tr, bl, br] = marks.corners;
        let bar = |left: char, right: char| {
            let mut s = String::new();
            s.push(left);
            s.extend(std::iter::repeat_n(marks.h, (w + 2) as usize));
            s.push(right);
            s
        };
        let mut top = bar(tl, tr);
        if let Some(label) = &label {
            let rest = ((w + 2) - width(label) - 1).max(0) as usize;
            top = format!(
                "{tl}{h}{label}{}{tr}",
                marks.h.to_string().repeat(rest),
                h = marks.h
            );
        }
        lines.push(top);
        for (l, sep) in &body {
            lines.push(if *sep {
                let fill = |s: &str| {
                    let extra = (w - width(s)).max(0) as usize;
                    format!("{s}{}", marks.h.to_string().repeat(extra))
                };
                format!(
                    "{lt}{h}{}{h}{rt}",
                    fill(l),
                    lt = marks.tees[0],
                    rt = marks.tees[1],
                    h = marks.h
                )
            } else {
                format!("{v} {} {v}", pad(l, w), v = marks.v)
            });
        }
        lines.push(bar(bl, br));
    } else {
        lines = body.iter().map(|(l, _)| pad(l, w)).collect();
    }
    let w = lines.iter().map(|l| width(l)).max().unwrap_or(0);
    Block { lines, w }
}

/// Renders `wireframe` as text (PSALT-1).
pub fn render(wireframe: &Wireframe, options: &Options) -> String {
    let marks = Marks::of(options.charset);
    let mut cut = false;
    let block = grid(&wireframe.root, &marks, &mut cut);
    let mut out = String::new();
    for l in &block.lines {
        out.push_str(l.trim_end());
        out.push('\n');
    }
    if cut {
        out.push_str(&format!(
            "... cut off: the drawing has more than {MAX_CELLS} characters\n"
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(src: &str, charset: Charset) -> String {
        let (w, d) = crate::salt::parse(src);
        assert!(d.is_empty(), "{d:?}");
        render(&w, &Options { charset })
    }

    #[test]
    fn plain_grid() {
        assert_eq!(
            draw(
                "{\n Login | \"name\"\n [X] Keep | [ OK ]\n}\n",
                Charset::Ascii
            ),
            "Login     |name    |\n[X] Keep  [ OK ]\n"
        );
    }

    #[test]
    fn a_long_title_widens_the_box() {
        let out = draw("{^\"long title here\"\n a\n}\n", Charset::Ascii);
        let widths: Vec<_> = out.lines().map(width).collect();
        assert!(widths.iter().all(|w| *w == widths[0]), "{out}");
        assert!(out.contains("long title here"), "{out}");
        let wide = draw(
            "{^\"\u{4e16}\u{754c}\u{4e16}\u{754c}\"\n (X) one\n}\n",
            Charset::Ascii,
        );
        let widths: Vec<_> = wide.lines().map(width).collect();
        assert!(widths.iter().all(|w| *w == widths[0]), "{wide}");
    }

    #[test]
    fn tabs_menus_trees_and_scroll_bars() {
        assert_eq!(
            draw("{/ One | Two\n body\n}\n", Charset::Ascii),
            "/ One \\  / Two \\\n----------------\nbody\n"
        );
        assert_eq!(
            draw("{* File | Edit }", Charset::Ascii),
            "File  Edit\n----------\n"
        );
        assert_eq!(
            draw("{T\n + a\n ++ b\n ++ c\n}\n", Charset::Ascii),
            "+- a\n   +- b\n   +- c\n"
        );
        assert_eq!(
            draw("{SI\n x\n y\n}\n", Charset::Ascii),
            "+-----+\n| x ^ |\n| y v |\n+-----+\n"
        );
    }

    #[test]
    fn a_huge_grid_is_cut_off() {
        let mut src = "{#\n".to_owned();
        for _ in 0..3_000 {
            src.push_str(" a\n");
        }
        src.push_str(&vec!["b"; 3_000].join(" | "));
        src.push_str("\n}\n");
        let out = draw(&src, Charset::Ascii);
        assert!(out.len() < 2 * MAX_CELLS, "{}", out.len());
        assert!(out.ends_with(&format!(
            "... cut off: the drawing has more than {MAX_CELLS} characters\n"
        )));
        // Without separators, a short row is not padded across the wide one.
        let out = draw("{\n a\n b | c | d\n}\n", Charset::Ascii);
        assert_eq!(out, "a\nb  c  d\n");
    }

    #[test]
    fn a_tab_holding_an_empty_grid_does_not_panic() {
        let out = draw("{/ {\n} | Two\n body\n}\n", Charset::Ascii);
        assert!(out.contains("/ Two \\"), "{out}");
        assert!(out.contains("body"), "{out}");
    }

    #[test]
    fn lines_and_groups() {
        assert_eq!(
            draw("{#\n a | b\n c | d\n}\n", Charset::Ascii),
            "+-------+\n| a | b |\n+---+---+\n| c | d |\n+-------+\n"
        );
        let out = draw("{^\"Opts\"\n (X) one\n ( ) two\n}\n", Charset::Ascii);
        assert!(out.starts_with("+- Opts"), "{out}");
        assert!(out.contains("| (X) one |"), "{out}");
    }
}
