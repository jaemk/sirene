//! Wire diagrams (PWIRE-2): the model of a PlantUML `@startwire` document, with every position
//! resolved in pixels.

/// A wire diagram: boxes, spots, links, and text at absolute positions.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wire {
    /// Every component, a container before the components it holds.
    pub boxes: Vec<WireBox>,
    pub spots: Vec<WireSpot>,
    pub links: Vec<WireLink>,
    pub texts: Vec<WireText>,
    /// The size of the root component: the least size of the drawing.
    pub width: f32,
    pub height: f32,
}

impl Wire {
    /// Whether the diagram holds nothing.
    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty() && self.texts.is_empty()
    }
}

/// A component: a named box.
#[derive(Debug, Clone, PartialEq)]
pub struct WireBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub name: String,
    pub fill: Option<[u8; 3]>,
}

/// A marked point.
#[derive(Debug, Clone, PartialEq)]
pub struct WireSpot {
    pub x: f32,
    pub y: f32,
    pub color: [u8; 3],
}

/// A link between two components: a line (or a bus band) from `(x, y)` along one axis to the
/// edge of the target.
#[derive(Debug, Clone, PartialEq)]
pub struct WireLink {
    /// Runs down from `(x, y)` to `end` as a y; otherwise right to `end` as an x.
    pub vertical: bool,
    /// A wide band (`=`, `==`) and not a line (`-`, `--`).
    pub bus: bool,
    /// An arrowhead at the start (`<`) and at the end (`>`).
    pub arrows: (bool, bool),
    pub x: f32,
    pub y: f32,
    pub end: f32,
    pub color: Option<[u8; 3]>,
    pub label: String,
}

/// A `print` line: text with its top left at `(x, y)`.
#[derive(Debug, Clone, PartialEq)]
pub struct WireText {
    pub x: f32,
    pub y: f32,
    pub text: String,
}
