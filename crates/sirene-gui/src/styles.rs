//! The styles panel: the document's classes, applied to the selected nodes, and an editor for
//! one class's fill, stroke, text color, line width, and dashes (WYSIWY-17).

use gpui::base::Selectable;
use gpui::component::ActiveTheme;
use gpui::component::button::{Button, ButtonVariants};
use gpui::component::checkbox::Checkbox;
use gpui::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui::{
    AppContext, Context, Entity, Hsla, IntoElement, Render, Rgba, Subscription, WeakEntity, Window,
    div, prelude::*, px,
};
use sirene_core::flowchart::Flowchart;
use sirene_core::flowchart::edit::{self, TextEdit};
use sirene_core::scene::parse_color;

use crate::paint;
use crate::viewer::Viewer;

/// The color rows: label and the property they set.
pub const COLORS: [(&str, &str); 3] = [("Fill", "fill"), ("Stroke", "stroke"), ("Text", "color")];
/// The line widths offered, in pixels.
pub const WIDTHS: [u8; 4] = [1, 2, 3, 4];
/// The dash pattern written for Dashed.
pub const DASH: &str = "5 5";
/// The declarations of a class made by New Class.
pub const NEW_CLASS: [(&str, &str); 2] = [("fill", "#e8f1fb"), ("stroke", "#3b6ea5")];
/// The color rows for the selected edges: label and the `linkStyle` property they set.
pub const EDGE_COLORS: [(&str, &str); 2] = [("Color", "stroke"), ("Text", "color")];

/// What the edge pickers were last filled from: the selected edges and their colors.
type EdgeSync = (Vec<usize>, Vec<Option<String>>);

pub struct StylePanel {
    viewer: WeakEntity<Viewer>,
    /// The class being edited.
    pub editing: Option<String>,
    /// One picker per [`COLORS`] row.
    pickers: Vec<Entity<ColorPickerState>>,
    /// One picker per [`EDGE_COLORS`] row, for the selected edges.
    edge_pickers: Vec<Entity<ColorPickerState>>,
    edge_sync: EdgeSync,
    /// Set while the pickers are being filled from the source, so they write nothing back.
    syncing: bool,
    _subscriptions: Vec<Subscription>,
}

/// `c` as `#rrggbb`, or `#rrggbbaa` when it is translucent.
pub fn hex(c: Hsla) -> String {
    let c = Rgba::from(c);
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let (r, g, b, a) = (byte(c.r), byte(c.g), byte(c.b), byte(c.a));
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

/// The last value class `name` gives `property`.
fn class_value(chart: &Flowchart, name: &str, property: &str) -> Option<String> {
    chart
        .classes
        .iter()
        .filter(|c| c.name == name)
        .flat_map(|c| &c.styles)
        .rfind(|s| s.property == property)
        .map(|s| s.value.clone())
}

/// The colors class `name` gives, in `COLORS` order; all `None` without a name.
fn class_colors(chart: &Flowchart, name: Option<&str>) -> Vec<Option<Hsla>> {
    COLORS
        .iter()
        .map(|(_, property)| {
            name.and_then(|n| class_value(chart, n, property))
                .and_then(|v| parse_color(&v))
                .map(paint::color)
        })
        .collect()
}

/// One class row of the panel.
struct ClassRow {
    name: String,
    /// Every selected node has the class.
    on: bool,
    fill: Option<Hsla>,
    stroke: Option<Hsla>,
}

/// What the panel shows, read from the chart without keeping it.
struct Shown {
    classes: Vec<ClassRow>,
    /// The edited class's line width and whether it is dashed.
    class_line: Option<(Option<String>, bool)>,
    /// The first selected edge's line width and whether it is dashed.
    edge_line: Option<(Option<String>, bool)>,
    edge_sync: EdgeSync,
}

impl Shown {
    fn of(chart: &Flowchart, nodes: &[String], edges: &[usize], editing: Option<&str>) -> Self {
        let mut seen = std::collections::HashSet::new();
        // The selected nodes, the first with each id, or `None` when one is gone.
        let picked: Option<Vec<_>> = {
            let mut by_id = std::collections::HashMap::new();
            for n in &chart.nodes {
                by_id.entry(n.id.as_str()).or_insert(n);
            }
            nodes
                .iter()
                .map(|id| by_id.get(id.as_str()).copied())
                .collect()
        };
        let swatch = |name: &str, property| {
            class_value(chart, name, property)
                .and_then(|v| parse_color(&v))
                .map(paint::color)
        };
        let classes = (chart.classes.iter())
            .filter(|c| seen.insert(c.name.as_str()))
            .map(|c| ClassRow {
                name: c.name.clone(),
                on: !nodes.is_empty()
                    && picked
                        .as_ref()
                        .is_some_and(|p| p.iter().all(|n| n.classes.contains(&c.name))),
                fill: swatch(&c.name, "fill"),
                stroke: swatch(&c.name, "stroke"),
            })
            .collect();
        let class_line = editing.map(|name| {
            (
                class_value(chart, name, "stroke-width"),
                class_value(chart, name, "stroke-dasharray").is_some(),
            )
        });
        let edge_line = edges.first().map(|&first| {
            (
                edge_value(chart, first, "stroke-width"),
                edge_value(chart, first, "stroke-dasharray").is_some(),
            )
        });
        Shown {
            classes,
            class_line,
            edge_line,
            edge_sync: StylePanel::edge_state(chart, edges),
        }
    }
}

/// The value edge `i` gives `property` in its `linkStyle`.
fn edge_value(chart: &Flowchart, i: usize, property: &str) -> Option<String> {
    chart
        .edges
        .get(i)?
        .styles
        .iter()
        .rfind(|s| s.property == property)
        .map(|s| s.value.clone())
}

impl StylePanel {
    pub fn new(viewer: WeakEntity<Viewer>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut pickers = Vec::new();
        let mut subscriptions = Vec::new();
        for (_, property) in COLORS {
            let picker = cx.new(|cx| ColorPickerState::new(window, cx));
            subscriptions.push(cx.subscribe_in(
                &picker,
                window,
                move |this, _, e: &ColorPickerEvent, window, cx| {
                    let ColorPickerEvent::Change(color) = e;
                    this.picked(property, *color, window, cx);
                },
            ));
            pickers.push(picker);
        }
        let mut edge_pickers = Vec::new();
        for (_, property) in EDGE_COLORS {
            let picker = cx.new(|cx| ColorPickerState::new(window, cx));
            subscriptions.push(cx.subscribe_in(
                &picker,
                window,
                move |this, _, e: &ColorPickerEvent, window, cx| {
                    let ColorPickerEvent::Change(color) = e;
                    if !this.syncing {
                        let value = color.map(hex);
                        this.set_edges(property, value.as_deref(), window, cx);
                    }
                },
            ));
            edge_pickers.push(picker);
        }
        Self {
            viewer,
            editing: None,
            pickers,
            edge_pickers,
            edge_sync: (Vec::new(), Vec::new()),
            syncing: false,
            _subscriptions: subscriptions,
        }
    }

    /// The color picker of each [`COLORS`] row.
    #[cfg(test)]
    pub fn pickers(&self) -> &[Entity<ColorPickerState>] {
        &self.pickers
    }

    /// The color picker of each [`EDGE_COLORS`] row.
    #[cfg(test)]
    pub fn edge_pickers(&self) -> &[Entity<ColorPickerState>] {
        &self.edge_pickers
    }

    /// Sets `property` of every selected edge's `linkStyle`, as one drawing change.
    pub fn set_edges(
        &mut self,
        property: &str,
        value: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.viewer
            .update(cx, |v, cx| {
                let src = v.doc.source.clone();
                let mut out = src.clone();
                for edge in v.selected_edges() {
                    if let Some(e) = edit::set_link_style(&out, edge, property, value) {
                        out = e.apply(&out);
                    }
                }
                if let Some(edit) = TextEdit::between(&src, &out) {
                    v.apply(edit, window, cx);
                }
            })
            .ok();
        cx.notify();
    }

    /// What the edge pickers show for `edges` of `chart`: the edge ids and the first edge's colors.
    fn edge_state(chart: &Flowchart, edges: &[usize]) -> EdgeSync {
        let colors = EDGE_COLORS
            .iter()
            .map(|(_, p)| edges.first().and_then(|&i| edge_value(chart, i, p)))
            .collect();
        (edges.to_vec(), colors)
    }

    /// Fills the edge pickers from the selected edges when they or their colors changed.
    fn sync_edges(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(viewer) = self.viewer.upgrade() else {
            return;
        };
        let state = {
            let v = viewer.read(cx);
            Self::edge_state(&v.doc.chart, &v.selected_edges())
        };
        if state == self.edge_sync {
            return;
        }
        self.syncing = true;
        for (picker, value) in self.edge_pickers.clone().iter().zip(&state.1) {
            let color = value.as_deref().and_then(parse_color).map(paint::color);
            picker.update(cx, |p, cx| match color {
                Some(c) => p.set_value(c, window, cx),
                None => p.clear_value(window, cx),
            });
        }
        self.syncing = false;
        self.edge_sync = state;
        cx.notify();
    }

    fn picked(
        &mut self,
        property: &str,
        color: Option<Hsla>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.syncing {
            return;
        }
        let value = color.map(hex);
        self.set(property, value.as_deref(), window, cx);
    }

    /// Sets `property` of the class being edited, as one drawing change.
    pub fn set(
        &mut self,
        property: &str,
        value: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self.editing.clone() else {
            return;
        };
        let property = property.to_owned();
        let value = value.map(str::to_owned);
        self.viewer
            .update(cx, |v, cx| {
                let edit = edit::set_class_style(&v.doc.source, &name, &property, value.as_deref());
                if let Some(edit) = edit {
                    v.apply(edit, window, cx);
                }
            })
            .ok();
        cx.notify();
    }

    /// Edits class `name`, filling the pickers from its declarations.
    pub fn edit(&mut self, name: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(viewer) = self.viewer.upgrade() else {
            return;
        };
        let colors = class_colors(&viewer.read(cx).doc.chart, name.as_deref());
        self.edit_with(name, colors, window, cx);
    }

    /// Edits class `name` of `chart`; for the viewer, which cannot be read while it updates.
    pub(crate) fn edit_in(
        &mut self,
        name: Option<String>,
        chart: &Flowchart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let colors = class_colors(chart, name.as_deref());
        self.edit_with(name, colors, window, cx);
    }

    /// Edits class `name`, filling the pickers with `colors`, in `COLORS` order.
    fn edit_with(
        &mut self,
        name: Option<String>,
        colors: Vec<Option<Hsla>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing = name;
        self.syncing = true;
        for (picker, color) in self.pickers.clone().iter().zip(colors) {
            picker.update(cx, |p, cx| match color {
                Some(c) => p.set_value(c, window, cx),
                None => p.clear_value(window, cx),
            });
        }
        self.syncing = false;
        cx.notify();
    }

    /// Gives the selected nodes class `name`, or takes it off them.
    pub fn toggle(&mut self, name: &str, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = name.to_owned();
        self.viewer
            .update(cx, |v, cx| {
                let nodes = v.selected_nodes();
                let ids: Vec<&str> = nodes.iter().map(String::as_str).collect();
                let src = &v.doc.source;
                let edit = if on {
                    edit::apply_class(src, &ids, &name)
                } else {
                    edit::remove_class(src, &ids, &name)
                };
                if let Some(edit) = edit {
                    v.apply(edit, window, cx);
                }
            })
            .ok();
        cx.notify();
    }

    /// Defines a new class, gives it to the selected nodes, and edits it, as one change.
    pub fn new_class(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self
            .viewer
            .update(cx, |v, cx| {
                let src = v.doc.source.clone();
                let name = edit::fresh_class_name(&src);
                let mut out = src.clone();
                for (property, value) in NEW_CLASS {
                    if let Some(e) = edit::set_class_style(&out, &name, property, Some(value)) {
                        out = e.apply(&out);
                    }
                }
                let nodes = v.selected_nodes();
                let ids: Vec<&str> = nodes.iter().map(String::as_str).collect();
                if let Some(e) = edit::apply_class(&out, &ids, &name) {
                    out = e.apply(&out);
                }
                if let Some(edit) = TextEdit::between(&src, &out) {
                    v.apply(edit, window, cx);
                }
                name
            })
            .ok()
        else {
            return;
        };
        self.edit(Some(name), window, cx);
    }
}

impl Render for StylePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(viewer) = self.viewer.upgrade() else {
            return div();
        };
        // Read what the panel shows while the chart is borrowed, rather than cloning it.
        let shown = {
            let v = viewer.read(cx);
            Shown::of(
                &v.doc.chart,
                &v.selected_nodes(),
                &v.selected_edges(),
                self.editing.as_deref(),
            )
        };
        // The pickers can't be set while rendering; refill them right after.
        if shown.edge_sync != self.edge_sync {
            cx.defer_in(window, |this, window, cx| this.sync_edges(window, cx));
        }
        let rule = cx.theme().border;
        let rows = shown.classes.iter().enumerate().map(|(i, row)| {
            let ClassRow {
                name,
                on,
                fill,
                stroke,
            } = row;
            let (on, fill, stroke) = (*on, *fill, *stroke);
            let editing = self.editing.as_deref() == Some(name.as_str());
            let (toggle_name, edit_name) = (name.clone(), name.clone());
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div().debug_selector(|| format!("class-{i}")).child(
                        Checkbox::new(("class", i))
                            .checked(on)
                            .label(name.clone())
                            .on_click(cx.listener(move |this, checked: &bool, window, cx| {
                                this.toggle(&toggle_name, *checked, window, cx);
                            })),
                    ),
                )
                .child(
                    div()
                        .size(px(14.0))
                        .rounded_sm()
                        .border_2()
                        .border_color(stroke.unwrap_or(rule))
                        .when_some(fill, |d, f| d.bg(f)),
                )
                .child(div().flex_1())
                .child(
                    div().debug_selector(|| format!("edit-class-{i}")).child(
                        Button::new(("edit-class", i))
                            .ghost()
                            .compact()
                            .label("Edit")
                            .selected(editing)
                            .toggled(editing)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.edit(Some(edit_name.clone()), window, cx);
                            })),
                    ),
                )
        });
        let mut panel = div()
            .id("styles")
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .size_full()
            .overflow_y_scroll()
            .text_sm()
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child("Classes"),
            )
            .children(rows)
            .child(
                div().debug_selector(|| "new-class".into()).child(
                    Button::new("new-class")
                        .ghost()
                        .compact()
                        .label("New Class")
                        .on_click(cx.listener(|this, _, window, cx| this.new_class(window, cx))),
                ),
            );
        if let (Some(name), Some((width, dashed))) = (self.editing.clone(), shown.class_line) {
            let colors = COLORS
                .iter()
                .zip(&self.pickers)
                .map(|(&(label, _), picker)| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(label)
                        .child(ColorPicker::new(picker))
                });
            let widths = WIDTHS.iter().map(|&w| {
                let value = format!("{w}px");
                let on = width.as_deref() == Some(value.as_str());
                div().debug_selector(move || format!("width-{w}")).child(
                    Button::new(("width", usize::from(w)))
                        .compact()
                        .outline()
                        .label(w.to_string())
                        .selected(on)
                        .toggled(on)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set("stroke-width", Some(&value), window, cx);
                        })),
                )
            });
            let dashes = [("Solid", None), ("Dashed", Some(DASH))].map(|(label, value)| {
                div().debug_selector(move || label.to_lowercase()).child(
                    Button::new(label)
                        .compact()
                        .outline()
                        .label(label)
                        .selected(dashed == value.is_some())
                        .toggled(dashed == value.is_some())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set("stroke-dasharray", value, window, cx);
                        })),
                )
            });
            panel = panel
                .child(div().h(px(1.0)).bg(rule))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(format!("Class {name}")),
                )
                .children(colors)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child("Width")
                        .child(div().flex().flex_row().gap_1().children(widths)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child("Line")
                        .child(div().flex().flex_row().gap_1().children(dashes)),
                );
        }
        if let Some((width, dashed)) = shown.edge_line {
            let colors = EDGE_COLORS
                .iter()
                .zip(&self.edge_pickers)
                .map(|(&(label, _), picker)| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(label)
                        .child(ColorPicker::new(picker))
                });
            let widths = WIDTHS.iter().map(|&w| {
                let value = format!("{w}px");
                let on = width.as_deref() == Some(value.as_str());
                div()
                    .debug_selector(move || format!("edge-width-{w}"))
                    .child(
                        Button::new(("edge-width", usize::from(w)))
                            .compact()
                            .outline()
                            .label(w.to_string())
                            .selected(on)
                            .toggled(on)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.set_edges("stroke-width", Some(&value), window, cx);
                            })),
                    )
            });
            let dashes = [("Solid", None), ("Dashed", Some(DASH))].map(|(label, value)| {
                let id = format!("edge-{}", label.to_lowercase());
                div().debug_selector(move || id).child(
                    Button::new(("edge-dash", usize::from(value.is_some())))
                        .compact()
                        .outline()
                        .label(label)
                        .selected(dashed == value.is_some())
                        .toggled(dashed == value.is_some())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_edges("stroke-dasharray", value, window, cx);
                        })),
                )
            });
            let count = shown.edge_sync.0.len();
            let title = if count == 1 {
                "Edge".to_owned()
            } else {
                format!("{count} Edges")
            };
            panel = panel
                .child(div().h(px(1.0)).bg(rule))
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                .children(colors)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child("Width")
                        .child(div().flex().flex_row().gap_1().children(widths)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child("Line")
                        .child(div().flex().flex_row().gap_1().children(dashes)),
                );
        }
        div().size_full().child(panel)
    }
}
