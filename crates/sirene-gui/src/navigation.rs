//! Moving around the drawing: fitting on open, zooming to the selection, panning with the
//! arrow keys, and selecting by keyboard (GUISHE-8).

use gpui::{Context, PinchEvent, Pixels, Point, ScrollEvent, Size, Window, point, px};
use sirene_core::scene::{Owner, Pt, Scene};

use crate::drawing::Item;
use crate::settings::{self, Scroll};
use crate::viewer::{MAX_ZOOM, MIN_ZOOM, Viewer, place};
use crate::{Pan, SelectAll, SelectNext, SelectPrevious, ZoomIn, ZoomOut, ZoomToSelection};

/// How much one ZoomIn or ZoomOut zooms.
const ZOOM_STEP: f32 = 1.25;
/// Room left around the selection by ZoomToSelection, in screen pixels, inside the frame
/// (`viewer::PAD`), so 40px in all from the edges of the drawing area.
const MARGIN: f32 = 24.0;
/// ZoomToSelection never zooms past this.
pub const SELECTION_ZOOM: f32 = 2.0;
/// How far an arrow key pans, and with shift.
pub const PAN_STEP: f32 = 40.0;
pub const PAN_FAR: f32 = 200.0;

impl Viewer {
    /// The pan that puts scene point `c` at window position `at`, at `zoom`.
    fn pan_to(&mut self, c: Pt, at: Point<Pixels>, zoom: f32, window: &Window) -> Point<Pixels> {
        let scene = self.scene(window);
        at - place(&scene, zoom, Point::default(), self.frame()).map(c)
    }

    /// Zooms by `factor`, keeping what is drawn at window position `at` there (GUISHE-2).
    pub(crate) fn zoom_by(
        &mut self,
        factor: f32,
        at: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        // Also when it is not a number.
        if (zoom - self.zoom).abs() > 0.0 {
            let c = self.placement(window).unmap(at);
            self.pan = self.pan_to(c, at, zoom, window);
            self.set_zoom(zoom, cx);
        }
    }

    pub(crate) fn zoom_in(&mut self, _: &ZoomIn, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(ZOOM_STEP, self.frame().center(), window, cx);
    }

    pub(crate) fn zoom_out(&mut self, _: &ZoomOut, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(1.0 / ZOOM_STEP, self.frame().center(), window, cx);
    }

    /// Pans, or zooms at the pointer, with the secondary modifier or as the `scroll` setting says
    /// (GUISHE-10).
    pub(crate) fn scroll(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let delta = e.delta.pixel_delta(px(20.0));
        let zooms = settings::config(cx).scroll == Scroll::Zoom;
        if e.modifiers.secondary(cx) != zooms {
            let factor = (-f32::from(delta.y) / 200.0).exp();
            self.zoom_by(factor, e.position, window, cx);
        } else {
            self.pan += delta;
            cx.notify();
        }
    }

    pub(crate) fn pinch(&mut self, e: &PinchEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(1.0 + e.delta, e.position, window, cx);
    }

    /// The scene box around everything drawn for `items`.
    fn scene_bounds(&mut self, items: &[Item], window: &Window) -> Option<(Pt, Pt)> {
        let scene = self.scene(window);
        scene.bounds_of(&self.owners(items))
    }

    /// Zooms `scene` to fit a drawing area of `view` when it is larger, the first time the area
    /// is known after a document is shown; smaller drawings stay at 100%. Returns the zoom and
    /// pan to draw with.
    pub(crate) fn fit_on_open(
        &mut self,
        scene: &Scene,
        view: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> (f32, Point<Pixels>) {
        if self.fit_pending && view.width > px(0.0) && view.height > px(0.0) {
            self.fit_pending = false;
            let fit =
                (f32::from(view.width) / scene.width).min(f32::from(view.height) / scene.height);
            if fit < 1.0 {
                log::debug!("fitting the drawing at {:.0}%", fit * 100.0);
                self.pan = Point::default();
                self.set_zoom(fit, cx);
            }
        }
        (self.zoom, self.pan)
    }

    /// Zooms and pans so the selection fills the drawing area, up to 200%.
    pub(crate) fn zoom_to_selection(
        &mut self,
        _: &ZoomToSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.selection.clone();
        let Some((lo, hi)) = self.scene_bounds(&items, window) else {
            return;
        };
        let view = self.frame();
        let room = |side: Pixels| (f32::from(side) - 2.0 * MARGIN).max(1.0);
        let zoom = (room(view.size.width) / (hi.x - lo.x).max(1.0))
            .min(room(view.size.height) / (hi.y - lo.y).max(1.0))
            .clamp(MIN_ZOOM, SELECTION_ZOOM.min(MAX_ZOOM));
        let mid = Pt::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
        self.pan = self.pan_to(mid, view.center(), zoom, window);
        self.set_zoom(zoom, cx);
    }

    /// Pans so `item` is in the middle of the drawing area, when any of it is outside.
    pub fn reveal(&mut self, item: &Item, window: &Window, cx: &mut Context<Self>) {
        let Some((lo, hi)) = self.item_bounds(item, window) else {
            return;
        };
        let view = self.frame();
        let (vlo, vhi) = (
            view.origin,
            view.origin + point(view.size.width, view.size.height),
        );
        if lo.x >= vlo.x && lo.y >= vlo.y && hi.x <= vhi.x && hi.y <= vhi.y {
            return;
        }
        let Some((lo, hi)) = self.scene_bounds(std::slice::from_ref(item), window) else {
            return;
        };
        let mid = Pt::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
        self.pan = self.pan_to(mid, view.center(), self.zoom, window);
        cx.notify();
    }

    /// Moves the drawing, leaving the keys to the label field while it is open.
    pub(crate) fn pan_action(&mut self, pan: &Pan, _: &mut Window, cx: &mut Context<Self>) {
        if self.label.is_some() {
            cx.propagate();
            return;
        }
        self.pan += point(px(pan.x), px(pan.y));
        cx.notify();
    }

    /// Selects every node, then every edge.
    pub(crate) fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        if self.label.is_some() {
            cx.propagate();
            return;
        }
        // Sequence diagrams, mindmaps, timelines, and lists of items have their own items
        // (WYSIWY-21, WYSIWY-26..28).
        let items = match self.scene_items() {
            Some(scene) => scene.all(),
            None => {
                let chart = &self.doc.chart;
                (chart.nodes.iter().map(|n| Item::Node(n.id.clone())))
                    .chain((0..chart.edges.len()).map(Item::Edge))
                    .collect()
            }
        };
        self.select(items, cx);
    }

    /// Selects the node `step` after the last selected one, in source order, wrapping around,
    /// and brings it into view.
    fn select_step(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.label.is_some() {
            cx.propagate();
            return;
        }
        let nodes = match self.scene_items() {
            Some(scene) => scene.nodes(),
            None => (self.doc.chart.nodes.iter())
                .map(|n| Item::Node(n.id.clone()))
                .collect(),
        };
        let n = nodes.len();
        if n == 0 {
            return;
        }
        // A node's scene owner numbers it among `nodes`.
        let current = self
            .owners(&self.selection)
            .into_iter()
            .rev()
            .find_map(|o| match o {
                Owner::Node(k) => Some(k),
                _ => None,
            });
        let next = match current {
            Some(k) => (k as isize + step).rem_euclid(n as isize) as usize,
            None if step > 0 => 0,
            None => n - 1,
        };
        let Some(item) = nodes.into_iter().nth(next) else {
            return;
        };
        self.select(vec![item.clone()], cx);
        self.reveal(&item, window, cx);
    }

    pub(crate) fn select_next(
        &mut self,
        _: &SelectNext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_step(1, window, cx);
    }

    pub(crate) fn select_previous(
        &mut self,
        _: &SelectPrevious,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_step(-1, window, cx);
    }
}
