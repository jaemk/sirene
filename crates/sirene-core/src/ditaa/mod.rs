//! Ditaa drawings (PDITAA-1): the model of an `@startditaa` document and the reader that
//! finds boxes, lines, and text in its ASCII art.

use rowan::{TextRange, TextSize};

use crate::diagnostic::Diagnostic;

/// The widest and tallest drawing read, in characters.
pub const MAX_SIDE: usize = 400;
/// The most steps the box search takes before the drawing is refused.
const MAX_STEPS: usize = 20_000_000;

/// A drawing: shapes at character-grid positions (PDITAA-3).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drawing {
    pub cols: usize,
    pub rows: usize,
    pub boxes: Vec<Shape>,
    pub lines: Vec<Line>,
    pub texts: Vec<Text>,
    /// `scale=N` on the `@startditaa` line; 1 when absent.
    pub scale: f32,
    /// The drawing's source rows, with the common indent and surrounding blank rows removed,
    /// and the `cXXX` and `{x}` tags read onto boxes blanked.
    pub source: Vec<String>,
}

/// A closed outline: its top left corner `(x, y)` and its size in characters between corners.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    /// `/` and `\` corners.
    pub round: bool,
    /// `=` or `:` in the outline.
    pub dashed: bool,
    /// A `cXXX` color tag, as RGB.
    pub fill: Option<[u8; 3]>,
    /// A `{x}` tag.
    pub tag: Option<String>,
}

/// A line of `-`, `=`, `|`, or `:`, between two points.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub x1: usize,
    pub y1: usize,
    pub x2: usize,
    pub y2: usize,
    pub dashed: bool,
    /// An arrowhead at `(x1, y1)` and at `(x2, y2)`.
    pub arrows: (bool, bool),
}

/// A run of text starting at `(x, y)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub x: usize,
    pub y: usize,
    pub text: String,
}

impl Drawing {
    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty() && self.lines.is_empty() && self.texts.is_empty()
    }
}

const TAGS: [&str; 7] = ["c", "d", "io", "mo", "o", "s", "tr"];

/// The color of a `cXXX` tag: a name or three hex digits.
fn color(code: &str) -> Option<[u8; 3]> {
    let named = match code {
        "RED" => 0xE32636,
        "GRE" => 0x90EE90,
        "BLU" => 0x4F8FD0,
        "PNK" => 0xFFC0CB,
        "YEL" => 0xFFFF66,
        "BLK" => 0x333333,
        "GRY" => 0xCCCCCC,
        "WHT" => 0xFFFFFF,
        _ => {
            if code.len() == 3 && code.bytes().all(|b| b.is_ascii_hexdigit()) {
                let d = |i: usize| u8::from_str_radix(&code[i..=i], 16).unwrap_or(0) * 17;
                return Some([d(0), d(1), d(2)]);
            }
            return None;
        }
    };
    Some([(named >> 16) as u8, (named >> 8) as u8, named as u8])
}

/// Reads `body`, the document's text with the `@start` and `@end` lines blanked so offsets are
/// the source's, and `options`, the text after `@startditaa` (PDITAA-2).
pub(crate) fn parse(body: &str, options: &str, options_at: usize) -> (Drawing, Vec<Diagnostic>) {
    let mut d = Vec::new();
    let mut scale = 1.0f32;
    let mut at = options_at;
    for word in options.split_whitespace() {
        let start = options[at - options_at..].find(word).map_or(at, |i| at + i);
        at = start + word.len();
        match word {
            "-E" | "--no-separation" | "-S" | "--no-shadows" => {}
            _ => match word.strip_prefix("scale=").map(str::parse::<f32>) {
                Some(Ok(n)) if n.is_finite() && n > 0.0 && n <= 10.0 => scale = n,
                _ => d.push(Diagnostic::warning(
                    TextRange::at(
                        TextSize::new(start as u32),
                        TextSize::new(word.len() as u32),
                    ),
                    format!("the option `{word}` is not read; ignoring it"),
                )),
            },
        }
    }
    let mut rows: Vec<(usize, Vec<char>)> = Vec::new();
    let mut offset = 0;
    for line in body.split('\n') {
        rows.push((offset, line.trim_end_matches('\r').chars().collect()));
        offset += line.len() + 1;
    }
    let blank_lead = rows
        .iter()
        .take_while(|(_, r)| r.iter().all(|c| *c == ' '))
        .count();
    rows.drain(..blank_lead);
    while rows
        .last()
        .is_some_and(|(_, r)| r.iter().all(|c| *c == ' '))
    {
        rows.pop();
    }
    let indent = rows
        .iter()
        .filter(|(_, r)| r.iter().any(|c| *c != ' '))
        .map(|(_, r)| r.iter().take_while(|c| **c == ' ').count())
        .min()
        .unwrap_or(0);
    let cols = rows
        .iter()
        .map(|(_, r)| r.len().saturating_sub(indent))
        .max()
        .unwrap_or(0);
    let mut drawing = Drawing {
        cols,
        rows: rows.len(),
        scale,
        ..Drawing::default()
    };
    if cols > MAX_SIDE || rows.len() > MAX_SIDE {
        d.push(Diagnostic::new(
            TextRange::default(),
            format!("a ditaa drawing is at most {MAX_SIDE} characters wide and tall"),
        ));
        return (Drawing::default(), d);
    }
    let grid: Vec<Vec<char>> = rows
        .iter()
        .map(|(_, r)| {
            let mut row: Vec<char> = r.iter().skip(indent).copied().collect();
            row.resize(cols, ' ');
            row
        })
        .collect();
    drawing.source = grid
        .iter()
        .map(|r| r.iter().collect::<String>().trim_end().to_owned())
        .collect();
    let mut finder = Finder {
        grid: &grid,
        edge: vec![vec![false; cols]; grid.len()],
        steps: 0,
    };
    if !finder.boxes(&mut drawing) {
        d.push(Diagnostic::new(
            TextRange::default(),
            "the drawing has too many outlines to read",
        ));
        return (Drawing::default(), d);
    }
    let Some(holders) = holders(&drawing.boxes, cols, grid.len()) else {
        d.push(Diagnostic::new(
            TextRange::default(),
            "the drawing has too many outlines to read",
        ));
        return (Drawing::default(), d);
    };
    finder.lines(&mut drawing);
    finder.texts(&mut drawing, &holders);
    (drawing, d)
}

/// The innermost box holding each cell, by index: the smallest by area, the first on a tie.
/// None when the boxes' interiors add up to more than the step budget.
fn holders(boxes: &[Shape], cols: usize, rows: usize) -> Option<Vec<Vec<Option<usize>>>> {
    let inner = |b: &Shape| b.w.saturating_sub(1) * b.h.saturating_sub(1);
    if boxes.iter().map(inner).sum::<usize>() > MAX_STEPS {
        return None;
    }
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    // Larger boxes first, so smaller ones overwrite them; on a tie the earlier index last.
    order.sort_by_key(|&i| {
        (
            std::cmp::Reverse(boxes.get(i).map_or(0, |b| b.w * b.h)),
            std::cmp::Reverse(i),
        )
    });
    let mut grid = vec![vec![None; cols]; rows];
    for i in order {
        let Some(b) = boxes.get(i) else { continue };
        for row in grid.iter_mut().take(b.y + b.h).skip(b.y + 1) {
            for cell in row.iter_mut().take(b.x + b.w).skip(b.x + 1) {
                *cell = Some(i);
            }
        }
    }
    Some(grid)
}

struct Finder<'a> {
    grid: &'a [Vec<char>],
    /// Cells on a box outline.
    edge: Vec<Vec<bool>>,
    steps: usize,
}

impl Finder<'_> {
    fn at(&self, x: usize, y: usize) -> char {
        self.grid
            .get(y)
            .and_then(|r| r.get(x))
            .copied()
            .unwrap_or(' ')
    }

    /// Finds each smallest closed outline from its top left corner. False when the search ran
    /// past its budget.
    fn boxes(&mut self, out: &mut Drawing) -> bool {
        let (cols, rows) = (out.cols, self.grid.len());
        for y in 0..rows {
            for x in 0..cols {
                if !matches!(self.at(x, y), '+' | '/') {
                    continue;
                }
                if let Some((x2, y2)) = self.close(x, y) {
                    if self.steps > MAX_STEPS {
                        return false;
                    }
                    let round = self.at(x, y) == '/'
                        || self.at(x2, y) == '\\'
                        || self.at(x, y2) == '\\'
                        || self.at(x2, y2) == '/';
                    let mut dashed = false;
                    for i in x..=x2 {
                        for j in [y, y2] {
                            self.edge[j][i] = true;
                            dashed |= self.at(i, j) == '=';
                        }
                    }
                    for j in y..=y2 {
                        for i in [x, x2] {
                            self.edge[j][i] = true;
                            dashed |= self.at(i, j) == ':';
                        }
                    }
                    out.boxes.push(Shape {
                        x,
                        y,
                        w: x2 - x,
                        h: y2 - y,
                        round,
                        dashed,
                        fill: None,
                        tag: None,
                    });
                } else if self.steps > MAX_STEPS {
                    return false;
                }
            }
        }
        true
    }

    /// The bottom right corner of the smallest outline whose top left corner is `(x, y)`.
    fn close(&mut self, x: usize, y: usize) -> Option<(usize, usize)> {
        let mut x2 = x + 1;
        while matches!(self.at(x2, y), '-' | '=' | '+' | '\\') {
            self.steps += 1;
            if x2 >= x + 2 && matches!(self.at(x2, y), '+' | '\\') {
                let mut y2 = y + 1;
                while matches!(self.at(x, y2), '|' | ':' | '+' | '\\')
                    && matches!(self.at(x2, y2), '|' | ':' | '+' | '/' | '\\')
                {
                    self.steps += 1;
                    if y2 >= y + 2
                        && matches!(self.at(x, y2), '+' | '\\')
                        && matches!(self.at(x2, y2), '+' | '/')
                        && (x + 1..x2).all(|i| matches!(self.at(i, y2), '-' | '=' | '+'))
                    {
                        self.steps += x2 - x;
                        return Some((x2, y2));
                    }
                    y2 += 1;
                }
            }
            if self.at(x2, y) == '\\' {
                break;
            }
            x2 += 1;
        }
        None
    }

    /// Lines of `-`, `=`, `|`, and `:` outside the outlines, with their arrowheads.
    #[allow(clippy::needless_range_loop)]
    fn lines(&mut self, out: &mut Drawing) {
        let rows = self.grid.len();
        let cols = out.cols;
        let free = |f: &Self, x: usize, y: usize, set: &[char]| {
            set.contains(&f.at(x, y))
                && !f
                    .edge
                    .get(y)
                    .and_then(|r| r.get(x))
                    .copied()
                    .unwrap_or(false)
        };
        let mut used = vec![vec![false; cols]; rows];
        for y in 0..rows {
            let mut x = 0;
            while x < cols {
                if free(self, x, y, &['-', '=']) {
                    let start = x;
                    let mut dashed = false;
                    while x < cols && (free(self, x, y, &['-', '=', '+'])) {
                        dashed |= self.at(x, y) == '=';
                        used[y][x] = true;
                        x += 1;
                    }
                    let mut end = x - 1;
                    while end > start && self.at(end, y) == '+' {
                        used[y][end] = false;
                        end -= 1;
                    }
                    let a = start > 0 && self.at(start - 1, y) == '<';
                    let b = self.at(end + 1, y) == '>';
                    // A lone `-` is text.
                    if start == end && !a && !b {
                        used[y][start] = false;
                        continue;
                    }
                    if a {
                        used[y][start - 1] = true;
                    }
                    if b {
                        used[y][end + 1] = true;
                    }
                    out.lines.push(Line {
                        x1: start,
                        y1: y,
                        x2: end,
                        y2: y,
                        dashed,
                        arrows: (a, b),
                    });
                } else {
                    x += 1;
                }
            }
        }
        for x in 0..cols {
            let mut y = 0;
            while y < rows {
                if free(self, x, y, &['|', ':']) {
                    let start = y;
                    let mut dashed = false;
                    while y < rows && free(self, x, y, &['|', ':', '+']) {
                        dashed |= self.at(x, y) == ':';
                        used[y][x] = true;
                        y += 1;
                    }
                    let mut end = y - 1;
                    while end > start && self.at(x, end) == '+' {
                        used[end][x] = false;
                        end -= 1;
                    }
                    let a = start > 0 && self.at(x, start - 1) == '^';
                    let b =
                        self.at(x, end + 1) == 'v' && !self.at(x + 1, end + 1).is_alphanumeric();
                    if start == end && !a && !b {
                        used[start][x] = false;
                        continue;
                    }
                    if a {
                        used[start - 1][x] = true;
                    }
                    if b {
                        used[end + 1][x] = true;
                    }
                    out.lines.push(Line {
                        x1: x,
                        y1: start,
                        x2: x,
                        y2: end,
                        dashed,
                        arrows: (a, b),
                    });
                } else {
                    y += 1;
                }
            }
        }
        self.edge.iter_mut().zip(&used).for_each(|(e, u)| {
            e.iter_mut().zip(u).for_each(|(e, u)| *e |= *u);
        });
    }

    /// The text outside outlines and lines, in runs split at two spaces, with `cXXX` and `{x}`
    /// tags taken out of the run and put on the box that holds it.
    fn texts(&mut self, out: &mut Drawing, holders: &[Vec<Option<usize>>]) {
        for y in 0..self.grid.len() {
            let mut x = 0;
            while x < out.cols {
                if self.at(x, y) == ' ' || self.edge[y][x] {
                    x += 1;
                    continue;
                }
                let start = x;
                let mut text = String::new();
                let mut gap = 0;
                while x < out.cols && !self.edge[y][x] {
                    let c = self.at(x, y);
                    if c == ' ' {
                        gap += 1;
                        if gap >= 2 {
                            break;
                        }
                    } else {
                        gap = 0;
                    }
                    text.push(c);
                    x += 1;
                }
                let text = text.trim_end().to_owned();
                let holder = holders.get(y).and_then(|r| r.get(start)).copied().flatten();
                let mut kept: Vec<&str> = Vec::new();
                let mut tagged = false;
                let mut col = start;
                for word in text.split(' ') {
                    let at = col;
                    let n = word.chars().count();
                    col += n + 1;
                    let tag = word
                        .strip_prefix('{')
                        .and_then(|w| w.strip_suffix('}'))
                        .filter(|t| TAGS.contains(t));
                    let fill = word.strip_prefix('c').and_then(color);
                    match (holder, tag, fill) {
                        (Some(i), Some(t), _) => {
                            out.boxes[i].tag = Some(t.to_owned());
                            tagged = true;
                            hide(&mut out.source, at, y, n);
                        }
                        (Some(i), _, Some(c)) if word.len() == 4 => {
                            out.boxes[i].fill = Some(c);
                            tagged = true;
                            hide(&mut out.source, at, y, n);
                        }
                        _ => kept.push(word),
                    }
                }
                let text = if tagged {
                    kept.join(" ").trim().to_owned()
                } else {
                    text
                };
                if !text.is_empty() {
                    out.texts.push(Text { x: start, y, text });
                }
            }
        }
    }
}

/// Blanks the `n` cells from `(x, y)` in the source rows: a tag the reader took out of the text.
fn hide(source: &mut [String], x: usize, y: usize, n: usize) {
    if let Some(row) = source.get_mut(y) {
        *row = row
            .chars()
            .enumerate()
            .map(|(i, c)| if (x..x + n).contains(&i) { ' ' } else { c })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(src: &str) -> Drawing {
        let (d, diags) = parse(src, "", 0);
        assert!(diags.is_empty(), "{diags:?}");
        d
    }

    #[test]
    fn a_box_with_text_and_a_color() {
        let d = read("+--------+\n| Hi cRED|\n+--------+\n");
        assert_eq!(d.boxes.len(), 1);
        assert_eq!(d.boxes[0].fill, Some([0xE3, 0x26, 0x36]));
        assert_eq!(
            d.texts,
            vec![Text {
                x: 2,
                y: 1,
                text: "Hi".into()
            }]
        );
    }

    #[test]
    fn nested_boxes_and_lines() {
        let d =
            read("+-----------+\n| +---+     |\n| | a |---->| \n| +---+     |\n+-----------+\n");
        assert_eq!(d.boxes.len(), 2, "{d:?}");
        assert!(d.lines.iter().any(|l| l.arrows.1), "{:?}", d.lines);
    }

    #[test]
    fn round_and_dashed() {
        let d = read("/---\\\n|   |\n\\---/\n");
        assert_eq!(d.boxes.len(), 1);
        assert!(d.boxes[0].round);
        let d = read("+===+\n:   :\n+===+\n");
        assert!(d.boxes[0].dashed);
    }

    #[test]
    fn options_and_limits() {
        let (d, diags) = parse("+--+\n|  |\n+--+\n", "scale=2 -E --bogus", 0);
        assert_eq!(d.scale, 2.0);
        assert_eq!(diags.len(), 1);
        let wide = "-".repeat(MAX_SIDE + 1);
        let (_, diags) = parse(&wide, "", 0);
        assert_eq!(diags.len(), 1);
        let (d, _) = parse(&"+".repeat(300), "", 0);
        assert!(d.cols == 300);
    }

    #[test]
    fn shape_tags_are_read_without_a_warning() {
        for tag in TAGS {
            let src = format!(
                "+--------+\n| {{{tag}}} a{}|\n+--------+\n",
                " ".repeat(3 - tag.len())
            );
            let (d, diags) = parse(&src, "", 0);
            assert_eq!(d.boxes[0].tag.as_deref(), Some(tag));
            assert!(diags.is_empty(), "{tag}: {diags:?}");
            assert_eq!(d.texts.len(), 1);
            assert_eq!(d.texts[0].text, "a");
        }
        // A tag outside a box, or an unknown one, is text.
        let (d, _) = parse("{s} {x}\n", "", 0);
        assert!(d.boxes.is_empty());
        assert_eq!(d.texts[0].text, "{s} {x}");
    }

    #[test]
    fn text_goes_to_the_innermost_box() {
        let d = read(
            "+------------+\n| +----+ cBLU|\n| |cRED|     |\n| +----+  a  |\n+------------+\n",
        );
        assert_eq!(d.boxes.len(), 2, "{d:?}");
        let inner = d.boxes.iter().find(|b| b.w == 5).map(|b| b.fill);
        let outer = d.boxes.iter().find(|b| b.w == 13).map(|b| b.fill);
        assert_eq!(inner, Some(Some([0xE3, 0x26, 0x36])));
        assert_eq!(outer, Some(Some([0x4F, 0x8F, 0xD0])));
        assert_eq!(d.texts.len(), 1, "{:?}", d.texts);
    }

    #[test]
    fn many_boxes_with_text_are_cheap() {
        let n = 133;
        let mut src = String::new();
        for _ in 0..n {
            src.push_str(&"+-+".repeat(n));
            src.push('\n');
            src.push_str(&"|a|".repeat(n));
            src.push('\n');
            src.push_str(&"+-+".repeat(n));
            src.push('\n');
        }
        let started = cpu_time::ThreadTime::now();
        let d = read(&src);
        assert!(d.boxes.len() >= n * n, "{}", d.boxes.len());
        assert_eq!(d.texts.len(), n * n);
        assert!(started.elapsed().as_secs() < 5);
    }

    #[test]
    fn many_blank_rows_are_cheap() {
        let src = format!(
            "{}+--+\n|  |\n+--+\n{}",
            "\n".repeat(200_000),
            "\n".repeat(200_000)
        );
        let started = cpu_time::ThreadTime::now();
        let (d, _) = parse(&src, "", 0);
        assert_eq!(d.boxes.len(), 1);
        assert!(started.elapsed().as_secs() < 5);
    }
}
