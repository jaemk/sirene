//! Backend-independent drawing of diagrams as paths and text (DISPLA-*).

mod architecture;
mod block;
mod c4;
mod cynefin;
mod decor;
mod ditaa;
mod equation;
mod eventmodel;
mod expanded;
#[cfg(feature = "png")]
mod fallback;
#[cfg(feature = "png")]
pub mod font;
mod gantt;
mod git;
mod hit;
mod info;
mod ishikawa;
mod journey;
mod kanban;
mod link;
mod mathtext;
mod mindmap;
mod packet;
mod paint;
#[cfg(feature = "pdf")]
pub mod pdf;
mod pie;
#[cfg(feature = "png")]
pub mod png;
mod quadrant;
mod radar;
mod railroad;
mod salt;
mod sankey;
mod sequence;
mod shapes;
mod style;
pub mod svg;
mod timeline;
mod timing;
mod treemap;
mod treeview;
mod venn;
mod visio;
mod wardley;
mod wire;
mod xychart;

use unicode_width::UnicodeWidthStr;

use crate::flowchart::text::decode_entities;
use crate::syntax::{SyntaxKind, SyntaxNode};

// Each diagram type's painter, for sirene-gui and the tests; not part of the documented API.
#[doc(hidden)]
pub use self::{
    architecture::architecture,
    block::block,
    c4::c4,
    cynefin::cynefin,
    decor::decorated,
    ditaa::ditaa,
    equation::equation,
    eventmodel::eventmodel,
    gantt::gantt,
    git::git_graph,
    info::info,
    ishikawa::ishikawa,
    journey::journey,
    kanban::kanban,
    mindmap::mindmap,
    packet::packet,
    paint::{CONFIG, flowchart},
    pie::pie,
    quadrant::quadrant,
    radar::radar,
    railroad::railroad,
    salt::salt,
    sankey::sankey,
    sequence::sequence,
    timeline::timeline,
    timing::timing,
    treemap::treemap,
    treeview::treeview,
    venn::venn,
    visio::visio,
    wardley::wardley,
    wire::wire,
    xychart::xychart,
};
pub use link::Link;
pub(crate) use link::url_problem;
pub(crate) use paint::contrast;
pub use style::parse_color;

/// A point in scene coordinates (pixels, y down).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

impl Pt {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// An axis-aligned rectangle in scene coordinates (pixels, y down).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
}

/// One step of a path (DISPLA-2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    Move(Pt),
    Line(Pt),
    /// An elliptical arc to `to`, with SVG's flag semantics: `sweep` is clockwise on screen.
    Arc {
        radii: Pt,
        large: bool,
        sweep: bool,
        to: Pt,
    },
    /// A cubic Bezier curve to `to` with control points `c1` and `c2`.
    Cubic {
        c1: Pt,
        c2: Pt,
        to: Pt,
    },
    Close,
}

impl Segment {
    /// The points the segment names: the end of a move, line, or arc, a cubic's two control
    /// points and end, and none for a close.
    #[cfg(feature = "math")]
    pub(crate) fn points(&self) -> Vec<Pt> {
        match self {
            Segment::Move(a) | Segment::Line(a) => vec![*a],
            Segment::Arc { to, .. } => vec![*to],
            Segment::Cubic { c1, c2, to } => vec![*c1, *c2, *to],
            Segment::Close => Vec::new(),
        }
    }
}

/// An sRGB color with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    /// An opaque color from `0xRRGGBB`.
    pub const fn rgb(hex: u32) -> Self {
        Self {
            r: (hex >> 16) as u8,
            g: (hex >> 8) as u8,
            b: hex as u8,
            a: 255,
        }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// This color drawn over the opaque color `below`.
    pub fn over(self, below: Color) -> Color {
        let a = u16::from(self.a);
        let mix = |top: u8, bottom: u8| {
            ((u16::from(top) * a + u16::from(bottom) * (255 - a) + 127) / 255) as u8
        };
        Color {
            r: mix(self.r, below.r),
            g: mix(self.g, below.g),
            b: mix(self.b, below.b),
            a: 255,
        }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub color: Color,
    /// Dash and gap lengths; solid when `None`.
    pub dash: Option<(f32, f32)>,
}

impl Stroke {
    /// A solid line.
    pub const fn new(width: f32, color: Color) -> Stroke {
        Stroke {
            width,
            color,
            dash: None,
        }
    }
}

/// What a scene element draws (DISPLA-2).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    #[non_exhaustive]
    Path {
        segments: Vec<Segment>,
        fill: Option<Color>,
        stroke: Option<Stroke>,
        /// The path is drawn only inside this rectangle (same coordinates as `segments`).
        clip: Option<Rect>,
    },
    /// A run of text on one line, centered on `center` both ways.
    #[non_exhaustive]
    Text {
        text: String,
        center: Pt,
        size: f32,
        color: Color,
        style: TextStyle,
    },
}

impl Primitive {
    /// A path, not clipped.
    pub fn path(segments: Vec<Segment>, fill: Option<Color>, stroke: Option<Stroke>) -> Primitive {
        Primitive::Path {
            segments,
            fill,
            stroke,
            clip: None,
        }
    }

    /// A run of text in the regular style, centered on `center`.
    pub fn text(text: impl Into<String>, center: Pt, size: f32, color: Color) -> Primitive {
        Primitive::Text {
            text: text.into(),
            center,
            size,
            color,
            style: TextStyle::default(),
        }
    }

    /// Moves the primitive by `d`, with the rectangle it is clipped to.
    pub(crate) fn translate(&mut self, d: Pt) {
        let shift = |p: &mut Pt| {
            p.x += d.x;
            p.y += d.y;
        };
        match self {
            Primitive::Path { segments, clip, .. } => {
                for s in segments {
                    match s {
                        Segment::Move(p) | Segment::Line(p) => shift(p),
                        Segment::Arc { to, .. } => shift(to),
                        Segment::Cubic { c1, c2, to } => {
                            shift(c1);
                            shift(c2);
                            shift(to);
                        }
                        Segment::Close => {}
                    }
                }
                if let Some(Rect { x, y, .. }) = clip {
                    *x += d.x;
                    *y += d.y;
                }
            }
            Primitive::Text { center, .. } => shift(center),
        }
    }
}

/// Font weight and slant of a text run.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
}

impl TextStyle {
    pub const BOLD: TextStyle = TextStyle {
        bold: true,
        italic: false,
    };
    pub const ITALIC: TextStyle = TextStyle {
        bold: false,
        italic: true,
    };
}

/// The diagram item a primitive belongs to, by its place in the diagram (DISPLA-3).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Owner {
    /// The diagram itself, e.g. its title.
    Diagram,
    /// A graph's node, by its index in [`Flowchart::nodes`](crate::flowchart::Flowchart::nodes); a
    /// sequence diagram's participant; a mindmap's node; a timeline's period; or a chart's item,
    /// such as a pie's slice or a Gantt chart's task, counted from the first.
    Node(usize),
    /// A graph's edge, by its index in [`Flowchart::edges`](crate::flowchart::Flowchart::edges); a
    /// sequence diagram's message; or a timeline's event, counted from the first.
    Edge(usize),
    /// A graph's subgraph, by its index in
    /// [`Flowchart::subgraphs`](crate::flowchart::Flowchart::subgraphs), or a group of an
    /// architecture diagram.
    Cluster(usize),
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub owner: Owner,
    pub primitive: Primitive,
}

impl Element {
    pub fn new(owner: Owner, primitive: Primitive) -> Element {
        Element { owner, primitive }
    }
}

/// A drawing's name and description for assistive technology, from a Mermaid diagram's
/// `accTitle` and `accDescr` (DISPLA-15). SVG output has them; they are not drawn.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Accessible {
    pub title: Option<String>,
    pub description: Option<String>,
}

impl Accessible {
    /// The last `accTitle` and `accDescr` statements of a Mermaid syntax tree, with entity codes
    /// decoded and the lines of a block trimmed. Empty text is none.
    pub(crate) fn from_syntax(root: &SyntaxNode) -> Accessible {
        let mut out = Accessible::default();
        for stmt in root.descendants() {
            let field = match stmt.kind() {
                SyntaxKind::ACC_TITLE_STMT => &mut out.title,
                SyntaxKind::ACC_DESCR_STMT => &mut out.description,
                _ => continue,
            };
            let text = crate::edits::token(&stmt, SyntaxKind::ACC_TEXT)
                .map(|t| {
                    t.text()
                        .lines()
                        .map(str::trim)
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            let text = text.trim();
            *field = (!text.is_empty()).then(|| decode_entities(text));
        }
        out
    }
}

/// A drawing: primitives in paint order on a background (DISPLA-1).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub background: Color,
    pub elements: Vec<Element>,
    /// Links from the items drawn, at most one each (DISPLA-14).
    pub links: Vec<Link>,
    /// What the drawing is called and shows, for assistive technology (DISPLA-15).
    pub accessible: Accessible,
}

impl Scene {
    /// A drawing without links or accessible text.
    pub fn new(width: f32, height: f32, background: Color, elements: Vec<Element>) -> Scene {
        Scene {
            width,
            height,
            background,
            elements,
            links: Vec::new(),
            accessible: Accessible::default(),
        }
    }
}

/// Text measurement supplied by the backend that will draw the scene (DISPLA-4).
pub trait TextMetrics {
    /// The advance width of one line of `text` at `size` pixels.
    fn width(&self, text: &str, size: f32) -> f32;

    /// The advance width of `text` in `style`; the regular width unless overridden.
    fn styled_width(&self, text: &str, size: f32, style: TextStyle) -> f32 {
        let _ = style;
        self.width(text, size)
    }

    /// Whether widths of successively longer character prefixes of `text`, each followed
    /// by `suffix`, never decrease at this size and style. Enables binary search when
    /// shortening labels. The default supports arbitrary shaping backends. For the metrics here;
    /// not part of the documented API.
    #[doc(hidden)]
    fn monotonic_prefixes(&self, text: &str, suffix: &str, size: f32, style: TextStyle) -> bool {
        let _ = (text, suffix, size, style);
        false
    }
}

/// Monospace estimate: 0.6 em per terminal column, so wide characters count double.
#[derive(Debug, Clone, Copy, Default)]
pub struct Approx;

impl TextMetrics for Approx {
    fn width(&self, text: &str, size: f32) -> f32 {
        UnicodeWidthStr::width(text) as f32 * size * 0.6
    }

    fn monotonic_prefixes(&self, text: &str, suffix: &str, size: f32, _: TextStyle) -> bool {
        // Combining marks, emoji sequences, and script ligatures can change the width of
        // an earlier character. ASCII has independent, nonnegative column widths.
        text.is_ascii() && suffix.is_ascii() && size >= 0.0
    }
}

/// Colors and type sizes (DISPLA-5).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub font_size: f32,
    pub line_height: f32,
    /// What colors are mixed with and chosen to read on: opaque.
    pub background: Color,
    /// What the drawing is on, when that is not `background`; it may be translucent, or
    /// transparent ([`with_page`](Self::with_page)).
    pub page: Option<Color>,
    pub text: Color,
    pub node_fill: Color,
    pub node_stroke: Color,
    pub edge: Color,
    pub edge_label_fill: Color,
    pub cluster_fill: Color,
    pub cluster_stroke: Color,
    /// Selection outlines and other editing marks.
    pub accent: Color,
    /// Section colors for mindmaps, timelines, radar charts, and treemaps (Mermaid's `cScale0`
    /// to `cScale11`), cycled; `None` uses sirene's series colors for the background.
    pub scale: Option<[Color; 12]>,
    /// Pie slice colors (Mermaid's `pie1` to `pie12`), cycled; `None` uses sirene's series
    /// colors.
    pub pie: Option<[Color; 12]>,
}

impl Theme {
    /// This theme with text of `size` pixels, and lines as much taller or shorter. A size that
    /// is not a positive number keeps the theme's.
    pub fn with_font_size(mut self, size: f32) -> Theme {
        if !(size.is_finite() && size > 0.0) {
            return self;
        }
        self.line_height *= size / self.font_size;
        self.font_size = size;
        self
    }

    /// This theme on a page of `color`, such as a transparent one, whatever background a diagram
    /// sets. An opaque color is the theme's background too.
    pub fn with_page(mut self, color: Color) -> Theme {
        self.page = Some(color);
        if color.a == 255 {
            self.background = color;
        }
        self
    }

    /// What the drawing is on: the page's color, or else the background.
    pub(crate) fn page_color(&self) -> Color {
        self.page.unwrap_or(self.background)
    }

    pub const LIGHT: Theme = Theme {
        font_size: 14.0,
        line_height: 20.0,
        background: Color::rgb(0xffffff),
        page: None,
        text: Color::rgb(0x333333),
        node_fill: Color::rgb(0xececff),
        node_stroke: Color::rgb(0x9370db),
        edge: Color::rgb(0x333333),
        edge_label_fill: Color::rgb(0xe8e8e8),
        cluster_fill: Color::rgb(0xffffde),
        cluster_stroke: Color::rgb(0xaaaa33),
        accent: Color::rgb(0x2563eb),
        scale: None,
        pie: None,
    };

    pub const DARK: Theme = Theme {
        font_size: 14.0,
        line_height: 20.0,
        background: Color::rgb(0x1e1e1e),
        page: None,
        text: Color::rgb(0xe0e0e0),
        node_fill: Color::rgb(0x2b3245),
        node_stroke: Color::rgb(0x81b1db),
        edge: Color::rgb(0xc8c8c8),
        edge_label_fill: Color::rgb(0x3a3a3a),
        cluster_fill: Color::rgb(0x2a2a24),
        cluster_stroke: Color::rgb(0x8a8a5c),
        accent: Color::rgb(0x60a5fa),
        scale: None,
        pie: None,
    };
}

impl Default for Theme {
    fn default() -> Self {
        Theme::LIGHT
    }
}

#[cfg(test)]
mod tests;
