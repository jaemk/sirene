//! Salt wireframes (PSALT-1, PSALT-2): the model of a `@startsalt` document and the reader for
//! its `{ ... }` grids.

use rowan::{TextRange, TextSize};

use crate::diagnostic::Diagnostic;
use crate::lines::MAX_DEPTH;

/// A wireframe: one grid, usually the outermost `{ ... }`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wireframe {
    pub root: Grid,
}

/// Which lines a grid draws between its cells (PSALT-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lines {
    /// `{`: none.
    #[default]
    None,
    /// `{#`: around every cell.
    All,
    /// `{!`: between columns.
    Vertical,
    /// `{-`: between rows.
    Horizontal,
    /// `{+`: around the grid only.
    Outside,
}

/// What a grid is drawn as (PSALT-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridKind {
    #[default]
    Plain,
    /// `{/`: the first row is a row of tabs.
    Tabs,
    /// `{*`: the first row is a menu bar.
    Menu,
    /// `{T`: each row is a `Widget::Node`.
    Tree,
    /// `{S` (both), `{SI` (vertical), `{S-` (horizontal): scroll bars along the edges.
    Scroll { vertical: bool, horizontal: bool },
}

/// A grid of cells, `|` between columns and a line per row.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Grid {
    pub kind: GridKind,
    pub lines: Lines,
    /// `{^"title" ...}`: a group box with this title (empty for an untitled one).
    pub group: Option<String>,
    pub rows: Vec<Vec<Widget>>,
}

/// One cell of a grid (PSALT-1).
#[derive(Debug, Clone, PartialEq)]
pub enum Widget {
    Empty,
    Text(String),
    /// `[ text ]`.
    Button(String),
    /// `( ) text` and `(X) text`.
    Radio {
        checked: bool,
        label: String,
    },
    /// `[ ] text` and `[X] text`.
    Check {
        checked: bool,
        label: String,
    },
    /// `"text"`.
    Field(String),
    /// `^text^`.
    Drop(String),
    /// `..`, `==`, `~~`, or `--` alone in a cell: a rule across the row.
    Rule(char),
    /// One line of a `{T` tree: `++ text` is depth 2.
    Node {
        depth: usize,
        text: String,
    },
    Grid(Grid),
}

impl Wireframe {
    /// Whether the wireframe holds nothing.
    pub fn is_empty(&self) -> bool {
        self.root.rows.is_empty()
    }
}

/// Reads `body`, the document's text with every other character of the `@start` and `@end`
/// lines blanked, so that offsets are the source's.
pub(crate) fn parse(body: &str) -> (Wireframe, Vec<Diagnostic>) {
    let mut p = Parser {
        src: body.as_bytes(),
        text: body,
        at: 0,
        d: Vec::new(),
        deep: false,
    };
    p.skip_blank();
    let root = if p.peek() == Some(b'{') {
        let grid = p.grid(1);
        p.skip_blank();
        if p.at < p.src.len() {
            let range = p.rest_of_line();
            p.d.push(Diagnostic::warning(
                range,
                "text after the closing `}` is ignored",
            ));
        }
        grid
    } else {
        // Rows without an outer `{ }` are one plain grid.
        let mut grid = Grid::default();
        while p.at < p.src.len() {
            let before = p.at;
            let row = p.row(1, true);
            if !row.is_empty() {
                grid.rows.push(row);
            }
            if p.at == before {
                if p.peek() == Some(b'}') {
                    p.d.push(Diagnostic::warning(
                        p.range(p.at, p.at + 1),
                        "`}` closes no grid and is ignored",
                    ));
                }
                p.at += 1;
            }
            p.skip_blank();
        }
        grid
    };
    (Wireframe { root }, p.d)
}

struct Parser<'a> {
    src: &'a [u8],
    text: &'a str,
    at: usize,
    d: Vec<Diagnostic>,
    /// Whether the `MAX_DEPTH` error was reported.
    deep: bool,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.src.get(self.at).copied()
    }

    fn range(&self, from: usize, to: usize) -> TextRange {
        TextRange::new(
            TextSize::new(from as u32),
            TextSize::new(to.max(from) as u32),
        )
    }

    fn rest_of_line(&self) -> TextRange {
        let end = self.text[self.at..]
            .find('\n')
            .map_or(self.src.len(), |n| self.at + n);
        self.range(self.at, end)
    }

    fn skip_blank(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r')) {
            self.at += 1;
        }
    }

    /// A `{ ... }` at the cursor, with its optional style character.
    fn grid(&mut self, depth: usize) -> Grid {
        let open = self.at;
        self.at += 1;
        let mut grid = Grid::default();
        if depth > MAX_DEPTH {
            if !std::mem::replace(&mut self.deep, true) {
                self.d.push(Diagnostic::new(
                    self.range(open, open + 1),
                    format!("grids nest more than {MAX_DEPTH} levels deep"),
                ));
            }
            self.skip_grid();
            return grid;
        }
        match self.peek() {
            Some(b'#') => grid.lines = Lines::All,
            Some(b'!') => grid.lines = Lines::Vertical,
            Some(b'-') => grid.lines = Lines::Horizontal,
            Some(b'+') => grid.lines = Lines::Outside,
            Some(b'^') => grid.group = Some(String::new()),
            Some(b'/') => grid.kind = GridKind::Tabs,
            Some(b'*') => grid.kind = GridKind::Menu,
            Some(b'T') if self.blank_after(1) => grid.kind = GridKind::Tree,
            Some(b'S') => {
                let (vertical, horizontal, len) = match self.src.get(self.at + 1) {
                    Some(b'I') if self.blank_after(2) => (true, false, 2),
                    Some(b'-') if self.blank_after(2) => (false, true, 2),
                    _ if self.blank_after(1) => (true, true, 1),
                    _ => (false, false, 0),
                };
                if len > 0 {
                    grid.kind = GridKind::Scroll {
                        vertical,
                        horizontal,
                    };
                    self.at += len - 1;
                }
            }
            _ => {}
        }
        if grid.lines != Lines::None
            || grid.group.is_some()
            || !matches!(grid.kind, GridKind::Plain)
        {
            self.at += 1;
        }
        if grid.kind == GridKind::Tree {
            return self.tree(open, grid);
        }
        if grid.group.is_some() {
            self.skip_spaces();
            if self.peek() == Some(b'"') {
                let (title, _) = self.quoted();
                grid.group = Some(title);
            }
        }
        loop {
            self.skip_blank();
            match self.peek() {
                None => {
                    self.d.push(Diagnostic::new(
                        self.range(open, open + 1),
                        "`{` has no closing `}`",
                    ));
                    break;
                }
                Some(b'}') => {
                    self.at += 1;
                    break;
                }
                Some(_) => {
                    let before = self.at;
                    let row = self.row(depth, true);
                    if !row.is_empty() {
                        grid.rows.push(row);
                    }
                    if self.at == before {
                        self.at += 1;
                    }
                }
            }
        }
        grid
    }

    /// Moves past the rest of a grid that is not read, through its matching `}`, as `grid` and
    /// `row` would read it: a `{` opens a deeper grid only where a cell starts.
    fn skip_grid(&mut self) {
        let mut depth = 1usize;
        let mut cell_start = true;
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                b'{' if cell_start => {
                    depth += 1;
                    continue;
                }
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return;
                    }
                }
                b'|' | b'\n' => {
                    cell_start = true;
                    continue;
                }
                b' ' | b'\t' | b'\r' => continue,
                _ => {}
            }
            cell_start = false;
        }
    }

    /// Whether the byte `n` ahead of the cursor ends a style word: a space, a newline, or the end.
    fn blank_after(&self, n: usize) -> bool {
        matches!(
            self.src.get(self.at + n),
            None | Some(b' ' | b'\t' | b'\n' | b'\r')
        )
    }

    /// The lines of a `{T` tree, up to the closing `}`: a run of `+` gives the depth.
    fn tree(&mut self, open: usize, mut grid: Grid) -> Grid {
        loop {
            self.skip_blank();
            match self.peek() {
                None => {
                    self.d.push(Diagnostic::new(
                        self.range(open, open + 1),
                        "`{` has no closing `}`",
                    ));
                    break;
                }
                Some(b'}') => {
                    self.at += 1;
                    break;
                }
                Some(_) => {
                    let start = self.at;
                    while !matches!(self.peek(), None | Some(b'\n' | b'}')) {
                        self.at += 1;
                    }
                    let line = self.text[start..self.at].trim();
                    let depth = line.bytes().take_while(|&b| b == b'+').count();
                    let text = line[depth..].trim();
                    if depth > MAX_DEPTH {
                        self.d.push(Diagnostic::new(
                            self.range(start, self.at),
                            format!("tree items nest more than {MAX_DEPTH} levels deep"),
                        ));
                    } else if !text.is_empty() {
                        grid.rows.push(vec![Widget::Node {
                            depth,
                            text: text.to_owned(),
                        }]);
                    }
                }
            }
        }
        grid
    }

    /// A `"..."` at the cursor: its text, and whether it closed.
    fn quoted(&mut self) -> (String, bool) {
        self.at += 1;
        let start = self.at;
        while !matches!(self.peek(), None | Some(b'"' | b'\n')) {
            self.at += 1;
        }
        let text = self.text[start..self.at].to_owned();
        let closed = self.peek() == Some(b'"');
        if closed {
            self.at += 1;
        }
        (text, closed)
    }

    /// The cells up to the end of the line, or to the `}` that closes the grid.
    fn row(&mut self, depth: usize, inside: bool) -> Vec<Widget> {
        let mut cells = Vec::new();
        loop {
            self.skip_spaces();
            let cell = if self.peek() == Some(b'{') {
                let grid = self.grid(depth + 1);
                self.skip_spaces();
                if !matches!(self.peek(), None | Some(b'|' | b'\n' | b'}')) {
                    let start = self.at;
                    while !matches!(self.peek(), None | Some(b'|' | b'\n' | b'}')) {
                        self.at += 1;
                    }
                    let end = self.text[start..self.at].trim_end().len() + start;
                    self.d.push(Diagnostic::warning(
                        self.range(start, end),
                        "text after a nested grid is ignored",
                    ));
                }
                Widget::Grid(grid)
            } else {
                let start = self.at;
                while !matches!(self.peek(), None | Some(b'|' | b'\n'))
                    && !(inside && self.peek() == Some(b'}'))
                {
                    self.at += 1;
                }
                self.widget(start, self.at)
            };
            cells.push(cell);
            match self.peek() {
                Some(b'|') => self.at += 1,
                Some(b'\n') => {
                    self.at += 1;
                    break;
                }
                _ => break,
            }
        }
        // A row of one empty cell is a blank line.
        if cells.iter().all(|c| matches!(c, Widget::Empty)) && cells.len() == 1 {
            cells.clear();
        }
        cells
    }

    /// The widget written in `start..end` of the source.
    fn widget(&mut self, start: usize, end: usize) -> Widget {
        let raw = self.text[start..end].trim();
        let range = self.range(start, end);
        if raw.is_empty() {
            return Widget::Empty;
        }
        if matches!(raw, ".." | "==" | "~~" | "--") {
            return Widget::Rule(raw.as_bytes()[0] as char);
        }
        for icon in ["<&", "<<"] {
            if raw.contains(icon) {
                self.d.push(Diagnostic::warning(
                    range,
                    format!("`{icon}` icons and sprites are not drawn; drawing the text"),
                ));
                break;
            }
        }
        if let Some(rest) = raw.strip_prefix('[')
            && let Some(close) = rest.find(']')
        {
            let inner = rest[..close].trim();
            let after = rest[close + 1..].trim();
            return if inner.is_empty() || inner.eq_ignore_ascii_case("x") {
                Widget::Check {
                    checked: !inner.is_empty(),
                    label: after.to_owned(),
                }
            } else if after.is_empty() {
                Widget::Button(inner.to_owned())
            } else {
                Widget::Text(raw.to_owned())
            };
        }
        if let Some(rest) = raw.strip_prefix('(')
            && let Some(close) = rest.find(')')
        {
            let inner = rest[..close].trim();
            if inner.is_empty() || inner.eq_ignore_ascii_case("x") {
                return Widget::Radio {
                    checked: !inner.is_empty(),
                    label: rest[close + 1..].trim().to_owned(),
                };
            }
        }
        if let Some(rest) = raw.strip_prefix('"')
            && let Some(inner) = rest.strip_suffix('"')
        {
            return Widget::Field(inner.to_owned());
        }
        if let Some(rest) = raw.strip_prefix('^')
            && let Some(inner) = rest.strip_suffix('^')
        {
            return Widget::Drop(inner.to_owned());
        }
        Widget::Text(raw.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Widget {
        Widget::Text(s.to_owned())
    }

    #[test]
    fn widgets() {
        let (w, d) =
            parse("{\n Login | \"name\"\n [X] Remember | ( ) a\n (X) b | [ OK ]\n ^pick^ | \n}\n");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            w.root.rows,
            vec![
                vec![text("Login"), Widget::Field("name".into())],
                vec![
                    Widget::Check {
                        checked: true,
                        label: "Remember".into()
                    },
                    Widget::Radio {
                        checked: false,
                        label: "a".into()
                    }
                ],
                vec![
                    Widget::Radio {
                        checked: true,
                        label: "b".into()
                    },
                    Widget::Button("OK".into())
                ],
                vec![Widget::Drop("pick".into()), Widget::Empty],
            ]
        );
    }

    #[test]
    fn containers() {
        let (w, d) = parse("{#\n a | {- x\n y } | ..\n}\n");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(w.root.lines, Lines::All);
        let Widget::Grid(inner) = &w.root.rows[0][1] else {
            panic!("{:?}", w.root.rows)
        };
        assert_eq!(inner.lines, Lines::Horizontal);
        assert_eq!(inner.rows, vec![vec![text("x")], vec![text("y")]]);
        assert_eq!(w.root.rows[0][2], Widget::Rule('.'));
        let (w, d) = parse("{^\"Options\"\n [X] a\n}");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(w.root.group.as_deref(), Some("Options"));
    }

    #[test]
    fn tabs_menus_trees_and_scroll_bars() {
        let (w, d) = parse("{/ General | Fonts }");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(w.root.kind, GridKind::Tabs);
        assert_eq!(w.root.rows, vec![vec![text("General"), text("Fonts")]]);
        let (w, d) = parse("{* File | Edit }");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(w.root.kind, GridKind::Menu);
        let (w, d) = parse("{T\n + World\n ++ America\n +++ Canada\n ++ Europe\n}");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(w.root.kind, GridKind::Tree);
        let nodes: Vec<_> = w
            .root
            .rows
            .iter()
            .map(|r| match &r[0] {
                Widget::Node { depth, text } => (*depth, text.as_str()),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            nodes,
            [(1, "World"), (2, "America"), (3, "Canada"), (2, "Europe")]
        );
        for (src, v, h) in [
            ("{S\n a\n}", true, true),
            ("{SI\n a\n}", true, false),
            ("{S-\n a\n}", false, true),
        ] {
            let (w, d) = parse(src);
            assert!(d.is_empty(), "{d:?}");
            assert_eq!(
                w.root.kind,
                GridKind::Scroll {
                    vertical: v,
                    horizontal: h
                }
            );
            assert_eq!(w.root.rows, vec![vec![text("a")]]);
        }
        // Text that merely starts with a style letter is a plain grid.
        let (w, d) = parse("{Some | text}");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(w.root.kind, GridKind::Plain);
        let (_, d) = parse("{T\n a");
        assert_eq!(d[0].message, "`{` has no closing `}`");
    }

    #[test]
    fn single_line_and_implicit_grids() {
        let (w, d) = parse("{ [ Yes ] | [ No ] }");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(w.root.rows.len(), 1);
        assert_eq!(w.root.rows[0].len(), 2);
        let (w, d) = parse("a | b\nc");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(w.root.rows.len(), 2);
    }

    #[test]
    fn problems() {
        let (_, d) = parse("{\n a\n");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].message, "`{` has no closing `}`");
        let (_, d) = parse("{\n a\n} extra");
        assert_eq!(d[0].message, "text after the closing `}` is ignored");
        let deep = "{".repeat(200);
        let (_, d) = parse(&deep);
        assert!(d.iter().any(|d| d.message.contains("nest more than")));
    }

    #[test]
    fn too_deep_grid_is_skipped_to_its_closer() {
        let n = MAX_DEPTH + 6;
        let deep = format!("grids nest more than {MAX_DEPTH} levels deep");
        // Rows after the deep grid, in it, and around it; `{` inside a cell is text.
        let src = format!(
            "{{\n[Top]\n{}a {{ b\n{{T\n+ x\n}}\n{}[After]\n}}",
            "{\n".repeat(n),
            "}\n".repeat(n)
        );
        let (w, d) = parse(&src);
        let messages: Vec<&str> = d.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, [deep.as_str()]);
        assert_eq!(w.root.rows.len(), 3, "{:?}", w.root.rows);
        assert_eq!(w.root.rows[0], [Widget::Button("Top".into())]);
        assert_eq!(w.root.rows[2], [Widget::Button("After".into())]);
        // Two deep siblings: still one error.
        let sibling = format!(
            "{}{{\n}}\n{{\n}}\n{}",
            "{\n".repeat(MAX_DEPTH),
            "}\n".repeat(MAX_DEPTH)
        );
        let (_, d) = parse(&sibling);
        assert_eq!(d.len(), 1, "{d:?}");
    }

    #[test]
    fn text_after_a_nested_grid_covers_only_that_cell() {
        let (w, d) = parse("{\n{a} x |{b} yy | c\n}");
        assert_eq!(d.len(), 2, "{d:?}");
        assert!(
            d.iter()
                .all(|d| d.message == "text after a nested grid is ignored")
        );
        assert_eq!(d[0].range, TextRange::new(6.into(), 7.into()));
        assert_eq!(d[1].range, TextRange::new(13.into(), 15.into()));
        assert_eq!(w.root.rows[0].len(), 3);
        // Many on one line stay linear.
        let src = format!("{{\n{}\n}}", "{a} x|".repeat(50_000));
        let started = cpu_time::ThreadTime::now();
        let (_, d) = parse(&src);
        assert_eq!(d.len(), 50_000);
        assert!(started.elapsed().as_secs() < 5);
    }
}
