//! The ASCII renderer (LMATH-4): a formula as rows of text.
//!
//! It reads the parse tree, not the box tree, and builds blocks of characters with a baseline,
//! which are joined side by side (aligned on the baselines) or stacked. A fraction is a numerator,
//! a rule of `-` and a denominator; a table is aligned columns. What the glyphs are depends on the
//! character set (`glyphs`): with `UnicodeMath` scripts are Unicode super- and subscript
//! characters where they exist and `^`/`_` forms where not, a radical is `√` under an overline
//! row, and operators and delimiter pieces are Unicode symbols. With `Unicode` and `Ascii` scripts
//! are always `^`/`_` forms, a radical is `\/` under a row of `_`, and a symbol is a character the
//! set has, its ASCII name (`<=`, `alpha`, `sum`), or `?`. A node it has no drawing for shows its
//! source text. It never panics.

use std::borrow::Cow;

use super::{
    ast::{AlignSpec, Array, MathClass, Measurement, Node, NodeKind, OpContent, StyleName},
    error::MathError,
    formula::MathStyle,
    glyphs, limits,
    options::Options,
    parser::{Settings, parse_with},
    symbols::{AtomGroup, Mode, Name, lookup},
};
use crate::ascii::Charset;

/// Typesets `source`, a formula in TeX math mode (no `$` delimiters), as rows of text drawn with
/// `charset`.
///
/// Trailing spaces and blank rows at either end are removed. Fails as `typeset` does.
pub fn ascii_formula(
    source: &str,
    style: MathStyle,
    charset: Charset,
) -> Result<String, MathError> {
    Ok(ascii_formula_rows(source, style, charset)?.0.join("\n"))
}

/// Like `ascii_formula`, but as the rows and the index of the row the baseline is on, so a
/// formula can sit in a line of text.
pub fn ascii_formula_rows(
    source: &str,
    style: MathStyle,
    charset: Charset,
) -> Result<(Vec<String>, usize), MathError> {
    let nodes = parse_with(
        source,
        Settings {
            display_mode: style == MathStyle::Display,
        },
    )?;
    // Layout rejects what the scene would, so the two outputs agree on what is an error.
    super::formula::checked_layout(&nodes, style == MathStyle::Display)?;
    reset_budget();
    let renderer = Renderer {
        source,
        compact: false,
        charset,
    };
    let block = renderer.list(&nodes, style == MathStyle::Display);
    if reset_budget() {
        return Err(MathError::new("formula too large to draw as text", 0..0));
    }
    Ok(block.finish_rows(charset))
}

thread_local! {
    /// The cells the render in progress may still allocate, over all its blocks.
    static BUDGET: std::cell::Cell<usize> = const { std::cell::Cell::new(limits::MAX_ASCII_CELLS) };
    /// Set once the budget is spent: every block built after that is empty and the render fails
    /// when it is done.
    static OVERSIZE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Refills the budget and clears the spent flag, returning whether it was set.
fn reset_budget() -> bool {
    BUDGET.with(|b| b.set(limits::MAX_ASCII_CELLS));
    OVERSIZE.with(|flag| flag.replace(false))
}

/// Charges a block of `height` rows and `width` columns to the render's budget. True if it does
/// not fit (or the budget is already spent), and the caller then builds an empty block.
fn too_big(height: usize, width: usize) -> bool {
    if OVERSIZE.with(std::cell::Cell::get) {
        return true;
    }
    // A row costs at least a cell, so a tall block of nothing is bounded too.
    let cost = height.saturating_mul(width.max(1));
    let left = BUDGET.with(std::cell::Cell::get);
    if cost > left {
        OVERSIZE.with(|flag| flag.set(true));
        BUDGET.with(|b| b.set(0));
        return true;
    }
    BUDGET.with(|b| b.set(left - cost));
    false
}

/// How a block's rows sit in a wider space.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

/// A rectangle of characters with the row the baseline is on.
#[derive(Clone, Debug, Default)]
struct Block {
    rows: Vec<Vec<char>>,
    base: usize,
    width: usize,
}

/// Held in the cell after a character two columns wide, so that a row has as many cells as it
/// takes columns on screen; `finish_rows` drops it.
const WIDE_FILL: char = '\0';

/// The cells of a line of text, one per column on screen: each character, and `WIDE_FILL` after
/// a wide one. A zero-width character (a joiner, a variation selector, a combining mark) is
/// dropped, and a control character or NUL, which would collide with `WIDE_FILL`, is U+FFFD.
fn cells_of(line: &str) -> Vec<char> {
    let mut cells = Vec::with_capacity(line.len());
    for c in line.chars() {
        let c = match unicode_width::UnicodeWidthChar::width(c) {
            None => '\u{fffd}',
            Some(0) if c != '\0' => continue,
            Some(_) if c == '\0' => '\u{fffd}',
            Some(_) => c,
        };
        cells.push(c);
        if unicode_width::UnicodeWidthChar::width(c) == Some(2) {
            cells.push(WIDE_FILL);
        }
    }
    cells
}

impl Block {
    /// The text as rows, the baseline on the first.
    fn text(s: &str) -> Block {
        let lines: Vec<Vec<char>> = s.split('\n').map(cells_of).collect();
        let width = lines.iter().map(Vec::len).max().unwrap_or(0);
        if width == 0 && lines.len() <= 1 {
            return Block::default();
        }
        if too_big(lines.len(), width) {
            return Block::default();
        }
        let rows = lines
            .into_iter()
            .map(|mut l| {
                l.resize(width, ' ');
                l
            })
            .collect();
        Block {
            rows,
            base: 0,
            width,
        }
    }

    fn filled(ch: char, width: usize, height: usize, base: usize) -> Block {
        if too_big(height, width) {
            return Block::default();
        }
        Block {
            rows: vec![vec![ch; width]; height],
            base,
            width,
        }
    }

    fn height(&self) -> usize {
        self.rows.len()
    }

    fn below(&self) -> usize {
        self.rows.len().saturating_sub(self.base + 1)
    }

    fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The single row of the block as text, if it has one; the `WIDE_FILL` cells are dropped, so
    /// `Block::text` of it gives the same cells back.
    fn one_row(&self) -> Option<String> {
        match self.rows.as_slice() {
            [row] => Some(row.iter().filter(|c| **c != WIDE_FILL).collect()),
            _ => None,
        }
    }

    /// Blocks side by side, their baselines on one row.
    fn hcat(parts: Vec<Block>) -> Block {
        let live = || parts.iter().filter(|p| !p.is_empty());
        if live().next().is_none() {
            return Block {
                width: parts.iter().map(|p| p.width).sum(),
                ..Block::default()
            };
        }
        let above = live().map(|p| p.base).max().unwrap_or(0);
        let below = live().map(Block::below).max().unwrap_or(0);
        let height = above + below + 1;
        let width = parts.iter().map(|p| p.width).sum();
        if too_big(height, width) {
            return Block::default();
        }
        let mut rows: Vec<Vec<char>> = vec![Vec::with_capacity(width); height];
        for part in &parts {
            for (r, row) in rows.iter_mut().enumerate() {
                match (r + part.base)
                    .checked_sub(above)
                    .and_then(|i| part.rows.get(i))
                    .filter(|_| !part.is_empty())
                {
                    Some(cells) => row.extend(cells),
                    None => row.extend(std::iter::repeat_n(' ', part.width)),
                }
            }
        }
        Block {
            rows,
            base: above,
            width,
        }
    }

    /// Blocks one under another, the baseline that of part `base_part`.
    fn stack(parts: Vec<Block>, base_part: usize, align: Align) -> Block {
        let width = parts.iter().map(|p| p.width).max().unwrap_or(0);
        let base = parts
            .iter()
            .take(base_part)
            .map(Block::height)
            .sum::<usize>()
            + parts.get(base_part).map_or(0, |p| p.base);
        let total: usize = parts.iter().map(Block::height).sum();
        if too_big(total, width) {
            return Block::default();
        }
        let mut rows = Vec::new();
        for part in &parts {
            let spare = width - part.width;
            let left = match align {
                Align::Left => 0,
                Align::Center => spare / 2,
                Align::Right => spare,
            };
            for cells in &part.rows {
                let mut row = vec![' '; left];
                row.extend(cells);
                row.resize(width, ' ');
                rows.push(row);
            }
        }
        Block { rows, base, width }
    }

    fn padded(self, width: usize, align: Align) -> Block {
        if self.width >= width {
            return self;
        }
        let filler = Block {
            width,
            ..Block::default()
        };
        let base = self.base;
        let mut out = Block::stack(vec![self, filler], 0, align);
        out.base = base;
        out
    }

    fn blank_like(&self) -> Block {
        if too_big(self.height(), self.width) {
            return Block::default();
        }
        Block {
            rows: vec![vec![' '; self.width]; self.height()],
            base: self.base,
            width: self.width,
        }
    }

    fn map_chars(mut self, f: impl Fn(char) -> char) -> Block {
        for row in &mut self.rows {
            for c in row.iter_mut() {
                *c = f(*c);
            }
        }
        self
    }

    /// The rows as text, trailing spaces and blank rows at either end cut, and the index of the
    /// baseline row among them. With `Ascii` a cell that is not printable ASCII is `?` (a wide
    /// character, which takes two cells, two): the glyphs are mapped as they are built, so this
    /// only holds what no builder mapped.
    fn finish_rows(self, charset: Charset) -> (Vec<String>, usize) {
        let ascii = charset == Charset::Ascii;
        let lines: Vec<String> = self
            .rows
            .iter()
            .map(|r| {
                let mut line = String::with_capacity(r.len());
                let mut wide = false;
                for &c in r {
                    if c == WIDE_FILL {
                        if ascii && wide {
                            line.push('?');
                        }
                        wide = false;
                        continue;
                    }
                    wide = ascii && !glyphs::is_ascii_cell(c);
                    line.push(if wide { '?' } else { c });
                }
                line.trim_end().to_owned()
            })
            .collect();
        let first = lines.iter().position(|l| !l.is_empty());
        let last = lines.iter().rposition(|l| !l.is_empty());
        match (first, last) {
            (Some(a), Some(b)) => {
                let rows = lines.get(a..=b).map(<[String]>::to_vec).unwrap_or_default();
                let base = self
                    .base
                    .saturating_sub(a)
                    .min(rows.len().saturating_sub(1));
                (rows, base)
            }
            _ => (Vec::new(), 0),
        }
    }
}

/// The spacing class of a node in a list, as far as the renderer spaces by it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Ord,
    Bin,
    Rel,
    Open,
    Close,
    Punct,
    Op,
}

fn class_of(n: &Node<'_>) -> Class {
    if n.mode == Mode::Text {
        return Class::Ord;
    }
    match &n.kind {
        NodeKind::Symbol { group, .. } => match group {
            AtomGroup::Bin => Class::Bin,
            AtomGroup::Rel => Class::Rel,
            AtomGroup::Open => Class::Open,
            AtomGroup::Close => Class::Close,
            AtomGroup::Punct => Class::Punct,
            AtomGroup::Op => Class::Op,
            _ => Class::Ord,
        },
        NodeKind::MClass { class, .. } => match class {
            MathClass::Bin => Class::Bin,
            MathClass::Rel => Class::Rel,
            MathClass::Open => Class::Open,
            MathClass::Close => Class::Close,
            MathClass::Punct => Class::Punct,
            _ => Class::Ord,
        },
        NodeKind::Op { .. } | NodeKind::OperatorName { .. } => Class::Op,
        NodeKind::XArrow { .. } => Class::Rel,
        NodeKind::HtmlMathml { html, .. } => html.first().map_or(Class::Ord, class_of),
        NodeKind::SupSub {
            base: Some(base), ..
        } => class_of(base),
        _ => Class::Ord,
    }
}

/// Whether a node is `\\not`, which strikes through the symbol after it (KaTeX's `\\@not`).
fn is_not(n: &Node<'_>) -> bool {
    match &n.kind {
        NodeKind::MClass { body, .. } | NodeKind::Group { body, .. } => {
            matches!(body.as_slice(), [only] if is_not(only))
        }
        NodeKind::HtmlMathml { html, .. } => html.first().is_some_and(is_not),
        NodeKind::Lap { body, .. } => is_not(body),
        NodeKind::Symbol { name, .. } => {
            lookup(Mode::Math, *name).is_some_and(|s| s.replace == "\u{e020}")
        }
        _ => false,
    }
}

/// A block with a slash through it: one character takes its negated form (with `Unicode` and
/// `Ascii`, a relation written as text takes a `!` before it, and any other block a `/`).
fn negated(block: Block, charset: Charset) -> Block {
    let Some(row) = block.one_row() else {
        return block;
    };
    if charset != Charset::UnicodeMath {
        let relation = row.chars().next().is_some_and(|c| !c.is_alphanumeric())
            || matches!(
                row.as_str(),
                "in" | "ni" | "subset" | "supset" | "subseteq" | "supseteq" | "prec" | "succ"
            );
        let mark = if relation { "!" } else { "/" };
        return Block::text(&format!("{mark}{row}"));
    }
    let mut chars = row.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return Block::hcat(vec![Block::text("/"), block]);
    };
    let n = match c {
        '=' => '\u{2260}',
        '<' => '\u{226e}',
        '>' => '\u{226f}',
        '\u{2208}' => '\u{2209}',
        '\u{220b}' => '\u{220c}',
        '\u{2264}' => '\u{2270}',
        '\u{2265}' => '\u{2271}',
        '\u{2282}' => '\u{2284}',
        '\u{2283}' => '\u{2285}',
        '\u{2286}' => '\u{2288}',
        '\u{2287}' => '\u{2289}',
        '\u{2261}' => '\u{2262}',
        '\u{223c}' => '\u{2241}',
        '\u{2248}' => '\u{2249}',
        '\u{2243}' => '\u{2244}',
        '\u{2245}' => '\u{2247}',
        '\u{2192}' => '\u{219b}',
        '\u{2190}' => '\u{219a}',
        '\u{21d2}' => '\u{21cf}',
        '\u{21d0}' => '\u{21cd}',
        '\u{2203}' => '\u{2204}',
        '\u{2223}' => '\u{2224}',
        '\u{2225}' => '\u{2226}',
        '\u{227a}' => '\u{2280}',
        '\u{227b}' => '\u{2281}',
        other => return Block::hcat(vec![Block::text("/"), Block::text(&other.to_string())]),
    };
    Block::text(&n.to_string())
}

/// Whether a node is a delimiter pair that the spacing after an operator should not split from.
fn is_open(n: &Node<'_>) -> bool {
    matches!(n.kind, NodeKind::LeftRight { .. }) || class_of(n) == Class::Open
}

struct Renderer<'s> {
    source: &'s str,
    /// Set inside scripts and limits' scripts: no spaces around operators.
    compact: bool,
    /// The characters glyphs are drawn with.
    charset: Charset,
}

impl Renderer<'_> {
    /// Whether the glyphs are those of `UnicodeMath`, which draws the symbol table's characters.
    fn rich(&self) -> bool {
        self.charset == Charset::UnicodeMath
    }

    /// The character of a horizontal rule or line (the boxes' own).
    fn hbar(&self) -> char {
        if self.charset == Charset::Ascii {
            '-'
        } else {
            '\u{2500}'
        }
    }

    /// The character of a vertical rule or line.
    fn vbar(&self) -> char {
        if self.charset == Charset::Ascii {
            '|'
        } else {
            '\u{2502}'
        }
    }

    /// Text of the symbol table (or generated) as drawn, `?` for a character with no form.
    fn glyph<'t>(&self, s: &'t str) -> Cow<'t, str> {
        glyphs::text(s, self.charset)
    }

    /// Text from the source as drawn.
    fn literal<'t>(&self, s: &'t str) -> Cow<'t, str> {
        glyphs::literal(s, self.charset)
    }

    /// Nodes in a row, spaced as TeX spaces atoms; a line break stacks lines.
    fn list(&self, nodes: &[Node<'_>], display: bool) -> Block {
        if nodes.iter().any(|n| matches!(n.kind, NodeKind::Cr { .. })) {
            let lines: Vec<Block> = nodes
                .split(|n| matches!(n.kind, NodeKind::Cr { .. }))
                .map(|line| self.line(line, display))
                .collect();
            return Block::stack(lines, 0, Align::Left);
        }
        self.line(nodes, display)
    }

    fn line(&self, nodes: &[Node<'_>], display: bool) -> Block {
        // Each node drawn, with its class and whether it opens; `\not` joins the node after it.
        let mut items: Vec<(Class, bool, Block, bool)> = Vec::new();
        let mut trailing: Vec<bool> = Vec::new();
        let mut at = 0;
        while let Some(node) = nodes.get(at) {
            at += 1;
            let (node, negate) = match nodes.get(at) {
                Some(next) if is_not(node) => {
                    at += 1;
                    (next, true)
                }
                _ => (node, false),
            };
            let block = self.node(node, display);
            // A symbol written as a word (`alpha`, `in`) is set off from letters next to it.
            let word = !self.rich()
                && matches!(node.kind, NodeKind::Symbol { .. })
                && block
                    .one_row()
                    .is_some_and(|r| r.len() > 1 && r.chars().all(|c| c.is_ascii_alphabetic()));
            let block = if negate {
                negated(block, self.charset)
            } else {
                block
            };
            // `\notin` strikes the symbol before it with a slash laid over it.
            if matches!(
                &node.kind,
                NodeKind::Lap {
                    alignment: "llap",
                    ..
                }
            ) && block.one_row().is_some_and(|r| r.trim() == "/")
                && let Some(last) = items.last_mut()
            {
                last.2 = negated(std::mem::take(&mut last.2), self.charset);
                continue;
            }
            // A script written with `^` or `_` and ending in a letter or digit (`sum_(i=1)^n`) is
            // set off from a letter after it, which would read as part of the script.
            let script_end = !self.rich()
                && matches!(node.kind, NodeKind::SupSub { .. })
                && block
                    .one_row()
                    .and_then(|r| r.chars().last())
                    .is_some_and(|c| c.is_ascii_alphanumeric());
            trailing.push(script_end);
            items.push((class_of(node), is_open(node), block, word));
        }
        // The first and last character of each item that is one row, and whether it is a word.
        let ends: Vec<(Option<char>, Option<char>, bool)> = items
            .iter()
            .map(|(_, _, block, word)| {
                let row = block.one_row().unwrap_or_default();
                (row.chars().next(), row.chars().last(), *word)
            })
            .collect();
        let mut pieces: Vec<Block> = Vec::new();
        let mut last_space = false;
        let space = |pieces: &mut Vec<Block>, last_space: &mut bool| {
            if !pieces.is_empty() && !*last_space {
                pieces.push(Block::text(" "));
                *last_space = true;
            }
        };
        let count = items.len();
        let classes: Vec<Class> = items.iter().map(|i| i.0).collect();
        let nodes_open: Vec<bool> = items.iter().map(|i| i.1).collect();
        for (i, (class, _, block, _)) in items.into_iter().enumerate() {
            let prev = i.checked_sub(1).and_then(|j| classes.get(j)).copied();
            if let Some(((_, last, left), (first, _, right))) =
                i.checked_sub(1).and_then(|j| ends.get(j)).zip(ends.get(i))
                && (*left || *right || trailing.get(i - 1).copied().unwrap_or(false))
                && last.is_some_and(|c| c.is_ascii_alphanumeric())
                && first.is_some_and(|c| c.is_ascii_alphanumeric())
            {
                space(&mut pieces, &mut last_space);
            }
            let next = classes.get(i + 1).copied();
            let binary = class == Class::Bin
                && prev.is_some_and(|p| {
                    !matches!(
                        p,
                        Class::Bin | Class::Rel | Class::Open | Class::Punct | Class::Op
                    )
                })
                && next.is_some_and(|n| !matches!(n, Class::Rel | Class::Close | Class::Punct));
            let blank = block.is_empty() && block.width == 0;
            let has_next = i + 1 < count;
            if self.compact {
                pieces.push(block);
                last_space = false;
                continue;
            }
            match class {
                Class::Rel | Class::Bin if class == Class::Rel || binary => {
                    space(&mut pieces, &mut last_space);
                    pieces.push(block);
                    last_space = false;
                    if has_next {
                        space(&mut pieces, &mut last_space);
                    }
                }
                Class::Punct => {
                    pieces.push(block);
                    last_space = false;
                    if has_next {
                        space(&mut pieces, &mut last_space);
                    }
                }
                Class::Op => {
                    pieces.push(block);
                    last_space = false;
                    let opens = nodes_open.get(i + 1).copied().unwrap_or(true);
                    if has_next && !opens && next != Some(Class::Close) {
                        space(&mut pieces, &mut last_space);
                    }
                }
                _ => {
                    pieces.push(block);
                    if !blank {
                        last_space = false;
                    }
                }
            }
        }
        Block::hcat(pieces)
    }

    /// The source of a node, for a node with no drawing.
    fn source_of(&self, n: &Node<'_>) -> Block {
        self.source
            .get(n.span.clone())
            .map(|s| Block::text(&self.literal(s)))
            .unwrap_or_default()
    }

    fn node(&self, n: &Node<'_>, d: bool) -> Block {
        match &n.kind {
            NodeKind::Symbol { group, name } => self.symbol(n, *group, *name),
            NodeKind::Group { body, .. }
            | NodeKind::Color { body, .. }
            | NodeKind::Sizing { body, .. }
            | NodeKind::Pmb { body, .. }
            | NodeKind::HBox { body }
            | NodeKind::Text { body, .. }
            | NodeKind::MClass { body, .. } => self.list(body, d),
            NodeKind::Styling { style, body, .. } => self.list(body, *style == StyleName::Display),
            NodeKind::SupSub { base, sup, sub } => {
                self.supsub(base.as_deref(), sup.as_deref(), sub.as_deref(), d)
            }
            NodeKind::Frac {
                numer,
                denom,
                bar,
                left,
                right,
                ..
            } => self.frac(numer, denom, *bar, left.as_deref(), right.as_deref(), d),
            NodeKind::Infix { .. } => self.source_of(n),
            NodeKind::Sqrt { body, index } => self.sqrt(body, index.as_deref(), d),
            NodeKind::Font { font, body } => {
                let block = self.node(body, d);
                if *font == "mathbb" && self.rich() {
                    block.map_chars(double_struck)
                } else {
                    block
                }
            }
            NodeKind::Overline { body } => {
                let body = self.node(body, d);
                let bar = Block::filled(if self.rich() { '\u{af}' } else { '_' }, body.width, 1, 0);
                let base = body.base + 1;
                let mut out = Block::stack(vec![bar, body], 1, Align::Left);
                out.base = base;
                out
            }
            NodeKind::Underline { body } => {
                let body = self.node(body, d);
                let bar = Block::filled('_', body.width, 1, 0);
                Block::stack(vec![body, bar], 0, Align::Left)
            }
            NodeKind::DelimSizing { delim, .. } | NodeKind::Middle { delim } => {
                self.delim(delim, 0, 0)
            }
            NodeKind::LeftRight {
                body, left, right, ..
            } => self.left_right(body, left, right, d),
            NodeKind::Accent { label, base, .. } => self.accent(label, base, d),
            NodeKind::AccentUnder { label, base } => self.accent_under(label, base, d),
            NodeKind::Op { content, .. } => match content {
                OpContent::Name(name) => Block::text(&self.op_text(name)),
                OpContent::Body(body) => self.list(body, d),
            },
            NodeKind::OperatorName { body, .. } => self.list(body, false),
            NodeKind::Kern { dimension } => Block::text(&" ".repeat(cells(dimension))),
            NodeKind::Rule { width, height, .. } => {
                if em_of(height) > em_of(width) {
                    Block::filled(self.vbar(), 1, cells(height).max(1), 0)
                } else {
                    Block::filled(self.hbar(), cells(width).max(1), 1, 0)
                }
            }
            NodeKind::Phantom { body } => self.list(body, d).blank_like(),
            NodeKind::VPhantom { body } => {
                let b = self.node(body, d);
                if too_big(b.height(), 1) {
                    return Block::default();
                }
                Block {
                    rows: vec![Vec::new(); b.height()],
                    base: b.base,
                    width: 0,
                }
            }
            NodeKind::Smash { body, .. }
            | NodeKind::Lap { body, .. }
            | NodeKind::RaiseBox { body, .. }
            | NodeKind::VCenter { body }
            | NodeKind::ReflectBox { body } => self.node(body, d),
            NodeKind::Array(array) => self.array(array, d),
            NodeKind::Tag { body, tag } => Block::hcat(vec![
                self.list(body, d),
                Block::text("  ("),
                self.list(tag, false),
                Block::text(")"),
            ]),
            NodeKind::Enclose { label, body, .. } => {
                let body = self.node(body, d);
                if matches!(label.as_str(), "\\fbox" | "\\fcolorbox" | "\\boxed") {
                    boxed(body, self.charset)
                } else {
                    body
                }
            }
            NodeKind::MathChoice { display, text, .. } => {
                self.list(if d { display } else { text }, d)
            }
            NodeKind::Verb { body, .. } => Block::text(&self.literal(body)),
            NodeKind::HtmlMathml { html, .. } => self.list(html, d),
            NodeKind::CharCode(c) => Block::text(&self.literal(&c.to_string())),
            NodeKind::XArrow { label, body, below } => self.xarrow(label, body, below.as_deref()),
            NodeKind::HorizBrace {
                label,
                is_over,
                base,
            } => {
                let base = self.node(base, d);
                let brace = label.contains("brace");
                let w = base.width;
                let line = bracket_line(w, *is_over, brace, self.charset);
                if *is_over {
                    let at = base.base + 1;
                    let mut out = Block::stack(vec![line, base], 1, Align::Left);
                    out.base = at;
                    out
                } else {
                    Block::stack(vec![base, line], 0, Align::Left)
                }
            }
            NodeKind::CdLabel { label, .. } => self.node(label, d),
            NodeKind::CdLabelParent { fragment } => self.node(fragment, d),
            NodeKind::Raw { .. }
            | NodeKind::Url { .. }
            | NodeKind::Size { .. }
            | NodeKind::ColorToken(_)
            | NodeKind::Internal
            | NodeKind::Cr { .. }
            | NodeKind::Environment { .. } => Block::default(),
        }
    }

    fn symbol(&self, n: &Node<'_>, group: AtomGroup, name: Name<'_>) -> Block {
        if group == AtomGroup::Spacing {
            let width = match name {
                Name::Control("quad" | "enspace") => 2,
                Name::Control("qquad") => 4,
                Name::Control("!" | "negthinspace" | "negmedspace" | "negthickspace") => 0,
                _ => 1,
            };
            return Block::text(&" ".repeat(width));
        }
        match lookup(n.mode, name) {
            Some(symbol) => {
                let shown = plain_space(symbol.replace);
                if self.rich() {
                    return Block::text(&shown);
                }
                // A symbol with no form in the set shows its command, if that is plain.
                let command = || {
                    self.source
                        .get(n.span.clone())
                        .filter(|s| s.starts_with('\\') && s.chars().all(glyphs::is_ascii_cell))
                };
                match (glyphs::exact(&shown, self.charset), command()) {
                    (Some(text), _) => Block::text(&text),
                    (None, Some(source)) => Block::text(source),
                    (None, None) => Block::text(&self.glyph(&shown)),
                }
            }
            None => match name {
                Name::Char(text) => Block::text(&self.literal(text)),
                Name::Control(_) => self.source_of(n),
            },
        }
    }

    /// A large operator's character, or the name of a text operator, from its command.
    fn op_text(&self, name: &str) -> String {
        let word = name.strip_prefix('\\').unwrap_or(name);
        match lookup(Mode::Math, Name::Control(word)) {
            Some(symbol) => {
                let shown = plain_space(symbol.replace);
                if self.rich() {
                    shown
                } else {
                    glyphs::exact(&shown, self.charset).unwrap_or_else(|| word.to_owned())
                }
            }
            None => word.to_owned(),
        }
    }

    fn supsub(
        &self,
        base: Option<&Node<'_>>,
        sup: Option<&Node<'_>>,
        sub: Option<&Node<'_>>,
        d: bool,
    ) -> Block {
        let base_block = base.map(|b| self.node(b, d)).unwrap_or_default();
        if base.is_some_and(|b| stacked(b, d)) {
            let mut parts = Vec::new();
            let mut at = 0;
            if let Some(s) = sup {
                parts.push(self.node(s, false));
                at = 1;
            }
            parts.push(base_block);
            if let Some(s) = sub {
                parts.push(self.node(s, false));
            }
            return Block::stack(parts, at, Align::Center);
        }
        let small = Renderer {
            source: self.source,
            compact: true,
            charset: self.charset,
        };
        let sup = sup.map(|s| script(small.node(s, false), true, self.charset));
        let sub = sub.map(|s| script(small.node(s, false), false, self.charset));
        // The subscript comes first in every form (`x_i^2`, `int_0^1`), as in AsciiMath.
        let mut parts = vec![base_block];
        parts.extend(sub.into_iter().chain(sup).map(|(b, _)| b));
        Block::hcat(parts)
    }

    fn frac(
        &self,
        numer: &Node<'_>,
        denom: &Node<'_>,
        bar: bool,
        left: Option<&str>,
        right: Option<&str>,
        d: bool,
    ) -> Block {
        let numer = self.node(numer, d);
        let denom = self.node(denom, d);
        let width = numer.width.max(denom.width) + if bar { 2 } else { 0 };
        let mut parts = vec![numer];
        let mut base = parts.first().map_or(0, |p| p.height().saturating_sub(1));
        if bar {
            parts.push(Block::filled('-', width, 1, 0));
            base += 1;
        }
        parts.push(denom);
        let mut body = Block::stack(parts, 0, Align::Center);
        body.base = base;
        let (above, below) = (body.base, body.below());
        Block::hcat(vec![
            left.map(|l| self.delim(l, above, below))
                .unwrap_or_default(),
            body,
            right
                .map(|r| self.delim(r, above, below))
                .unwrap_or_default(),
        ])
    }

    fn sqrt(&self, body: &Node<'_>, index: Option<&Node<'_>>, d: bool) -> Block {
        let body = self.node(body, d);
        let index = index.map(|i| {
            let b = self.node(i, false);
            if self.rich() {
                return match script_string(&b, true) {
                    Some(s) => s,
                    None => format!("({})", b.one_row().unwrap_or_default()),
                };
            }
            // The index is a digit or a letter as it is, and in parentheses if more.
            let row = b.one_row().unwrap_or_default();
            let digits = !row.is_empty() && row.chars().all(|c| c.is_ascii_digit());
            let letter =
                matches!(row.chars().collect::<Vec<_>>().as_slice(), [c] if c.is_alphanumeric());
            if digits || letter {
                row
            } else {
                format!("({row})")
            }
        });
        let lead: Vec<char> = index.unwrap_or_default().chars().collect();
        let pad = lead.len();
        // The radical is a character, or `\/` with the other sets.
        let radical: &[char] = if self.rich() {
            &['\u{221a}']
        } else {
            &['\\', '/']
        };
        let over = if self.rich() { '\u{af}' } else { '_' };
        let indent = pad + radical.len();
        if too_big(body.height() + 1, indent + body.width) {
            return Block::default();
        }
        let mut rows = Vec::new();
        let mut top = vec![' '; indent];
        top.extend(std::iter::repeat_n(over, body.width));
        rows.push(top);
        for (r, cells) in body.rows.iter().enumerate() {
            let mut row = vec![' '; indent];
            if r == body.base {
                row = lead.clone();
                row.extend(radical);
            }
            row.extend(cells);
            rows.push(row);
        }
        Block {
            rows,
            base: body.base + 1,
            width: indent + body.width,
        }
    }

    /// A delimiter `above` rows above the baseline and `below` rows below it, as one character
    /// if it is one row and pieces if it is more.
    fn delim(&self, delim: &str, above: usize, below: usize) -> Block {
        let name = delim.strip_prefix('\\');
        let found = match name {
            Some(word) => lookup(Mode::Math, Name::Control(word)),
            None => lookup(Mode::Math, Name::Char(delim)),
        };
        let shown = found.map_or(delim.strip_prefix('\\').unwrap_or(delim), |s| s.replace);
        let Some(c) = shown.chars().next().filter(|c| *c != '.') else {
            return Block::default();
        };
        let height = above.saturating_add(below).saturating_add(1);
        // One row is the delimiter as a symbol, which may be more than a character.
        if height == 1 && !self.rich() {
            return Block::text(&self.glyph(&c.to_string()));
        }
        if too_big(height, 1) {
            return Block::default();
        }
        let mut rows = Vec::with_capacity(height);
        for r in 0..height {
            let at = if height == 1 {
                Piece::Whole
            } else if r == 0 {
                Piece::Top
            } else if r + 1 == height {
                Piece::Bottom
            } else if height >= 3 && r == height / 2 {
                Piece::Middle
            } else {
                Piece::Extender
            };
            rows.push(vec![if self.rich() {
                delim_char(c, at)
            } else {
                plain_delim_char(c, at, r, height, self.charset)
            }]);
        }
        Block {
            rows,
            base: above,
            width: 1,
        }
    }

    fn left_right(&self, body: &[Node<'_>], left: &str, right: &str, d: bool) -> Block {
        // The body in segments split at `\middle`, with the delimiters between them.
        let mut segments: Vec<Block> = Vec::new();
        let mut middles: Vec<&str> = Vec::new();
        let mut start = 0;
        for (i, node) in body.iter().enumerate() {
            if let NodeKind::Middle { delim } = &node.kind {
                if let Some(chunk) = body.get(start..i) {
                    segments.push(self.list(chunk, d));
                }
                middles.push(delim);
                start = i + 1;
            }
        }
        if let Some(chunk) = body.get(start..) {
            segments.push(self.list(chunk, d));
        }
        let live = || segments.iter().filter(|s| !s.is_empty());
        let above = live().map(|s| s.base).max().unwrap_or(0);
        let below = live().map(Block::below).max().unwrap_or(0);
        let mut parts = vec![self.delim(left, above, below)];
        let mut middles = middles.into_iter();
        for segment in segments {
            parts.push(segment);
            if let Some(m) = middles.next() {
                parts.push(self.delim(m, above, below));
            }
        }
        parts.push(self.delim(right, above, below));
        Block::hcat(parts)
    }

    fn accent(&self, label: &str, base: &Node<'_>, d: bool) -> Block {
        let block = self.node(base, d);
        let Some(mark) = accent_mark(label, self.charset) else {
            return block;
        };
        if too_big(1, block.width) {
            return Block::default();
        }
        let mut row = vec![' '; block.width];
        let at = block.width.saturating_sub(1) / 2;
        // An arrow accent is a line the width of the base, with the head or heads at its ends.
        if !self.rich() && matches!(mark, "->" | "<-" | "<->") {
            row.fill(self.hbar());
            if mark.ends_with('>')
                && let Some(c) = row.last_mut()
            {
                *c = '>';
            }
            if mark.starts_with('<')
                && let Some(c) = row.first_mut()
            {
                *c = '<';
            }
        } else {
            for (k, c) in mark.chars().enumerate() {
                if let Some(cell) = row.get_mut(at + k) {
                    *cell = c;
                }
            }
        }
        let mut top = Block {
            rows: vec![row],
            base: 0,
            width: block.width,
        };
        if top.width == 0 {
            top = Block::default();
        }
        let base = block.base + usize::from(!top.is_empty());
        let mut out = Block::stack(vec![top, block], 1, Align::Left);
        out.base = base;
        out
    }

    fn accent_under(&self, label: &str, base: &Node<'_>, d: bool) -> Block {
        let block = self.node(base, d);
        let w = block.width.max(1);
        if too_big(1, w) {
            return Block::default();
        }
        let mut line = vec![self.hbar(); w];
        let (left, right) = if self.rich() {
            ('\u{2190}', '\u{2192}')
        } else {
            ('<', '>')
        };
        if label.contains("rightarrow") {
            if let Some(last) = line.last_mut() {
                *last = right;
            }
        } else if label.contains("leftarrow")
            && let Some(first) = line.first_mut()
        {
            *first = left;
        }
        let row = Block {
            rows: vec![line],
            base: 0,
            width: w,
        };
        Block::stack(vec![block, row], 0, Align::Left)
    }

    fn xarrow(&self, label: &str, body: &Node<'_>, below: Option<&Node<'_>>) -> Block {
        let over = self.node(body, false);
        let under = below.map(|b| self.node(b, false)).unwrap_or_default();
        let n = over.width.max(under.width) + 2;
        if too_big(1, n) {
            return Block::default();
        }
        let double = label.contains("Rightarrow")
            || label.contains("Leftarrow")
            || label.contains("Leftrightarrow")
            || label.contains("longequal");
        let line = match (double, self.charset) {
            (true, Charset::Ascii) => '=',
            (true, _) => '\u{2550}',
            _ => self.hbar(),
        };
        let mut cells = vec![line; n];
        let has_right = label.contains("ightarrow") || label.contains("ightleft");
        let has_left = label.contains("eftarrow") || label.contains("leftright");
        let (lh, rh) = match (self.rich(), double) {
            (true, true) => ('\u{21d0}', '\u{21d2}'),
            (true, false) => ('\u{2190}', '\u{2192}'),
            (false, _) => ('<', '>'),
        };
        if has_right && let Some(c) = cells.last_mut() {
            *c = rh;
        }
        if has_left && let Some(c) = cells.first_mut() {
            *c = lh;
        }
        let arrow = Block {
            rows: vec![cells],
            base: 0,
            width: n,
        };
        let at = over.height();
        Block::stack(vec![over, arrow, under], at, Align::Center)
    }

    fn array(&self, array: &Array<'_>, d: bool) -> Block {
        let cells: Vec<Vec<Block>> = array
            .body
            .iter()
            .map(|row| row.iter().map(|c| self.node(c, d)).collect())
            .collect();
        let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
        let widths: Vec<usize> = (0..columns)
            .map(|j| {
                cells
                    .iter()
                    .filter_map(|row| row.get(j))
                    .map(|c| c.width)
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        // The column specs split into alignments and the rules between the columns.
        let specs = array.cols.as_deref().unwrap_or(&[]);
        let mut aligns: Vec<(Align, Option<f64>, Option<f64>)> = Vec::new();
        let mut rules: Vec<bool> = vec![false; columns + 1];
        for spec in specs {
            match spec {
                AlignSpec::Align {
                    align,
                    pregap,
                    postgap,
                } => aligns.push((
                    match align {
                        'l' => Align::Left,
                        'r' => Align::Right,
                        _ => Align::Center,
                    },
                    *pregap,
                    *postgap,
                )),
                AlignSpec::Separator(_) => {
                    if let Some(r) = rules.get_mut(aligns.len()) {
                        *r = true;
                    }
                }
            }
        }
        let tall = cells.iter().flatten().any(|c| c.height() > 1);
        let spacing = |j: usize| -> usize {
            let post = aligns.get(j).and_then(|a| a.2);
            let pre = aligns.get(j + 1).and_then(|a| a.1);
            let rule = usize::from(rules.get(j + 1).copied().unwrap_or(false));
            if post.is_none() && pre.is_none() {
                2 + rule
            } else {
                ((post.unwrap_or(0.0) + pre.unwrap_or(0.0)) * 2.0)
                    .round()
                    .max(0.0) as usize
                    + rule
            }
        };
        // A rule at the left or right edge takes a cell and a space on that side.
        let edge = |at: usize| {
            if columns > 0 && rules.get(at).copied().unwrap_or(false) {
                2
            } else {
                0
            }
        };
        let (lead, trail) = (edge(0), edge(columns));
        let total: usize = lead
            + widths.iter().sum::<usize>()
            + (0..columns.saturating_sub(1)).map(&spacing).sum::<usize>()
            + trail;
        let ruled = rules.iter().any(|r| *r);
        let mut rows: Vec<Block> = Vec::new();
        let mut table_width = 0;
        let hline = |at: usize| {
            array
                .hlines_before_row
                .get(at)
                .is_some_and(|h| !h.is_empty())
        };
        for (i, row) in cells.into_iter().enumerate() {
            let mut parts: Vec<Block> = vec![blank(lead)];
            let short = row.len();
            for (j, cell) in row.into_iter().enumerate() {
                let align = aligns.get(j).map_or(Align::Center, |a| a.0);
                let w = widths.get(j).copied().unwrap_or(0);
                if j > 0 {
                    parts.push(Block::text(&" ".repeat(spacing(j - 1))));
                }
                parts.push(cell.padded(w, align));
            }
            let mut block = Block::hcat(parts);
            if ruled {
                // A short row runs to the table's width, so the rules past its cells are drawn,
                // and an empty one is a blank row for them.
                let mut rest = vec![block];
                for j in short..columns {
                    if j > 0 {
                        rest.push(blank(spacing(j - 1)));
                    }
                    rest.push(blank(widths.get(j).copied().unwrap_or(0)));
                }
                rest.push(blank(trail));
                block = Block::hcat(rest);
                if block.is_empty() {
                    block = Block::filled(' ', block.width, 1, 0);
                }
                block = with_rules(block, &widths, &rules, &spacing, lead, self.vbar());
            }
            table_width = table_width.max(block.width);
            if i > 0 && tall {
                rows.push(Block {
                    rows: vec![Vec::new()],
                    base: 0,
                    width: 0,
                });
            }
            if hline(i) {
                rows.push(Block::filled(self.hbar(), total, 1, 0));
            }
            rows.push(block);
        }
        if hline(array.body.len()) {
            rows.push(Block::filled(self.hbar(), total, 1, 0));
        }
        let mut table = Block::stack(rows, 0, Align::Left);
        // A table sits on the middle row.
        table.base = table.height() / 2;
        table.width = table.width.max(table_width);
        table
    }
}

/// An empty block of a width, which `Block::hcat` fills with spaces.
fn blank(width: usize) -> Block {
    Block {
        width,
        ..Block::default()
    }
}

/// Vertical rules of one row, drawn the height of the row: `rules[0]` in the first of the `lead`
/// cells before the first column, `rules[j]` between columns `j - 1` and `j`, and the rule after
/// the last column in the second cell after it.
fn with_rules(
    mut row: Block,
    widths: &[usize],
    rules: &[bool],
    spacing: &dyn Fn(usize) -> usize,
    lead: usize,
    rule: char,
) -> Block {
    let mut put = |at: usize| {
        for cells in &mut row.rows {
            if let Some(c) = cells.get_mut(at) {
                *c = rule;
            }
        }
    };
    if lead > 0 && rules.first().copied().unwrap_or(false) {
        put(0);
    }
    let last = widths.len().saturating_sub(1);
    let mut x = lead;
    for (j, w) in widths.iter().enumerate() {
        let gap = spacing(j);
        if rules.get(j + 1).copied().unwrap_or(false) {
            put(if j == last {
                x + w + 1
            } else {
                x + w + gap / 2
            });
        }
        x += w + gap;
    }
    row
}

/// Whether a node's scripts go above and below it, as layout's `op` decides.
fn stacked(base: &Node<'_>, display: bool) -> bool {
    match &base.kind {
        NodeKind::Op {
            limits,
            always_handle_supsub,
            ..
        } => *limits && (display || *always_handle_supsub),
        // `\operatornamewithlimits` has no limits of its own; it stacks in display style.
        NodeKind::OperatorName {
            limits,
            always_handle_supsub,
            ..
        } => *always_handle_supsub && (display || *limits),
        NodeKind::HorizBrace { .. } | NodeKind::XArrow { .. } => true,
        _ => false,
    }
}

/// A script as a block: Unicode characters if there are some for all of it (with `UnicodeMath`),
/// else the `^` or `_` form, in parentheses if it is more than a character.
fn script(block: Block, sup: bool, charset: Charset) -> (Block, bool) {
    if block.is_empty() {
        return (block, true);
    }
    let rich = charset == Charset::UnicodeMath;
    // A prime is the script itself, written `'` with the other sets.
    let primes: &[char] = if rich {
        &['\u{2032}', '\u{2033}', '\u{2034}']
    } else {
        &['\'']
    };
    if sup
        && let Some(row) = block.one_row()
        && row.chars().all(|c| primes.contains(&c))
    {
        return (block, true);
    }
    if rich && let Some(s) = script_string(&block, sup) {
        return (Block::text(&s), true);
    }
    let marker = Block::text(if sup { "^" } else { "_" });
    if block.width <= 1 && block.height() == 1 {
        return (Block::hcat(vec![marker, block]), false);
    }
    (
        Block::hcat(vec![marker, Block::text("("), block, Block::text(")")]),
        false,
    )
}

/// The one row of a block in super- or subscript characters, if there is one row and each
/// character has such a form.
fn script_string(block: &Block, sup: bool) -> Option<String> {
    let row = block.one_row()?;
    row.chars()
        .map(|c| if sup { sup_char(c) } else { sub_char(c) })
        .collect()
}

fn sup_char(c: char) -> Option<char> {
    Some(match c {
        '0' => '\u{2070}',
        '1' => '\u{b9}',
        '2' => '\u{b2}',
        '3' => '\u{b3}',
        '4'..='9' => char::from_u32(0x2070 + (c as u32 - '0' as u32))?,
        '+' => '\u{207a}',
        '-' | '\u{2212}' => '\u{207b}',
        '=' => '\u{207c}',
        '(' => '\u{207d}',
        ')' => '\u{207e}',
        'a' => '\u{1d43}',
        'b' => '\u{1d47}',
        'c' => '\u{1d9c}',
        'd' => '\u{1d48}',
        'e' => '\u{1d49}',
        'f' => '\u{1da0}',
        'g' => '\u{1d4d}',
        'h' => '\u{2b0}',
        'i' => '\u{2071}',
        'j' => '\u{2b2}',
        'k' => '\u{1d4f}',
        'l' => '\u{2e1}',
        'm' => '\u{1d50}',
        'n' => '\u{207f}',
        'o' => '\u{1d52}',
        'p' => '\u{1d56}',
        'r' => '\u{2b3}',
        's' => '\u{2e2}',
        't' => '\u{1d57}',
        'u' => '\u{1d58}',
        'v' => '\u{1d5b}',
        'w' => '\u{2b7}',
        'x' => '\u{2e3}',
        'y' => '\u{2b8}',
        'z' => '\u{1dbb}',
        'A' => '\u{1d2c}',
        'B' => '\u{1d2e}',
        'D' => '\u{1d30}',
        'E' => '\u{1d31}',
        'G' => '\u{1d33}',
        'H' => '\u{1d34}',
        'I' => '\u{1d35}',
        'J' => '\u{1d36}',
        'K' => '\u{1d37}',
        'L' => '\u{1d38}',
        'M' => '\u{1d39}',
        'N' => '\u{1d3a}',
        'O' => '\u{1d3c}',
        'P' => '\u{1d3e}',
        'R' => '\u{1d3f}',
        'T' => '\u{1d40}',
        'U' => '\u{1d41}',
        'V' => '\u{2c7d}',
        'W' => '\u{1d42}',
        '\u{3b2}' => '\u{1d5d}',
        '\u{3b3}' => '\u{1d5e}',
        '\u{3b4}' => '\u{1d5f}',
        '\u{3b8}' => '\u{1dbf}',
        '\u{3c6}' => '\u{1d60}',
        '\u{3c7}' => '\u{1d61}',
        _ => return None,
    })
}

fn sub_char(c: char) -> Option<char> {
    Some(match c {
        '0'..='9' => char::from_u32(0x2080 + (c as u32 - '0' as u32))?,
        '+' => '\u{208a}',
        '-' | '\u{2212}' => '\u{208b}',
        '=' => '\u{208c}',
        '(' => '\u{208d}',
        ')' => '\u{208e}',
        'a' => '\u{2090}',
        'e' => '\u{2091}',
        'h' => '\u{2095}',
        'i' => '\u{1d62}',
        'j' => '\u{2c7c}',
        'k' => '\u{2096}',
        'l' => '\u{2097}',
        'm' => '\u{2098}',
        'n' => '\u{2099}',
        'o' => '\u{2092}',
        'p' => '\u{209a}',
        'r' => '\u{1d63}',
        's' => '\u{209b}',
        't' => '\u{209c}',
        'u' => '\u{1d64}',
        'v' => '\u{1d65}',
        'x' => '\u{2093}',
        '\u{3b2}' => '\u{1d66}',
        '\u{3b3}' => '\u{1d67}',
        '\u{3c1}' => '\u{1d68}',
        '\u{3c6}' => '\u{1d69}',
        '\u{3c7}' => '\u{1d6a}',
        _ => return None,
    })
}

/// Spaces of any width as a plain space.
fn plain_space(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{a0}' | '\u{2002}'..='\u{200a}' | '\u{202f}' | '\u{205f}' => ' ',
            c => c,
        })
        .collect()
}

fn double_struck(c: char) -> char {
    match c {
        'C' => '\u{2102}',
        'H' => '\u{210d}',
        'N' => '\u{2115}',
        'P' => '\u{2119}',
        'Q' => '\u{211a}',
        'R' => '\u{211d}',
        'Z' => '\u{2124}',
        'A'..='Z' => char::from_u32(0x1d538 + (c as u32 - 'A' as u32)).unwrap_or(c),
        'a'..='z' => char::from_u32(0x1d552 + (c as u32 - 'a' as u32)).unwrap_or(c),
        '0'..='9' => char::from_u32(0x1d7d8 + (c as u32 - '0' as u32)).unwrap_or(c),
        c => c,
    }
}

/// The mark an accent shows over its base, from the command.
fn accent_mark(label: &str, charset: Charset) -> Option<&'static str> {
    if charset != Charset::UnicodeMath {
        return Some(match label.strip_prefix('\\').unwrap_or(label) {
            "hat" | "widehat" | "^" => "^",
            "tilde" | "widetilde" | "utilde" | "~" => "~",
            "bar" | "=" | "overline" => "_",
            "acute" | "'" => "'",
            "grave" | "`" => "`",
            "dot" | "." => ".",
            "ddot" | "\"" => "..",
            "breve" | "u" => "u",
            "check" | "v" => "v",
            "mathring" | "r" => "o",
            "H" => "\"",
            "vec" | "overrightarrow" | "Overrightarrow" => "->",
            "overleftarrow" => "<-",
            "overleftrightarrow" => "<->",
            _ => return None,
        });
    }
    Some(match label.strip_prefix('\\').unwrap_or(label) {
        "hat" | "widehat" | "^" => "^",
        "tilde" | "widetilde" | "utilde" | "~" => "~",
        "bar" | "=" | "overline" => "\u{af}",
        "acute" | "'" => "\u{b4}",
        "grave" | "`" => "`",
        "dot" | "." => ".",
        "ddot" | "\"" => "\u{a8}",
        "breve" | "u" => "\u{2d8}",
        "check" | "v" => "\u{2c7}",
        "mathring" | "r" => "\u{2da}",
        "H" => "\u{2dd}",
        "vec" | "overrightarrow" | "Overrightarrow" => "\u{2192}",
        "overleftarrow" => "\u{2190}",
        "overleftrightarrow" => "\u{2194}",
        _ => return None,
    })
}

/// The row of a bracket or brace over or under a base `width` wide.
fn bracket_line(width: usize, over: bool, brace: bool, charset: Charset) -> Block {
    let (left, mid, right) = match (over, brace, charset == Charset::Ascii) {
        (true, true, false) => ('\u{256d}', '\u{2534}', '\u{256e}'),
        (false, true, false) => ('\u{2570}', '\u{252c}', '\u{256f}'),
        (true, false, false) => ('\u{250c}', '\u{2500}', '\u{2510}'),
        (false, false, false) => ('\u{2514}', '\u{2500}', '\u{2518}'),
        (true, true, true) => ('/', '^', '\\'),
        (false, true, true) => ('\\', 'v', '/'),
        (true, false, true) => ('.', '-', '.'),
        (false, false, true) => ('\'', '-', '\''),
    };
    if too_big(1, width) {
        return Block::default();
    }
    let rule = if charset == Charset::Ascii {
        '-'
    } else {
        '\u{2500}'
    };
    let mut cells = vec![rule; width.max(1)];
    if width >= 2 {
        if let Some(c) = cells.first_mut() {
            *c = left;
        }
        if let Some(c) = cells.last_mut() {
            *c = right;
        }
        if brace && width >= 3 {
            let at = width / 2;
            if let Some(c) = cells.get_mut(at) {
                *c = mid;
            }
        }
    }
    Block {
        width: cells.len(),
        rows: vec![cells],
        base: 0,
    }
}

/// A frame around a block.
fn boxed(body: Block, charset: Charset) -> Block {
    let w = body.width;
    if too_big(body.height() + 2, w + 2) {
        return Block::default();
    }
    // Corners, then the horizontal and vertical lines.
    let (tl, tr, bl, br, h, v) = if charset == Charset::Ascii {
        ('+', '+', '+', '+', '-', '|')
    } else {
        (
            '\u{250c}', '\u{2510}', '\u{2514}', '\u{2518}', '\u{2500}', '\u{2502}',
        )
    };
    let mut rows = Vec::with_capacity(body.height() + 2);
    let mut top = vec![tl];
    top.extend(std::iter::repeat_n(h, w));
    top.push(tr);
    rows.push(top);
    for cells in &body.rows {
        let mut row = vec![v];
        row.extend(cells);
        row.push(v);
        rows.push(row);
    }
    let mut bottom = vec![bl];
    bottom.extend(std::iter::repeat_n(h, w));
    bottom.push(br);
    rows.push(bottom);
    Block {
        rows,
        base: body.base + 1,
        width: w + 2,
    }
}

/// Which row of a tall delimiter.
#[derive(Clone, Copy)]
enum Piece {
    Whole,
    Top,
    Middle,
    Bottom,
    Extender,
}

/// The character of one row of a delimiter `c`, of the left side or the right.
fn delim_char(c: char, at: Piece) -> char {
    use Piece::*;
    match (c, at) {
        (_, Whole) => c,
        ('(', Top) => '\u{239b}',
        ('(', Extender | Middle) => '\u{239c}',
        ('(', Bottom) => '\u{239d}',
        (')', Top) => '\u{239e}',
        (')', Extender | Middle) => '\u{239f}',
        (')', Bottom) => '\u{23a0}',
        ('[' | '\u{2308}', Top) => '\u{23a1}',
        ('[' | '\u{2308}' | '\u{230a}', Extender | Middle) | ('\u{230a}', Top) => '\u{23a2}',
        ('[' | '\u{230a}', Bottom) => '\u{23a3}',
        ('\u{2308}', Bottom) => '\u{23a2}',
        (']' | '\u{2309}', Top) => '\u{23a4}',
        (']' | '\u{2309}' | '\u{230b}', Extender | Middle) | ('\u{230b}', Top) => '\u{23a5}',
        (']' | '\u{230b}', Bottom) => '\u{23a6}',
        ('\u{2309}', Bottom) => '\u{23a5}',
        ('{', Top) => '\u{23a7}',
        ('{', Middle) => '\u{23a8}',
        ('{', Extender) => '\u{23aa}',
        ('{', Bottom) => '\u{23a9}',
        ('}', Top) => '\u{23ab}',
        ('}', Middle) => '\u{23ac}',
        ('}', Extender) => '\u{23aa}',
        ('}', Bottom) => '\u{23ad}',
        ('\u{27e8}', Top) => '\u{2571}',
        ('\u{27e8}', Bottom) => '\u{2572}',
        ('\u{27e9}', Top) => '\u{2572}',
        ('\u{27e9}', Bottom) => '\u{2571}',
        ('\u{27e8}' | '\u{27e9}', _) => '\u{2502}',
        ('|' | '\u{2223}', _) => '\u{2502}',
        ('\u{2225}' | '\u{2016}', _) => '\u{2551}',
        _ => c,
    }
}

/// The character of row `r` of `height` of a tall delimiter `c` with `Unicode` or `Ascii`: box
/// drawing or ASCII pieces, so a table's brackets are in the set. A delimiter with no pieces is
/// its own character if the set has it, else `|`.
fn plain_delim_char(c: char, at: Piece, r: usize, height: usize, charset: Charset) -> char {
    use Piece::*;
    let ascii = charset == Charset::Ascii;
    let upper = r < height / 2 || (height % 2 == 1 && r == height / 2);
    // (Unicode, Ascii) for each piece; the row is on the top, bottom, middle, or between.
    let pick = |top: (char, char), mid: (char, char), ext: (char, char), bottom: (char, char)| {
        let (u, a) = match at {
            Top => top,
            Bottom => bottom,
            Middle => mid,
            _ => ext,
        };
        if ascii { a } else { u }
    };
    match c {
        '(' => pick(
            ('\u{256d}', '/'),
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
            ('\u{2570}', '\\'),
        ),
        ')' => pick(
            ('\u{256e}', '\\'),
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
            ('\u{256f}', '/'),
        ),
        '[' => pick(
            ('\u{250c}', '['),
            ('\u{2502}', '['),
            ('\u{2502}', '['),
            ('\u{2514}', '['),
        ),
        ']' => pick(
            ('\u{2510}', ']'),
            ('\u{2502}', ']'),
            ('\u{2502}', ']'),
            ('\u{2518}', ']'),
        ),
        '{' => pick(
            ('\u{256d}', '/'),
            ('\u{2524}', '<'),
            ('\u{2502}', '|'),
            ('\u{2570}', '\\'),
        ),
        '}' => pick(
            ('\u{256e}', '\\'),
            ('\u{251c}', '>'),
            ('\u{2502}', '|'),
            ('\u{256f}', '/'),
        ),
        '\u{2308}' => pick(
            ('\u{250c}', '['),
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
        ),
        '\u{2309}' => pick(
            ('\u{2510}', ']'),
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
        ),
        '\u{230a}' => pick(
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
            ('\u{2514}', '['),
        ),
        '\u{230b}' => pick(
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
            ('\u{2502}', '|'),
            ('\u{2518}', ']'),
        ),
        '\u{27e8}' | '<' => {
            if height % 2 == 1 && r == height / 2 {
                '<'
            } else if upper {
                '/'
            } else {
                '\\'
            }
        }
        '\u{27e9}' | '>' => {
            if height % 2 == 1 && r == height / 2 {
                '>'
            } else if upper {
                '\\'
            } else {
                '/'
            }
        }
        '\u{2225}' | '\u{2016}' if !ascii => '\u{2551}',
        '\u{2223}' | '\u{2225}' | '\u{2016}' | '|' => {
            if ascii {
                '|'
            } else {
                '\u{2502}'
            }
        }
        other => glyphs::fold(other, charset)
            .and_then(|s| s.chars().next())
            .unwrap_or('|'),
    }
}

/// The length of a measurement in em, as layout measures it at the normal size (absolute units
/// by TeX's table, `ex` by the x-height, `mu` as 1/18 em). A unit layout rejects is 0.
fn em_of(m: &Measurement) -> f64 {
    Options::new(false).length(m, 0..0).map_or(0.0, |em| em.0)
}

/// The length of a measurement in cells (two to the em).
fn cells(m: &Measurement) -> usize {
    let n = em_of(m) * 2.0;
    // A thin space is one cell, not none.
    let n = if n > 0.25 && n < 1.0 { 1.0 } else { n.round() };
    if n.is_finite() && n > 0.0 {
        (n as usize).min(40)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The cases below pin `UnicodeMath`, the richest set; `glyphs::tests` covers the others.
    fn ascii_formula(source: &str, style: MathStyle) -> Result<String, MathError> {
        super::ascii_formula(source, style, Charset::UnicodeMath)
    }

    fn ascii_formula_rows(
        source: &str,
        style: MathStyle,
    ) -> Result<(Vec<String>, usize), MathError> {
        super::ascii_formula_rows(source, style, Charset::UnicodeMath)
    }

    fn text(src: &str) -> String {
        ascii_formula(src, MathStyle::Text).unwrap_or_else(|e| format!("error: {e}"))
    }

    /// Source, whether it is set as a display, and the expected rows.
    const CASES: &[(&str, bool, &str)] = &[
        (r"\frac{1}{2}", false, " 1\n---\n 2"),
        (r"\frac{a+b}{c}", false, " a + b\n-------\n   c"),
        (
            r"\frac{1}{1+\frac{1}{x}}",
            false,
            "    1\n---------\n      1\n 1 + ---\n      x",
        ),
        (
            r"x=\frac{-b}{2a}",
            false,
            "     \u{2212}b\nx = ----\n     2a",
        ),
        (
            r"\binom{n}{k}",
            false,
            "\u{239b}n\u{239e}\n\u{239d}k\u{23a0}",
        ),
        (
            r"\frac{\frac{a}{b}}{\frac{c}{d}}",
            false,
            "  a\n ---\n  b\n-----\n  c\n ---\n  d",
        ),
        ("x^2", false, "x\u{b2}"),
        ("x_i", false, "x\u{1d62}"),
        ("x_i^2", false, "x\u{1d62}\u{b2}"),
        ("a_{n+1}", false, "a\u{2099}\u{208a}\u{2081}"),
        ("x^{a+b}", false, "x\u{1d43}\u{207a}\u{1d47}"),
        ("x^q", false, "x^q"),
        ("x_{ab}^{qr}", false, "x_(ab)^(qr)"),
        ("e^{-x^2}", false, "e^(\u{2212}x\u{b2})"),
        ("f'(x)", false, "f\u{2032}(x)"),
        (r"x^{\frac{1}{2}}", false, "    1\nx^(---)\n    2"),
        (r"\sqrt{x}", false, " \u{af}\n\u{221a}x"),
        (
            r"\sqrt{x+1}",
            false,
            " \u{af}\u{af}\u{af}\u{af}\u{af}\n\u{221a}x + 1",
        ),
        (r"\sqrt[3]{x}", false, "  \u{af}\n\u{b3}\u{221a}x"),
        (
            r"\sqrt{\frac{a}{b}}",
            false,
            " \u{af}\u{af}\u{af}\n  a\n\u{221a}---\n  b",
        ),
        (
            r"\sum_{i=0}^{n} i",
            false,
            "\u{2211}\u{1d62}\u{208c}\u{2080}\u{207f} i",
        ),
        (r"\sum_{i=0}^{n} i", true, "  n\n  \u{2211}   i\ni = 0"),
        (r"\int_0^1 x\,dx", false, "\u{222b}\u{2080}\u{b9} x dx"),
        (r"\int_0^1 x\,dx", true, "\u{222b}\u{2080}\u{b9} x dx"),
        (r"\lim_{x\to 0} f(x)", true, " lim  f(x)\nx \u{2192} 0"),
        (r"\prod_{k=1}^{n} k", true, "  n\n  \u{220f}   k\nk = 1"),
        (
            r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
            false,
            "\u{239b}a  b\u{239e}\n\u{239d}c  d\u{23a0}",
        ),
        (
            r"\begin{bmatrix} 1 & 0 & 0 \\ 0 & 1 & 0 \\ 0 & 0 & 1 \end{bmatrix}",
            false,
            "\u{23a1}1  0  0\u{23a4}\n\u{23a2}0  1  0\u{23a5}\n\u{23a3}0  0  1\u{23a6}",
        ),
        (
            r"\begin{vmatrix} a & b \\ c & d \end{vmatrix}",
            false,
            "\u{2502}a  b\u{2502}\n\u{2502}c  d\u{2502}",
        ),
        (
            r"\begin{matrix} x & yy \\ zzz & w \end{matrix}",
            false,
            " x   yy\nzzz  w",
        ),
        (
            r"\begin{cases} x & x > 0 \\ -x & x \le 0 \end{cases}",
            false,
            "\u{23a7}x   x > 0\n\u{23a9}\u{2212}x  x \u{2264} 0",
        ),
        (
            r"\begin{aligned} a &= b + c \\ d &= e \end{aligned}",
            false,
            "a = b + c\nd = e",
        ),
        (r"\hat{x}", false, "^\nx"),
        (r"\vec{v} + \bar{y}", false, "\u{2192}   \u{af}\nv + y"),
        (r"\overline{ab}", false, "\u{af}\u{af}\nab"),
        (r"\underline{ab}", false, "ab\n__"),
        (r"\text{if } x > 0", false, "if x > 0"),
        (r"x \text{ and } y", false, "x and y"),
        (r"\mathbb{R}^n", false, "\u{211d}\u{207f}"),
        (
            r"\left( \frac{a}{b} \right)",
            false,
            "\u{239b} a \u{239e}\n\u{239c}---\u{239f}\n\u{239d} b \u{23a0}",
        ),
        (
            r"\left[ \frac{a}{b} \right]",
            false,
            "\u{23a1} a \u{23a4}\n\u{23a2}---\u{23a5}\n\u{23a3} b \u{23a6}",
        ),
        (
            r"\left\{ \frac{a}{b} \middle| c \right.",
            false,
            "\u{23a7} a \u{2502}\n\u{23a8}---\u{2502}c\n\u{23a9} b \u{2502}",
        ),
        (
            r"\alpha + \beta \cdot \gamma \times \delta",
            false,
            "\u{3b1} + \u{3b2} \u{22c5} \u{3b3} \u{d7} \u{3b4}",
        ),
        (
            r"a \neq b \Rightarrow c \approx d",
            false,
            "a \u{2260} b \u{21d2} c \u{2248} d",
        ),
        (r"\sin x + \cos(2y)", false, "sin x + cos(2y)"),
        (r"\operatorname{rank} A", false, "rank A"),
        (
            r"\boxed{x}",
            false,
            "\u{250c}\u{2500}\u{2510}\n\u{2502}x\u{2502}\n\u{2514}\u{2500}\u{2518}",
        ),
        (r"a \\ b", false, "a\nb"),
        (r"a \notin B", false, "a \u{2209} B"),
        (r"a \not< b", false, "a \u{226e} b"),
        (
            r"\begin{array}{c|c} a & b \\ \hline c & d \end{array}",
            false,
            "a \u{2502} b\n\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\nc \u{2502} d",
        ),
        (
            r"\left\langle \frac{a}{b} \right\rangle",
            false,
            "\u{2571} a \u{2572}\n\u{2502}---\u{2502}\n\u{2572} b \u{2571}",
        ),
        (r"\mathrm{d}x \; \mathbf{v}", false, "dx v"),
        (
            r"\frac{\sqrt{x}}{2}^2",
            false,
            "  \u{af}\n \u{221a}x\n----\u{b2}\n 2",
        ),
        (
            r"\overbrace{a+b}^{n}",
            false,
            "  n\n\u{256d}\u{2500}\u{2534}\u{2500}\u{256e}\na + b",
        ),
        (
            r"\xrightarrow{f} B",
            false,
            " f\n\u{2500}\u{2500}\u{2192} B",
        ),
        (r"e^{i\pi} + 1 = 0", false, "e^(i\u{3c0}) + 1 = 0"),
        (
            r"\frac{1}{2} + \frac{3}{4}",
            false,
            " 1     3\n--- + ---\n 2     4",
        ),
        (
            r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}",
            true,
            "           \u{af}\u{af}\u{af}\u{af}\u{af}\u{af}\u{af}\u{af}\n     \u{2212}b \u{b1} \u{221a}b\u{b2} \u{2212} 4ac\nx = ----------------\n           2a",
        ),
    ];

    #[test]
    fn snapshots() {
        let mut bad = String::new();
        for (src, is_display, expected) in CASES {
            let style = if *is_display {
                MathStyle::Display
            } else {
                MathStyle::Text
            };
            let got = ascii_formula(src, style).unwrap_or_else(|e| format!("error: {e}"));
            if got != *expected {
                bad.push_str(&format!("{src} (display {is_display})\n{got}\n===\n"));
            }
        }
        assert!(bad.is_empty(), "\n{bad}");
    }

    #[test]
    fn a_negated_wide_character_keeps_its_cells() {
        let src = "a \\not\\text{\u{5b57}} b";
        let draw = |charset| super::ascii_formula(src, MathStyle::Text, charset).unwrap();
        assert_eq!(draw(Charset::Unicode), "a/\u{5b57}b");
        assert_eq!(draw(Charset::UnicodeMath), "a/\u{5b57}b");
        // ASCII maps the character to one `?` as it is built, which reads as a relation.
        assert_eq!(draw(Charset::Ascii), "a!?b");
    }

    #[test]
    fn absolute_units_are_measured_as_layout_does() {
        // 1in is 72.27pt, 7.227em: 14 cells at two to the em.
        let wide = format!("a{}b", " ".repeat(14));
        assert_eq!(text(r"a\kern1in b"), wide);
        assert_eq!(text(r"a\kern72.27pt b"), wide);
        // 2cm is 5.69em.
        assert_eq!(text(r"a\hspace{2cm}b"), format!("a{}b", " ".repeat(11)));
        assert_eq!(text(r"a\kern2em b"), format!("a{}b", " ".repeat(4)));
    }

    #[test]
    fn array_rules_at_the_edges_and_on_short_rows() {
        assert_eq!(
            text(r"\begin{array}{|c|c|} a & bbbb \\ cccc & d \\ e \end{array}"),
            "\u{2502}  a   \u{2502} bbbb \u{2502}\n\u{2502} cccc \u{2502}  d   \u{2502}\n\u{2502}  e   \u{2502}      \u{2502}"
        );
        // An `\hline` spans the edge rules too.
        assert_eq!(
            text(r"\begin{array}{|c} a \\ \hline b \end{array}"),
            "\u{2502} a\n\u{2500}\u{2500}\u{2500}\n\u{2502} b"
        );
    }

    #[test]
    fn a_bad_formula_is_an_error_and_an_empty_one_is_empty() {
        assert!(ascii_formula(r"\frac{1}", MathStyle::Text).is_err());
        assert!(ascii_formula(r"\nosuchcommand", MathStyle::Display).is_err());
        assert_eq!(text(""), "");
        assert_eq!(text("{}"), "");
    }

    #[test]
    fn nodes_without_a_drawing_do_not_panic() {
        for src in [
            r"\rule{1em}{2em}",
            r"\kern1em x \mskip3mu",
            r"\phantom{abc}x \vphantom{\frac12}",
            r"\smash{x}\mathllap{y}\raisebox{1em}{z}",
            r"\href{http://example.com}{x}",
            r"\color{red} x",
            r"\textcolor{red}{x}\colorbox{red}{y}\cancel{z}",
            r"\mathchoice{a}{b}{c}{d}",
            r"\verb|a b|",
            r"\underbrace{x}_{n}\overleftarrow{ab}\underrightarrow{c}",
            r"\xleftrightarrow[b]{a}",
            r"\tag{1} x",
            r"\begin{CD} A @>f>> B \\ @VVV @VVV \\ C @>>> D \end{CD}",
            r"\begin{array}{l|r:c} a & b & c \\ \hline d & e & f \end{array}",
            r"\sqrt[\frac12]{x}",
            r"\left. \frac12 \right|_0^1",
            r"\mathbb{abcXYZ019}\mathcal{A}",
            r"\sideset{_a}{_b}\sum",
            r"{}^{14}_{6}C",
        ] {
            for style in [MathStyle::Text, MathStyle::Display] {
                if let Ok(out) = ascii_formula(src, style) {
                    assert!(!out.contains('\r'), "{src}");
                }
            }
        }
    }

    #[test]
    fn rows_of_mixed_height_share_a_baseline() {
        // The relation sits on the fraction bar, and the tall scripts hang from it.
        assert_eq!(
            text(r"1 + \frac{a}{b} = \frac{c}{d}"),
            "     a     c\n1 + --- = ---\n     b     d"
        );
        assert_eq!(
            text(r"\sqrt{\frac{a}{b}} + y"),
            " \u{af}\u{af}\u{af}\n  a\n\u{221a}--- + y\n  b"
        );
    }

    #[test]
    fn plain_text_and_symbols() {
        assert_eq!(text("x"), "x");
        assert_eq!(text("a+b"), "a + b");
        assert_eq!(text("a=b"), "a = b");
        assert_eq!(text("-x"), "\u{2212}x");
        assert_eq!(text(r"\alpha+\beta"), "\u{3b1} + \u{3b2}");
        assert_eq!(text(r"a\leq b"), "a \u{2264} b");
        assert_eq!(text(r"\infty"), "\u{221e}");
        assert_eq!(text(r"x\in A"), "x \u{2208} A");
        assert_eq!(text("f(x,y)"), "f(x, y)");
        assert_eq!(text(r"a\,b\quad c"), "a b  c");
    }

    /// Each relation `\not` has a negated character for, and the fallbacks: a slash before any
    /// other single character or a wider body, and a tall body left as it is.
    #[test]
    fn not_takes_the_negated_character() {
        let cases: &[(&str, &str)] = &[
            (r"\not=", "\u{2260}"),
            (r"\not<", "\u{226e}"),
            (r"\not>", "\u{226f}"),
            (r"\not\in", "\u{2209}"),
            (r"\not\ni", "\u{220c}"),
            (r"\not\le", "\u{2270}"),
            (r"\not\ge", "\u{2271}"),
            (r"\not\subset", "\u{2284}"),
            (r"\not\supset", "\u{2285}"),
            (r"\not\subseteq", "\u{2288}"),
            (r"\not\supseteq", "\u{2289}"),
            (r"\not\equiv", "\u{2262}"),
            (r"\not\sim", "\u{2241}"),
            (r"\not\approx", "\u{2249}"),
            (r"\not\simeq", "\u{2244}"),
            (r"\not\cong", "\u{2247}"),
            (r"\not\to", "\u{219b}"),
            (r"\not\gets", "\u{219a}"),
            (r"\not\Rightarrow", "\u{21cf}"),
            (r"\not\Leftarrow", "\u{21cd}"),
            (r"\not\exists", "\u{2204}"),
            (r"\not\mid", "\u{2224}"),
            (r"\not\parallel", "\u{2226}"),
            (r"\not\prec", "\u{2280}"),
            (r"\not\succ", "\u{2281}"),
            (r"\not\alpha", "/\u{3b1}"),
            (r"\not{ab}", "/ab"),
            (r"\not\frac{a}{b}", " a\n---\n b"),
        ];
        let mut bad = String::new();
        for (src, want) in cases {
            let got = text(src);
            if got != *want {
                bad.push_str(&format!("{src}: {got:?} want {want:?}\n"));
            }
        }
        assert!(bad.is_empty(), "\n{bad}");
    }

    /// Nodes the main table does not reach: class commands, boxes, sizes, operators with a
    /// body, rules, character codes, kerns in other units, arrows and brackets of each kind,
    /// accents with no mark, tall delimiters, and right-aligned columns.
    #[test]
    fn more_snapshots() {
        let cases: &[(&str, bool, &str)] = &[
            (r"a\mathbin{x}b", false, "a x b"),
            (r"a\mathrel{x}b", false, "a x b"),
            (r"a\mathopen{x}b", false, "axb"),
            (r"a\mathclose{x}b", false, "axb"),
            (r"a\mathpunct{x}b", false, "ax b"),
            (r"a\mathinner{x}b", false, "axb"),
            (r"a\mathord{+}b", false, "a+b"),
            (
                r"\left/ \frac{a}{b} \right\backslash",
                false,
                "/ a \\\n/---\\\n/ b \\",
            ),
            (r"\large x", false, "x"),
            (r"\pmb{x}", false, "x"),
            (r"\hbox{ab}", false, "ab"),
            (r"\mathop{ab} x", false, "ab x"),
            (
                r"\rule{2em}{0.5em}",
                false,
                "\u{2500}\u{2500}\u{2500}\u{2500}",
            ),
            (r"\vcenter{x}", false, "x"),
            (r"\char`A", false, "A"),
            (r"\kern10pt x", false, "  x"),
            (r"x^{}", false, "x"),
            (r"\hat{}", false, ""),
            (r"\overgroup{x}", false, "x"),
            (r"\overleftarrow{x}", false, "\u{2190}\nx"),
            (r"\overleftrightarrow{x}", false, "\u{2194}\nx"),
            (r"\underleftarrow{ab}", false, "ab\n\u{2190}\u{2500}"),
            (r"\xRightarrow{f}", false, " f\n\u{2550}\u{2550}\u{21d2}"),
            (r"\xLeftarrow{f}", false, " f\n\u{21d0}\u{2550}\u{2550}"),
            (r"\overbracket{ab}", false, "\u{250c}\u{2510}\nab"),
            (
                r"\underbracket{abc}",
                false,
                "abc\n\u{2514}\u{2500}\u{2518}",
            ),
            (r"\overbrace{ab}", false, "\u{256d}\u{256e}\nab"),
            (r"\underbrace{x}", false, "x\n\u{2500}"),
            // As layout sets them: `\operatornamewithlimits` stacks its scripts in display
            // style only, and `\operatorname` never.
            (r"\operatornamewithlimits{arg}_{x} y", true, "arg y\n x"),
            (
                r"\operatornamewithlimits{arg}_{x} y",
                false,
                "arg\u{2093} y",
            ),
            (r"\operatorname{f}_{x} y", true, "f\u{2093} y"),
            (r"\operatorname{f}\limits_{x} y", false, "f\u{2093} y"),
            (r"\operatornamewithlimits{f}\limits_{x} y", false, "f y\nx"),
            (
                r"\left\lceil \frac{a}{b} \right\rceil",
                false,
                "\u{23a1} a \u{23a4}\n\u{23a2}---\u{23a5}\n\u{23a2} b \u{23a5}",
            ),
            (
                r"\left\lfloor \frac{a}{b} \right\rfloor",
                false,
                "\u{23a2} a \u{23a5}\n\u{23a2}---\u{23a5}\n\u{23a3} b \u{23a6}",
            ),
            (
                r"\left\| \frac{a}{b} \right\|",
                false,
                "\u{2551} a \u{2551}\n\u{2551}---\u{2551}\n\u{2551} b \u{2551}",
            ),
            (
                r"\left\{ \frac{\frac{a}{b}}{c} \right\}",
                false,
                "\u{23a7}  a  \u{23ab}\n\u{23aa} --- \u{23aa}\n\u{23a8}  b  \u{23ac}\n\u{23aa}-----\u{23aa}\n\u{23a9}  c  \u{23ad}",
            ),
            (r"\begin{array}{r} a \\ bb \end{array}", false, " a\nbb"),
            (
                r"\begin{array}{c} a \\ b \\ \hline \end{array}",
                false,
                "a\nb\n\u{2500}",
            ),
            (
                r"\mathbb{CHNPQZ}",
                false,
                "\u{2102}\u{210d}\u{2115}\u{2119}\u{211a}\u{2124}",
            ),
            (
                r"\mathbb{Aaz09+}",
                false,
                "\u{1d538}\u{1d552}\u{1d56b}\u{1d7d8}\u{1d7e1}+",
            ),
        ];
        let mut bad = String::new();
        for (src, is_display, want) in cases {
            let style = if *is_display {
                MathStyle::Display
            } else {
                MathStyle::Text
            };
            let got = ascii_formula(src, style).unwrap_or_else(|e| format!("error: {e}"));
            if got != *want {
                bad.push_str(&format!("{src} (display {is_display})\n{got}\n===\n"));
            }
        }
        assert!(bad.is_empty(), "\n{bad}");
    }

    /// Every character with a super- or subscript form has its own, and the forms of a few
    /// characters are the ones the renderer has always written.
    #[test]
    fn script_characters_are_distinct() {
        let sup_from = "0123456789+-=()abcdefghijklmnoprstuvwxyzABDEGHIJKLMNOPRTUVW\u{3b2}\u{3b3}\u{3b4}\u{3b8}\u{3c6}\u{3c7}";
        let sub_from = "0123456789+-=()aehijklmnoprstuvx\u{3b2}\u{3b3}\u{3c1}\u{3c6}\u{3c7}";
        for (from, map) in [
            (sup_from, sup_char as fn(char) -> Option<char>),
            (sub_from, sub_char as fn(char) -> Option<char>),
        ] {
            let mut seen = std::collections::BTreeMap::new();
            for c in from.chars() {
                let mapped = map(c).unwrap_or_else(|| panic!("no script form for {c:?}"));
                assert_ne!(mapped, c, "{c:?}");
                if let Some(other) = seen.insert(mapped, c) {
                    panic!("{c:?} and {other:?} both map to {mapped:?}");
                }
            }
        }
        // U+2212 MINUS SIGN reads as a hyphen-minus.
        assert_eq!(sup_char('\u{2212}'), sup_char('-'));
        assert_eq!(sub_char('\u{2212}'), sub_char('-'));
        // Letters with no form.
        for c in ['q', 'C', 'F', 'Q', 'S', 'X', 'Y', 'Z', '!'] {
            assert_eq!(sup_char(c), None, "{c:?}");
        }
        for c in ['b', 'c', 'd', 'f', 'g', 'q', 'w', 'y', 'z', 'A'] {
            assert_eq!(sub_char(c), None, "{c:?}");
        }
        assert_eq!(text("x^{nm}"), "x\u{207f}\u{1d50}");
        assert_eq!(text("x_{jv}"), "x\u{2c7c}\u{1d65}");
        assert_eq!(text(r"x^{\theta}"), "x\u{1dbf}");
    }

    #[test]
    fn double_struck_maps_letters_and_digits_only() {
        assert_eq!(double_struck('R'), '\u{211d}');
        assert_eq!(double_struck('B'), '\u{1d539}');
        assert_eq!(double_struck('b'), '\u{1d553}');
        assert_eq!(double_struck('9'), '\u{1d7e1}');
        assert_eq!(double_struck('\u{3b1}'), '\u{3b1}');
        assert_eq!(double_struck(' '), ' ');
    }

    /// A formula whose rows would pass `MAX_ASCII_CELLS` is an error, not a huge string, and the
    /// next formula on the thread is drawn as usual.
    #[test]
    fn a_formula_too_large_to_draw_is_an_error() {
        // A row of 6000 cells (a kern is at most 40) over 1000 short rows: the table is 6M cells,
        // in a box under the extent limit.
        let wide = |kerns: usize| {
            format!(
                r"\begin{{matrix}}{}{}\end{{matrix}}",
                r"\kern20em".repeat(kerns),
                r"\\x".repeat(1000)
            )
        };
        let e = ascii_formula(&wide(150), MathStyle::Text).unwrap_err();
        assert_eq!(e.message, "formula too large to draw as text");
        assert_eq!(e.span, 0..0);
        assert_eq!(text("x"), "x");
        // Narrower, the same formula draws.
        assert!(ascii_formula(&wide(5), MathStyle::Text).is_ok());
    }

    #[test]
    fn a_filled_block_past_the_cap_is_empty_and_flags_the_render() {
        reset_budget();
        let side = limits::MAX_ASCII_CELLS / 1000 + 1;
        let block = Block::filled('x', side, 1000, 0);
        assert!(block.is_empty());
        assert!(reset_budget());
        let block = Block::filled('x', 3, 2, 1);
        assert_eq!((block.height(), block.width, block.base), (2, 3, 1));
        assert!(!reset_budget());
    }

    /// The cap is on the whole render: blocks that each fit but together do not are an error, and
    /// once it is spent every builder returns an empty block.
    #[test]
    fn the_cell_budget_is_shared_by_all_blocks_of_a_render() {
        reset_budget();
        let half = limits::MAX_ASCII_CELLS / 2;
        assert!(!Block::filled('x', half, 1, 0).is_empty());
        assert!(!Block::filled('x', half, 1, 0).is_empty());
        assert!(Block::filled('x', 2, 1, 0).is_empty());
        assert!(Block::text("abc").is_empty());
        assert!(Block::hcat(vec![Block::default()]).is_empty());
        assert!(Block::default().blank_like().is_empty());
        assert!(boxed(Block::default(), Charset::UnicodeMath).is_empty());
        assert!(bracket_line(3, true, true, Charset::UnicodeMath).is_empty());
        assert!(reset_budget());
    }

    /// Sibling groups, each well under the cap, are together over it.
    #[test]
    fn sibling_blocks_under_the_cap_are_an_error() {
        // One group is 100 rows of about 4000 columns (a matrix beside a kern of 4000 cells).
        let group = format!(
            r"{{\begin{{matrix}}{}\end{{matrix}}{}}}",
            vec!["a"; 100].join(r"\\"),
            r"\kern20em".repeat(100)
        );
        assert!(ascii_formula(&group, MathStyle::Text).is_ok());
        let src = format!(
            r"\begin{{matrix}}{}\end{{matrix}}",
            [group.as_str(); 4].join(r"\\")
        );
        let e = ascii_formula(&src, MathStyle::Text).unwrap_err();
        assert_eq!(e.message, "formula too large to draw as text");
    }

    /// A character that is NUL in the source is not mistaken for the filler after a wide one.
    #[test]
    fn a_nul_character_keeps_its_column() {
        let rows = ascii_formula_rows(r"\frac{\char0 ab}{c}", MathStyle::Text)
            .unwrap()
            .0;
        assert_eq!(rows.len(), 3, "{rows:?}");
        let widths: Vec<usize> = rows
            .iter()
            .map(|r| unicode_width::UnicodeWidthStr::width(r.as_str()))
            .collect();
        assert_eq!(widths[1], 5, "{rows:?}");
        // The numerator is three columns wide, centered in five.
        assert_eq!(widths[0], 4, "{rows:?}");
        assert!(rows[0].contains('\u{fffd}'), "{rows:?}");
    }

    /// Zero-width characters take no column and controls take one, so a block is as wide as the
    /// terminal shows it.
    #[test]
    fn block_width_is_the_display_width_of_the_text() {
        // A family emoji: four wide characters joined by ZWJ, then a variation selector.
        let emoji = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{fe0f}";
        let src = format!("\\frac{{\\text{{{emoji}}}}}{{2}}");
        let rows = ascii_formula_rows(&src, MathStyle::Text).unwrap().0;
        let shown = unicode_width::UnicodeWidthStr::width(
            emoji.replace(['\u{200d}', '\u{fe0f}'], "").as_str(),
        );
        assert_eq!(rows.len(), 3, "{rows:?}");
        // The rule is two columns wider than the widest side.
        assert_eq!(rows[1].chars().count(), shown + 2, "{rows:?}");
        assert!(!rows[0].contains('\u{200d}'), "{rows:?}");
        assert_eq!(
            Block::text("a\u{200b}b\u{7}").width,
            3,
            "zero-width dropped, control one column"
        );
    }

    /// Nodes that no source reaches today, built by hand: the renderer draws an infix command,
    /// a control word with no table entry, and the spacing symbols by their source or width.
    #[test]
    fn hand_built_nodes_draw_from_their_source() {
        let source = r"\over\nosuch";
        let renderer = Renderer {
            source,
            compact: false,
            charset: Charset::UnicodeMath,
        };
        let node = |kind, span| Node {
            kind,
            mode: Mode::Math,
            span,
        };
        let infix = node(
            NodeKind::Infix {
                replace_with: "\\frac",
                size: None,
            },
            0..5,
        );
        assert_eq!(
            renderer.node(&infix, false).one_row().as_deref(),
            Some(r"\over")
        );
        let unknown = node(
            NodeKind::Symbol {
                group: AtomGroup::MathOrd,
                name: Name::Control("nosuch"),
            },
            5..12,
        );
        assert_eq!(
            renderer.node(&unknown, false).one_row().as_deref(),
            Some(r"\nosuch")
        );
        // A span past the source draws nothing.
        let outside = node(
            NodeKind::Infix {
                replace_with: "\\frac",
                size: None,
            },
            5..99,
        );
        assert!(renderer.node(&outside, false).is_empty());
        // Nodes that only hold an argument for a command draw nothing.
        assert!(
            renderer
                .node(&node(NodeKind::Internal, 0..0), false)
                .is_empty()
        );
        // A symbol of the operator group spaces as an operator.
        let op = node(
            NodeKind::Symbol {
                group: AtomGroup::Op,
                name: Name::Char("x"),
            },
            0..0,
        );
        let y = node(
            NodeKind::Symbol {
                group: AtomGroup::MathOrd,
                name: Name::Char("y"),
            },
            0..0,
        );
        assert_eq!(
            renderer.line(&[op, y], false).one_row().as_deref(),
            Some("x y")
        );
        for (name, width) in [
            ("quad", 2),
            ("enspace", 2),
            ("qquad", 4),
            ("!", 0),
            ("negthinspace", 0),
            ("negmedspace", 0),
            ("negthickspace", 0),
            ("thinspace", 1),
        ] {
            let space = node(
                NodeKind::Symbol {
                    group: AtomGroup::Spacing,
                    name: Name::Control(name),
                },
                0..0,
            );
            assert_eq!(renderer.node(&space, false).width, width, "{name}");
        }
    }

    /// `\text` with characters two columns wide: each takes two columns, so the fraction rule
    /// spans them and the rows line up on screen.
    #[test]
    fn wide_characters_take_two_columns() {
        assert_eq!(text("\\text{\u{65e5}\u{672c}}"), "\u{65e5}\u{672c}");
        assert_eq!(
            text("\\frac{\\text{\u{65e5}\u{672c}\u{8a9e}}}{2}"),
            " \u{65e5}\u{672c}\u{8a9e}\n--------\n   2"
        );
        assert_eq!(
            text("\\overline{\\text{\u{65e5}}} + x"),
            "\u{af}\u{af}\n\u{65e5} + x"
        );
        let (rows, base) = ascii_formula_rows(
            "\\frac{1}{\\text{\u{65e5}\u{672c}}} = \\frac{\\text{\u{8a9e}}}{2}",
            MathStyle::Text,
        )
        .unwrap();
        assert_eq!(base, 1);
        let widths: Vec<usize> = rows
            .iter()
            .map(|r| unicode_width::UnicodeWidthStr::width(r.as_str()))
            .collect();
        // The relation is at the same column on the baseline as the rule ends above it.
        assert_eq!(rows[1], "------ = ----", "{rows:?} {widths:?}");
        assert!(rows.iter().all(|r| !r.contains(WIDE_FILL)), "{rows:?}");
    }
}
