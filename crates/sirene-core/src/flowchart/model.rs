//! The semantic flowchart model (FLOWMO-*).

use rowan::TextRange;

use super::record::Record;

pub use super::shape::Shape;

/// Layout direction of a diagram or subgraph (FLOWMO-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Direction {
    /// Top to bottom (`TB`, `TD`, `v`).
    #[default]
    TopBottom,
    /// Bottom to top (`BT`, `^`).
    BottomTop,
    /// Left to right (`LR`, `>`).
    LeftRight,
    /// Right to left (`RL`, `<`).
    RightLeft,
}

impl Direction {
    /// Parses a direction keyword or symbol.
    pub fn from_text(text: &str) -> Option<Direction> {
        match text {
            "TB" | "TD" | "v" => Some(Direction::TopBottom),
            "BT" | "^" => Some(Direction::BottomTop),
            "LR" | ">" => Some(Direction::LeftRight),
            "RL" | "<" => Some(Direction::RightLeft),
            _ => None,
        }
    }

    /// The keyword sirene writes for the direction: `TD`, `BT`, `LR`, or `RL`.
    pub fn text(self) -> &'static str {
        match self {
            Direction::TopBottom => "TD",
            Direction::BottomTop => "BT",
            Direction::LeftRight => "LR",
            Direction::RightLeft => "RL",
        }
    }
}

/// Label text with its markup flavor (FLOWMO-6).
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Label {
    /// Decoded text; lines are separated by `\n`.
    pub text: String,
    /// Whether `text` is mermaid markdown (`**bold**`, `*italic*`).
    pub markdown: bool,
    /// The delimiters that make a formula in `text`.
    pub delim: Delim,
    /// All of `text` is bold or italic, from its item's `font-weight` and `font-style`, set when
    /// the label is drawn (DISPLA-6).
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    /// The lines of `text` as styled runs, from a source whose styles `text` cannot hold (a DOT
    /// HTML label); empty without styles.
    pub(crate) rich: Vec<Vec<Span>>,
}

/// Shows `delim` only when it is not Mermaid's, so the debug text of Mermaid labels is as it was.
impl std::fmt::Debug for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut s = f.debug_struct("Label");
        s.field("text", &self.text)
            .field("markdown", &self.markdown);
        if self.delim != Delim::Dollar {
            s.field("delim", &self.delim);
        }
        if !self.rich.is_empty() {
            s.field("rich", &self.rich);
        }
        s.finish()
    }
}

/// The delimiters of a formula in label text (LEMB-1, LEMB-2): each source language has its own.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Delim {
    /// Mermaid's `$$...$$`, typeset in display style.
    #[default]
    Dollar,
    /// Mermaid's `$$...$$` in a sequence diagram: as [`Delim::Dollar`], but `\\` is kept, as
    /// Mermaid passes sequence text to KaTeX unchanged (so `\\` is a TeX row break).
    DollarRaw,
    /// PlantUML's tags, typeset in text style: `<latex>...</latex>` is TeX and
    /// `<math>...</math>` is AsciiMath, tags in any case.
    Latex,
}

impl Delim {
    /// The byte lengths of the opening and closing delimiters of `formula`, a formula run with
    /// its delimiters.
    pub(crate) fn lens(self, formula: &str) -> (usize, usize) {
        match self {
            Delim::Dollar | Delim::DollarRaw => (2, 2),
            Delim::Latex if self.asciimath(formula) => ("<math>".len(), "</math>".len()),
            Delim::Latex => ("<latex>".len(), "</latex>".len()),
        }
    }

    /// Whether `formula`, a formula run with its delimiters, is AsciiMath: a `<math>` tag.
    pub(crate) fn asciimath(self, formula: &str) -> bool {
        self == Delim::Latex
            && formula
                .get(.."<math>".len())
                .is_some_and(|t| t.eq_ignore_ascii_case("<math>"))
    }

    /// The language of `formula`, a formula run with its delimiters.
    #[cfg(feature = "math")]
    pub(crate) fn flavor(self, formula: &str) -> crate::equation::Flavor {
        if self.asciimath(formula) {
            crate::equation::Flavor::AsciiMath
        } else {
            crate::equation::Flavor::Tex
        }
    }

    /// The byte ranges of the formulas in one line, delimiters included.
    pub(crate) fn ranges(self, line: &str) -> Vec<std::ops::Range<usize>> {
        match self {
            Delim::Dollar | Delim::DollarRaw => formulas(line),
            Delim::Latex => crate::plantuml::creole::latex_tags(line),
        }
    }

    /// Whether `line` is drawn as other than its text: it holds a formula, or PlantUML markup.
    pub(crate) fn styled(self, line: &str) -> bool {
        match self {
            Delim::Dollar | Delim::DollarRaw => !self.ranges(line).is_empty(),
            Delim::Latex => crate::plantuml::creole::styles(line),
        }
    }

    /// `line` as the runs it is drawn as: text and formulas, and for PlantUML in the styles its
    /// markup gives.
    pub(crate) fn runs(self, line: &str) -> Vec<Span> {
        match self {
            Delim::Dollar | Delim::DollarRaw => super::formula::runs(line, self),
            Delim::Latex => crate::plantuml::creole::label_spans(line),
        }
    }

    /// The text of a formula run between its delimiters.
    fn body(self, text: &str) -> Option<&str> {
        let (open, close) = self.lens(text);
        text.get(open..text.len().checked_sub(close)?)
    }

    /// The style a formula is typeset in.
    #[cfg(feature = "math")]
    pub(crate) fn style(self) -> crate::math::MathStyle {
        match self {
            Delim::Dollar | Delim::DollarRaw => crate::math::MathStyle::Display,
            Delim::Latex => crate::math::MathStyle::Text,
        }
    }

    /// The TeX source of the formula `body`: Mermaid reads `\\` as `\`.
    pub(crate) fn source(self, body: &str) -> String {
        match self {
            Delim::Dollar => body.replace("\\\\", "\\"),
            Delim::DollarRaw | Delim::Latex => body.to_owned(),
        }
    }
}

impl Label {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            markdown: false,
            ..Self::default()
        }
    }

    /// A markdown label: `**bold**` and `*italic*` are styles.
    pub fn markdown(text: impl Into<String>) -> Self {
        Self {
            markdown: true,
            ..Self::plain(text)
        }
    }

    /// Display lines: markdown emphasis markers dropped and control characters replaced with
    /// spaces.
    pub fn lines(&self) -> Vec<String> {
        self.spans()
            .iter()
            .map(|line| line.iter().map(|s| s.text.as_str()).collect())
            .collect()
    }

    /// Display lines as styled spans: markdown `**bold**`, `__bold__`, `*italic*`, and
    /// `_italic_` become styles (FLOWMO-6); markers without a partner stay as text. Plain labels
    /// are one unstyled span per line.
    pub fn spans(&self) -> Vec<Vec<Span>> {
        // PlantUML text (`Delim::Latex`) is Creole: `**bold**`, `//italic//`, lists, and tags
        // such as `<b>`. A label with a formula keeps its source for the fallback text.
        if self.delim == Delim::Latex && !self.markdown && !self.has_formula() {
            return crate::plantuml::creole::block(self.text.split('\n').map(clean));
        }
        self.text
            .split('\n')
            .map(|line| {
                let line = clean(line);
                if self.markdown {
                    markdown_spans(&line)
                } else {
                    vec![Span::plain(line)]
                }
            })
            .collect()
    }

    /// Like [`Label::spans`], but each `$$...$$` formula (LEMB-1) is a span of its own, so a line
    /// is a row of text runs and formula runs. A label with a formula is not read as markdown, as
    /// in Mermaid, with or without the `math` feature (without it, a formula run draws as its
    /// source). Without a formula, this is `spans()`.
    pub fn runs(&self) -> Vec<Vec<Span>> {
        let mut lines = self.plain_runs();
        if self.bold || self.italic {
            for s in lines.iter_mut().flatten() {
                s.bold |= self.bold;
                s.italic |= self.italic;
            }
        }
        lines
    }

    /// [`Label::runs`] without the item's font.
    fn plain_runs(&self) -> Vec<Vec<Span>> {
        if !self.rich.is_empty() {
            return self.rich.clone();
        }
        if !self.has_formula() {
            return self.spans();
        }
        if self.delim == Delim::Latex {
            return crate::plantuml::creole::block(self.text.split('\n').map(clean));
        }
        self.text
            .split('\n')
            .map(|line| math_line(&clean(line), self.delim))
            .collect()
    }

    /// Whether [`runs`](Label::runs) differs from the text: some line holds a formula, or
    /// PlantUML markup, or its item's font is bold or italic.
    pub(crate) fn styled(&self) -> bool {
        self.bold
            || self.italic
            || !self.rich.is_empty()
            || (self.text.split('\n')).any(|line| self.delim.styled(&clean(line)))
    }

    /// Whether the lines are aligned at their left: PlantUML text with a list in it.
    pub(crate) fn listed(&self) -> bool {
        self.delim == Delim::Latex
            && !self.markdown
            && self.text.split('\n').any(crate::plantuml::creole::listed)
    }

    /// Whether some line holds a formula in the label's delimiters.
    pub fn has_formula(&self) -> bool {
        self.text
            .split('\n')
            .any(|line| !self.delim.ranges(&clean(line)).is_empty())
    }
}

/// A run of label text in one style, or a formula.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Span {
    /// The text. For a formula, its source as written, `$$` delimiters included: what is drawn
    /// when the formula cannot be typeset.
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    /// Whether the span is a `$$...$$` formula (see [`Span::formula`]).
    pub math: bool,
    /// Whether a formula span keeps `\\` as written ([`Delim::DollarRaw`]).
    pub raw: bool,
    /// The text's own color (PlantUML's `<color:red>`); `None` for the label's.
    pub color: Option<crate::scene::Color>,
    /// Whether a line is drawn under the text (PlantUML's `__text__`, and the text of a link).
    pub underline: bool,
    /// Whether a line is drawn through the text (PlantUML's `--text--`).
    pub strike: bool,
    /// The text's own size in pixels (PlantUML's `<size:20>`); `None` for the label's.
    pub size: Option<u32>,
    /// The color behind the text (PlantUML's `<back:yellow>`).
    pub back: Option<crate::scene::Color>,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// `text` in the style of this span.
    pub(crate) fn like(&self, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..*self
        }
    }

    /// Whether two runs of text are in one style, so they are one run when side by side.
    pub(crate) fn same_style(&self, other: &Span) -> bool {
        !self.math && !other.math && self.like("") == other.like("")
    }

    /// Whether the line the span is in may not be a line height tall: it is a formula, or text
    /// of its own size.
    pub(crate) fn tall(&self) -> bool {
        self.math || self.size.is_some()
    }

    /// Whether the span is more than text in a weight and a color.
    pub(crate) fn marked(&self) -> bool {
        self.tall() || self.underline || self.strike || self.back.is_some()
    }

    /// The TeX source of a formula span, without its delimiters and, for Mermaid's `$$`, with
    /// `\\` read as `\`, as Mermaid does before it typesets.
    pub fn formula(&self) -> Option<String> {
        let delim = self.delim()?;
        Some(delim.source(delim.body(&self.text)?))
    }

    /// The delimiters of a formula span, `None` for a text span. A formula span keeps its
    /// delimiters in its text, which tells them apart.
    pub fn delim(&self) -> Option<Delim> {
        if !self.math {
            return None;
        }
        Some(if self.text.starts_with("$$") {
            if self.raw {
                Delim::DollarRaw
            } else {
                Delim::Dollar
            }
        } else {
            Delim::Latex
        })
    }

    /// Whether a formula span is AsciiMath (a `<math>` tag) rather than TeX.
    pub fn is_asciimath(&self) -> bool {
        self.math && self.delim().is_some_and(|d| d.asciimath(&self.text))
    }

    /// A formula span typeset in the style of its delimiters (display for Mermaid's `$$`, text
    /// for PlantUML's tags). `None` for a text span.
    #[cfg(feature = "math")]
    pub(crate) fn typeset(&self) -> Option<Result<crate::math::Formula, crate::math::MathError>> {
        let (src, style) = (self.formula()?, self.delim()?.style());
        Some(self.flavor().typeset(&src, style))
    }

    /// A formula span as rows of text and the baseline row, as [`Span::typeset`] sets it.
    #[cfg(feature = "math")]
    pub(crate) fn ascii_rows(
        &self,
        charset: crate::ascii::Charset,
    ) -> Option<Result<(Vec<String>, usize), crate::math::MathError>> {
        let (src, style) = (self.formula()?, self.delim()?.style());
        Some(self.flavor().ascii_rows(&src, style, charset))
    }

    /// The language of a formula span.
    #[cfg(feature = "math")]
    pub(crate) fn flavor(&self) -> crate::equation::Flavor {
        self.delim()
            .map_or(crate::equation::Flavor::Tex, |d| d.flavor(&self.text))
    }
}

/// The byte ranges of the `$$...$$` formulas in one line: Mermaid's lazy `/\$\$(.*?)\$\$/g`. A
/// formula never spans lines, `$$` has no escape, and an unclosed `$$` is text.
pub(crate) fn formulas(line: &str) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(open) = line[at..].find("$$").map(|i| at + i) {
        let Some(close) = line[open + 2..].find("$$").map(|i| open + 2 + i) else {
            break;
        };
        out.push(open..close + 2);
        at = close + 2;
    }
    out
}

pub(crate) fn math_line(line: &str, delim: Delim) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut at = 0;
    for r in delim.ranges(line) {
        if at < r.start {
            spans.push(Span::plain(&line[at..r.start]));
        }
        spans.push(Span {
            text: line[r.clone()].to_owned(),
            math: true,
            raw: delim == Delim::DollarRaw,
            ..Span::default()
        });
        at = r.end;
    }
    if at < line.len() {
        spans.push(Span::plain(&line[at..]));
    }
    if spans.is_empty() {
        spans.push(Span::default());
    }
    spans
}

/// An emphasis marker in a markdown line: `true` for bold.
enum Token<'a> {
    Text(&'a str),
    Marker { bold: bool, raw: &'a str },
}

fn markdown_spans(line: &str) -> Vec<Span> {
    // Split into text and markers. `_` marks only at a word edge, so `snake_case` stays text.
    let mut tokens = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut k = 0;
    while k < chars.len() {
        let (i, c) = chars[k];
        let double = chars.get(k + 1).is_some_and(|&(_, d)| d == c);
        let len = if double { 2 } else { 1 };
        let marker = match c {
            '*' => true,
            '_' => {
                let before = k.checked_sub(1).map(|j| chars[j].1);
                let after = chars.get(k + len).map(|&(_, a)| a);
                !(before.is_some_and(char::is_alphanumeric)
                    && after.is_some_and(char::is_alphanumeric))
            }
            _ => false,
        };
        if marker {
            if start < i {
                tokens.push(Token::Text(&line[start..i]));
            }
            let end = i + c.len_utf8() * len;
            tokens.push(Token::Marker {
                bold: double,
                raw: &line[i..end],
            });
            start = end;
            k += len;
        } else {
            k += 1;
        }
    }
    if start < line.len() {
        tokens.push(Token::Text(&line[start..]));
    }

    // Pair each marker with the next unpaired one of the same kind and character.
    let mut paired = vec![false; tokens.len()];
    for i in 0..tokens.len() {
        let Token::Marker { bold, raw } = tokens[i] else {
            continue;
        };
        if paired[i] {
            continue;
        }
        let partner = (i + 1..tokens.len()).find(|&j| {
            !paired[j]
                && matches!(tokens[j], Token::Marker { bold: b, raw: r } if b == bold && r == raw)
        });
        if let Some(j) = partner {
            paired[i] = true;
            paired[j] = true;
        }
    }

    let (mut bold, mut italic) = (false, false);
    let mut spans: Vec<Span> = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        let text = match *t {
            Token::Marker { bold: b, .. } if paired[i] => {
                if b {
                    bold = !bold;
                } else {
                    italic = !italic;
                }
                continue;
            }
            Token::Marker { raw, .. } => raw,
            Token::Text(text) => text,
        };
        match spans.last_mut() {
            Some(s) if s.bold == bold && s.italic == italic => s.text.push_str(text),
            _ => spans.push(Span {
                text: text.to_owned(),
                bold,
                italic,
                ..Span::default()
            }),
        }
    }
    if spans.is_empty() {
        spans.push(Span::default());
    }
    spans
}

/// Replaces control characters, which have no width, with spaces.
pub fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// `text` as the lines a title is drawn in: each cleaned and trimmed, without the blank lines
/// before and after them.
pub(crate) fn trim_lines(text: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|l| clean(l).trim().to_owned())
        .collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

/// One CSS-like style declaration, e.g. `fill: #f96` (FLOWMO-12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Style {
    pub property: String,
    pub value: String,
}

/// Ordered `@{ ... }` entries as raw string pairs (FLOWMO-7).
pub type Metadata = Vec<(String, String)>;

/// What a click on an item does (FLOWMO-14): Mermaid's `click`, or the link DOT and PlantUML
/// give a node, edge, or cluster.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click {
    Callback { name: String, args: Vec<String> },
    Link { url: String, target: Option<String> },
}

impl Click {
    /// The warning for a link whose URL is not drawn (DISPLA-14).
    pub(crate) fn problem(&self) -> Option<String> {
        match self {
            Click::Link { url, .. } => crate::scene::url_problem(url),
            Click::Callback { .. } => None,
        }
    }
}

/// One row of a compartment: cells aligned in columns across the section (LANGS-3).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Row {
    pub cells: Vec<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Each cell as styled runs, from a source whose styles the text cannot hold (a DOT HTML
    /// table); empty for a cell without styles, and for a row of them.
    pub(crate) rich: Vec<Vec<Span>>,
}

impl Row {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            cells: vec![text.into()],
            ..Self::default()
        }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub label: Label,
    pub shape: Shape,
    /// How many outlines the shape has, one around the other: more than 1 only for DOT's
    /// `peripheries` (DOT-3).
    pub peripheries: u8,
    /// Compartments under the label, each a list of rows, separated by rules (LANGS-3); empty
    /// for an ordinary node.
    pub sections: Vec<Vec<Row>>,
    /// The fields of a DOT record, drawn in place of the label, which is the first field's text
    /// (DOT-3).
    pub record: Option<Record>,
    pub classes: Vec<String>,
    pub styles: Vec<Style>,
    pub click: Option<Click>,
    pub tooltip: Option<String>,
    pub metadata: Metadata,
    /// Range of every mention of the node, in source order.
    pub mentions: Vec<TextRange>,
}

/// Line style of an edge (FLOWMO-8).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stroke {
    Normal,
    Thick,
    Dotted,
    Invisible,
}

/// Arrowhead at one end of an edge (FLOWMO-8), and the markers of class and ER diagrams
/// (LANGS-3), which flowcharts never use.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arrow {
    Point,
    Cross,
    Circle,
    /// A hollow triangle: inheritance, realization.
    Triangle,
    /// A filled diamond: composition.
    Diamond,
    /// A hollow diamond: aggregation.
    HollowDiamond,
    /// Crow's foot: zero or one (`|o`).
    ZeroOne,
    /// Crow's foot: exactly one (`||`).
    One,
    /// Crow's foot: zero or more (`}o`).
    ZeroMany,
    /// Crow's foot: one or more (`}|`).
    OneMany,
    /// A hollow circle: an interface (`()`), DOT's `odot`.
    HollowCircle,
    /// A hollow circle with a plus: containment.
    CirclePlus,
    /// A filled square: DOT's `box`.
    Square,
    /// A hollow square: DOT's `obox`, PlantUML's `#`.
    HollowSquare,
    /// A bar across the line: DOT's `tee`.
    Tee,
    /// A filled triangle pointing back along the line: DOT's `inv`.
    Inverted,
    /// A hollow triangle pointing back along the line: DOT's `oinv`.
    HollowInverted,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    /// User-defined id from `id@-->`.
    pub id: Option<String>,
    /// Source node or subgraph id.
    pub from: String,
    /// Target node or subgraph id.
    pub to: String,
    pub stroke: Stroke,
    pub start: Option<Arrow>,
    pub end: Option<Arrow>,
    /// Minimum rank span, 0 to 10; DOT's `minlen=0` lets the ends share a rank.
    pub length: u8,
    /// Whether the edge ranks its ends; DOT's `constraint=false` clears it.
    pub constraint: bool,
    /// Where on the source and target nodes the edge attaches (DOT's compass ports).
    pub ports: [Option<Compass>; 2],
    /// The line of the source and target nodes each end joins (DOT's record ports): the
    /// label's lines, then each section's rows in order, or the text fields of a record.
    pub rows: [Option<usize>; 2],
    pub label: Option<Label>,
    /// Labels beside the source and target ends, such as multiplicities (LANGS-3).
    pub start_label: Option<Label>,
    pub end_label: Option<Label>,
    pub classes: Vec<String>,
    pub styles: Vec<Style>,
    /// Curve name from `linkStyle ... interpolate` or `@{ curve }`.
    pub curve: Option<String>,
    pub animate: bool,
    pub animation: Option<String>,
    /// The link of its line and labels (DISPLA-14).
    pub click: Option<Click>,
    pub tooltip: Option<String>,
    pub metadata: Metadata,
    /// Range of the edge's stroke and label.
    pub range: TextRange,
}

impl Node {
    /// A node with no compartments, classes, styles, links, or mentions.
    pub fn new(id: impl Into<String>, label: Label, shape: Shape) -> Self {
        Self {
            id: id.into(),
            label,
            shape,
            peripheries: 1,
            sections: Vec::new(),
            record: None,
            classes: Vec::new(),
            styles: Vec::new(),
            click: None,
            tooltip: None,
            metadata: Vec::new(),
            mentions: Vec::new(),
        }
    }

    /// Whether the node is compartments with no title area: an empty label over sections, as
    /// PlantUML's JSON and YAML tables are drawn.
    pub fn untitled(&self) -> bool {
        !self.sections.is_empty() && self.label.text.is_empty()
    }
}

impl Edge {
    /// A solid edge one rank long from `from` to `to`, with an arrowhead at `to`.
    pub fn new(from: impl Into<String>, to: impl Into<String>, range: TextRange) -> Self {
        Self {
            id: None,
            from: from.into(),
            to: to.into(),
            stroke: Stroke::Normal,
            start: None,
            end: Some(Arrow::Point),
            length: 1,
            constraint: true,
            ports: [None; 2],
            rows: [None; 2],
            label: None,
            start_label: None,
            end_label: None,
            classes: Vec::new(),
            styles: Vec::new(),
            curve: None,
            animate: false,
            animation: None,
            click: None,
            tooltip: None,
            metadata: Vec::new(),
            range,
        }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subgraph {
    pub id: String,
    pub title: Label,
    pub direction: Option<Direction>,
    /// Ids of direct member nodes and subgraphs, in source order (FLOWMO-10).
    pub members: Vec<String>,
    pub classes: Vec<String>,
    pub styles: Vec<Style>,
    /// The link of its box and title (DISPLA-14).
    pub click: Option<Click>,
    pub tooltip: Option<String>,
    pub metadata: Metadata,
    /// Range of the whole `subgraph` ... `end` block.
    pub range: TextRange,
    /// A concurrent region of a state (LANGS-3): untitled, unfilled, with a dashed border.
    pub region: bool,
}

impl Subgraph {
    /// An empty subgraph titled `title`.
    pub fn new(id: impl Into<String>, title: Label, range: TextRange) -> Self {
        Self {
            id: id.into(),
            title,
            direction: None,
            members: Vec::new(),
            classes: Vec::new(),
            styles: Vec::new(),
            click: None,
            tooltip: None,
            metadata: Vec::new(),
            range,
            region: false,
        }
    }

    /// The title as it is drawn: its lines trimmed.
    pub(crate) fn title_label(&self) -> Label {
        Label {
            text: trim_lines(&self.title.text),
            ..self.title.clone()
        }
    }
}

/// Which side of its target a note sits on (LANGS-3).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteSide {
    /// Left of the target in a vertical layout, above it in a horizontal one.
    Before,
    /// Right of the target in a vertical layout, below it in a horizontal one.
    After,
}

/// A note beside a node, joined to it by a dashed line (LANGS-3).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The node the note is about.
    pub target: String,
    pub side: NoteSide,
    pub label: Label,
    /// `fill`, `stroke`, and `color`, where the source gives the note its own.
    pub styles: Vec<Style>,
    /// Whether the note is its text alone, with no box and no line to its target (DOT's `xlabel`).
    pub bare: bool,
    pub range: TextRange,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDef {
    pub name: String,
    pub styles: Vec<Style>,
}

/// A lowered flowchart.
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Flowchart {
    pub direction: Direction,
    pub title: Option<String>,
    /// The delimiters that make a formula in `title`: PlantUML's tags only (LEMB-2); Mermaid's
    /// title stays text.
    pub title_delim: Delim,
    /// Whether a `$$...$$` formula in `title` is typeset: a DOT graph's `label` (a sirene
    /// extension, LEMB-1). Mermaid's title stays text.
    pub title_math: bool,
    pub acc_title: Option<String>,
    pub acc_descr: Option<String>,
    /// In first-mention order.
    pub nodes: Vec<Node>,
    /// In source order; `linkStyle` indexes into this list.
    pub edges: Vec<Edge>,
    /// In declaration order.
    pub subgraphs: Vec<Subgraph>,
    pub classes: Vec<ClassDef>,
    /// Notes beside nodes, in source order.
    pub notes: Vec<Note>,
    /// Styles from `linkStyle default`.
    pub default_edge_styles: Vec<Style>,
    /// Curve from `linkStyle default interpolate`.
    pub default_curve: Option<String>,
    /// A swimlane diagram: top-level subgraphs are lanes side by side across the flow.
    pub lanes: bool,
    /// An agentflow diagram (MAGF-1): subgraphs are `flow` containers, drawn unfilled.
    pub agentflow: bool,
    /// Ids of nodes that share a rank, one list per group (DOT's `rank=same`).
    pub same_rank: Vec<Vec<String>>,
    /// Ids of nodes that share the first or last rank, one list per group (DOT's `rank=min`,
    /// `max`, `source`, and `sink`).
    pub end_ranks: Vec<(RankEnd, Vec<String>)>,
    /// Nodes whose edges of one direction keep their source order across the rank (DOT's
    /// `ordering`).
    pub ordering: Vec<(String, EdgeOrder)>,
    /// Ids of nodes whose edges to each other are kept straight, one list per group (DOT's
    /// `group`).
    pub groups: Vec<Vec<String>>,
}

/// A side or corner of a node an edge attaches at (LAYOUT-7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Compass {
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
}

impl Compass {
    /// The compass point a DOT port names (`n`, `ne`, ... in any case); `c`, `_`, and other
    /// names are none.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "n" => Self::North,
            "ne" => Self::NorthEast,
            "e" => Self::East,
            "se" => Self::SouthEast,
            "s" => Self::South,
            "sw" => Self::SouthWest,
            "w" => Self::West,
            "nw" => Self::NorthWest,
            _ => return None,
        })
    }

    /// The west-east and north-south parts, each -1, 0, or 1.
    pub(crate) fn parts(self) -> (i8, i8) {
        match self {
            Self::North => (0, -1),
            Self::NorthEast => (1, -1),
            Self::East => (1, 0),
            Self::SouthEast => (1, 1),
            Self::South => (0, 1),
            Self::SouthWest => (-1, 1),
            Self::West => (-1, 0),
            Self::NorthWest => (-1, -1),
        }
    }
}

/// Which of a node's edges keep their source order along the rank (LAYOUT-5).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EdgeOrder {
    /// The edges leaving the node.
    Out,
    /// The edges entering the node.
    In,
}

/// Where a group of nodes is ranked (LAYOUT-4).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RankEnd {
    /// In the first rank, which other nodes may share.
    Min,
    /// In a rank of its own above every other node.
    Source,
    /// In the last rank, which other nodes may share.
    Max,
    /// In a rank of its own below every other node.
    Sink,
}

/// Shows `title_delim` only when it is not Mermaid's, so the debug text of Mermaid charts is as
/// it was.
impl std::fmt::Debug for Flowchart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut s = f.debug_struct("Flowchart");
        s.field("direction", &self.direction)
            .field("title", &self.title);
        if self.title_delim != Delim::Dollar {
            s.field("title_delim", &self.title_delim);
        }
        if self.title_math {
            s.field("title_math", &self.title_math);
        }
        s.field("acc_title", &self.acc_title)
            .field("acc_descr", &self.acc_descr)
            .field("nodes", &self.nodes)
            .field("edges", &self.edges)
            .field("subgraphs", &self.subgraphs)
            .field("classes", &self.classes)
            .field("notes", &self.notes)
            .field("default_edge_styles", &self.default_edge_styles)
            .field("default_curve", &self.default_curve)
            .field("lanes", &self.lanes)
            .field("agentflow", &self.agentflow)
            .field("same_rank", &self.same_rank)
            .field("end_ranks", &self.end_ranks)
            .field("ordering", &self.ordering)
            .field("groups", &self.groups)
            .finish()
    }
}

impl Flowchart {
    /// The delimiters that make a formula in the title, if it reads any.
    pub(crate) fn title_formulas(&self) -> Option<Delim> {
        match self.title_delim {
            Delim::Latex => Some(Delim::Latex),
            d if self.title_math => Some(d),
            _ => None,
        }
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn subgraph(&self, id: &str) -> Option<&Subgraph> {
        self.subgraphs.iter().find(|s| s.id == id)
    }

    /// The edge with user-defined id `id`.
    pub fn edge(&self, id: &str) -> Option<&Edge> {
        self.edges.iter().find(|e| e.id.as_deref() == Some(id))
    }

    pub fn class(&self, name: &str) -> Option<&ClassDef> {
        self.classes.iter().find(|c| c.name == name)
    }

    /// The subgraph that directly contains the node or subgraph `id`.
    pub fn parent(&self, id: &str) -> Option<&Subgraph> {
        self.subgraphs
            .iter()
            .find(|s| s.members.iter().any(|m| m == id))
    }
}
