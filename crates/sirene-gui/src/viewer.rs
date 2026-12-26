//! A window's document: the source pane beside the drawing (GUISHE-2, WYSIWY-1..6).

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::base::input::{Diagnostic, DiagnosticSeverity};
use gpui::component::input::{
    self as text, Editor, EditorState, Escape, Input, InputEvent, Position, RopeExt, TabSize,
};
use gpui::component::menu::{AppMenuBar, ContextMenuExt};
use gpui::component::resizable::{ResizableState, h_resizable, resizable_panel};
use gpui::component::{ActiveTheme, Theme as KitTheme, ThemeMode};
use gpui::{
    Action, App, Bounds, Context, Entity, ExternalPaths, FocusHandle, Focusable, MouseButton,
    Pixels, Point, PromptLevel, Render, Subscription, Task, Window, WindowAppearance, canvas, div,
    prelude::*, px,
};
use sirene_core::Severity;
use sirene_core::scene::{Scene, Theme};

use crate::document::{Disk, Document};
use crate::drawing::{Drag, Item, LabelEdit};
use crate::menu_bar::{self, MenuState};
use crate::paint::{self, Metrics, Placement};
use crate::settings::{self, Config, FontChoice, Settings};
use crate::styles::StylePanel;
use crate::{
    About, ActualSize, CloseWindow, Find, FitWindow, NextDiagram, Open, PreviousDiagram, Redo,
    Reload, Replace, Save, SaveAs, SelectAll, ToggleFullScreen, ToggleSource, ToggleStyles, Undo,
};
use gpui::base::Disableable;
use gpui::component::button::{Button, ButtonVariants};

/// How often the file is checked for changes.
pub const POLL: Duration = Duration::from_millis(500);
pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 8.0;
/// The width of the styles panel (WYSIWY-17).
const STYLES_WIDTH: f32 = 240.0;
/// The status bar's height, the same with or without the diagram switcher (GUISHE-7).
const STATUS_HEIGHT: f32 = 32.0;

pub struct Viewer {
    pub doc: Document,
    /// The source pane's editor.
    pub source: Entity<EditorState>,
    pub show_source: bool,
    /// The source pane's width, in pixels, as last dragged (GUISHE-11).
    pub source_width: f32,
    panes: Entity<ResizableState>,
    pub zoom: f32,
    /// Offset of the drawing from its resting place.
    pub pan: Point<Pixels>,
    pub dark: bool,
    /// Selected nodes and edges, in selection order (WYSIWY-9).
    pub selection: Vec<Item>,
    /// The open label field (WYSIWY-10).
    pub label: Option<LabelEdit>,
    pub(crate) drag: Option<Drag>,
    /// The subgraph the right-click menu was opened on (WYSIWY-16).
    pub menu_subgraph: Option<String>,
    /// The styles panel beside the drawing, and whether it is shown (WYSIWY-17).
    pub styles: Entity<StylePanel>,
    pub show_styles: bool,
    /// The settings, as last applied to the window.
    config: Config,
    /// Fit the drawing once the drawing area is known (GUISHE-8).
    pub(crate) fit_pending: bool,
    /// The outcome of the last export or copy, shown in the status bar until the document
    /// changes (GUISHE-9).
    pub notice: Option<String>,
    /// The menus drawn in the window, where the platform has no menu bar (GUISHE-12).
    pub menu_bar: Option<Entity<AppMenuBar>>,
    /// What the menus last showed of this window.
    pub(crate) menu_state: MenuState,
    scene: Option<Rc<Scene>>,
    /// The shape bar's icons, in the current theme (WYSIWY-15).
    icons: Option<Rc<Vec<Scene>>>,
    /// The drawing area from the last paint.
    pub(crate) viewport: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
    pub(crate) drawing_focus: FocusHandle,
    _watch: Task<()>,
    _subscriptions: Vec<Subscription>,
}

/// Room kept between the drawing and the edges of the drawing area, in screen pixels (GUISHE-2).
pub const PAD: f32 = 16.0;

/// The part of drawing area `area` a drawing is placed in: `PAD` in from each edge, and below
/// the shape bar when it is shown (GUISHE-2).
pub(crate) fn frame(area: Bounds<Pixels>, shape_bar: bool) -> Bounds<Pixels> {
    let top = if shape_bar {
        crate::shape_bar::CLEARANCE
    } else {
        PAD
    };
    let width = (area.size.width - px(2.0 * PAD)).max(px(1.0));
    let height = (area.size.height - px(top + PAD)).max(px(1.0));
    Bounds::new(
        area.origin + Point::new(px(PAD), px(top)),
        gpui::size(width, height),
    )
}

/// Where a drawing lands in `bounds`: centered when it fits, else at the top left, then moved
/// by `pan`.
pub(crate) fn place(
    scene: &Scene,
    zoom: f32,
    pan: Point<Pixels>,
    bounds: Bounds<Pixels>,
) -> Placement {
    let free_x = (bounds.size.width - px(scene.width * zoom)).max(px(0.0));
    let free_y = (bounds.size.height - px(scene.height * zoom)).max(px(0.0));
    Placement {
        origin: bounds.origin + Point::new(free_x / 2.0, free_y / 2.0) + pan,
        zoom,
    }
}

fn is_dark(a: WindowAppearance) -> bool {
    matches!(a, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

/// Whether `window` draws dark: the Appearance setting, or the system's appearance.
fn effective_dark(window: &Window, cx: &App) -> bool {
    settings::config(cx)
        .appearance
        .is_dark(is_dark(window.appearance()))
}

/// Sets what the settings say of the source pane, other than its font (GUISHE-10).
fn configure(
    source: &mut EditorState,
    config: &Config,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) {
    source.set_line_number(config.line_numbers, window, cx);
    source.set_soft_wrap(config.wrap, window, cx);
    let tab_size = config.tab_size;
    source.set_tab_size(
        TabSize {
            tab_size,
            hard_tabs: false,
        },
        cx,
    );
}

impl Viewer {
    pub fn new(doc: Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = doc.source.clone();
        let highlighter = crate::highlight::factory(doc.lang());
        let lang = doc.lang();
        let source = cx.new(|cx| {
            let mut state = EditorState::new(window, cx).default_value(text);
            state.set_highlighter_factory(highlighter, cx);
            crate::assist::install(&mut state, lang);
            configure(&mut state, &settings::config(cx).clone(), window, cx);
            state
        });
        let edits = cx.subscribe_in(&source, window, |v, _, e: &InputEvent, window, cx| {
            if let InputEvent::Change = e {
                v.edited(window, cx);
            }
        });
        let appearance = cx.observe_window_appearance(window, |v, window, cx| {
            v.set_dark(effective_dark(window, cx), cx);
        });
        // The window follows the app's settings (GUISHE-10).
        let chosen = cx.observe_global_in::<Settings>(window, |v, window, cx| {
            if v.config != *settings::config(cx) {
                v.set_config(settings::config(cx).clone(), window, cx);
            }
            v.sync_menus(window, cx);
        });
        let resized = cx.observe_window_bounds(window, |v, window, cx| {
            let size = window.window_bounds().get_bounds().size;
            let size = (f32::from(size.width), f32::from(size.height));
            settings::remember(cx, |s| s.window = Some(size));
            v.sync_menus(window, cx);
        });
        // The menus follow the window, and the platform's the last window used (GUISHE-12).
        let me = cx.entity();
        let changed = cx.observe_in(&me, window, |v, _, window, cx| v.sync_menus(window, cx));
        let activated = cx.observe_window_activation(window, |v, window, cx| {
            if window.is_window_active() {
                menu_bar::set_front(cx.entity_id(), cx);
                // A window's own bar shows its state already, and may have a menu open.
                if v.menu_bar.is_none() {
                    v.set_menus(cx);
                }
            }
        });
        let watch = cx.spawn_in(window, async move |this, cx| {
            while this
                .update_in(cx, |v, window, cx| v.poll(window, cx))
                .is_ok()
            {
                cx.background_executor().timer(POLL).await;
            }
        });
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |v, cx| v.should_close(window, cx))
                .unwrap_or(true)
        });
        source.update(cx, |s, cx| s.focus(window, cx));
        // The keyboard does not go to a hidden source pane.
        let handle = source.read(cx).focus_handle(cx);
        let hidden = cx.on_focus(&handle, window, |v, window, cx| {
            if !v.show_source {
                window.focus(&v.drawing_focus, cx);
            }
        });
        let dark = effective_dark(window, cx);
        KitTheme::change(theme_mode(dark), Some(window), cx);
        let remembered = settings::state(cx);
        let show_source = remembered.show_source;
        // A pane remembered from a wider window still leaves room for the drawing.
        let source_width = settings::source_width_in(
            remembered.source_width,
            f32::from(window.viewport_size().width),
        );
        let panes = cx.new(|_| ResizableState::default());
        let me = cx.entity().downgrade();
        let styles = cx.new(|cx| StylePanel::new(me, window, cx));
        let mut viewer = Self {
            doc,
            source,
            show_source,
            source_width,
            panes,
            zoom: 1.0,
            pan: Point::default(),
            dark,
            selection: Vec::new(),
            label: None,
            drag: None,
            menu_subgraph: None,
            styles,
            show_styles: false,
            config: settings::config(cx).clone(),
            fit_pending: true,
            notice: None,
            menu_bar: None,
            menu_state: MenuState::default(),
            scene: None,
            icons: None,
            viewport: Rc::default(),
            focus: cx.focus_handle(),
            drawing_focus: cx.focus_handle(),
            _watch: watch,
            _subscriptions: vec![
                edits, hidden, appearance, chosen, resized, changed, activated,
            ],
        };
        viewer.refresh(window, cx);
        // A new window is the one in front. Its bar is built with the menus set for it.
        menu_bar::set_front(cx.entity_id(), cx);
        viewer.menu_state = viewer.menus_now(window, cx);
        viewer.set_menus(cx);
        viewer.menu_bar = menu_bar::IN_WINDOW_MENUS.then(|| AppMenuBar::new(cx));
        viewer
    }

    /// What the menus are to show of this window (GUISHE-12).
    fn menus_now(&self, window: &Window, cx: &App) -> MenuState {
        // Asked at every change of the view, so nothing here may parse the document.
        let flowchart = self.doc.takes_shapes();
        MenuState {
            source: self.show_source,
            styles: self.show_styles,
            full_screen: window.is_fullscreen(),
            more_diagrams: self.doc.block_info().is_some_and(|(_, count, _)| count > 1),
            direction: flowchart.then_some(self.doc.chart.direction),
            ..MenuState::of_settings(cx)
        }
    }

    /// Updates the menus when what they show of this window has changed.
    fn sync_menus(&mut self, window: &Window, cx: &mut Context<Self>) {
        let now = self.menus_now(window, cx);
        if self.menu_state != now {
            self.menu_state = now;
            self.set_menus(cx);
        }
    }

    /// Sets this window's menu bar, or the platform's when it follows this window.
    fn set_menus(&self, cx: &mut Context<Self>) {
        if menu_bar::IN_WINDOW_MENUS || menu_bar::is_front(cx.entity_id(), cx) {
            menu_bar::set(&self.menu_state, cx);
        }
        if let Some(bar) = &self.menu_bar {
            bar.update(cx, |bar, cx| bar.reload(cx));
        }
    }

    /// Takes the editor's text after an edit (WYSIWY-2).
    pub(crate) fn edited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.source.read(cx).value().to_string();
        if self.doc.set_source(text) {
            self.refresh(window, cx);
        }
    }

    /// Redraws after the document changed: drawing, diagnostics, and title.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scene = None;
        self.notice = None;
        self.prune();
        let (problems, source) = (&self.doc.problems, &self.doc.source);
        self.source.update(cx, |s, cx| {
            let text = s.text().clone();
            if let Some(set) = s.diagnostics_mut() {
                set.reset(&text);
                for p in problems {
                    let range = underline(source, p.range.clone());
                    let start = text.offset_to_position(range.start);
                    let mut end = text.offset_to_position(range.end);
                    if end == start {
                        end.character += 1;
                    }
                    let severity = match p.severity {
                        Severity::Error => DiagnosticSeverity::Error,
                        _ => DiagnosticSeverity::Warning,
                    };
                    set.push(
                        Diagnostic::new(start..end, p.message.clone()).with_severity(severity),
                    );
                }
            }
            cx.notify();
        });
        window.set_window_title(&self.doc.title());
        cx.notify();
    }

    /// Puts the document's text in the editor, keeping the cursor line where it still exists.
    fn load_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.doc.source.clone();
        let highlighter = crate::highlight::factory(self.doc.lang());
        let lang = self.doc.lang();
        self.source.update(cx, |s, cx| {
            // A new document or block may be in another language.
            s.set_highlighter_factory(highlighter, cx);
            crate::assist::install(s, lang);
            if s.value().as_ref() == text {
                return;
            }
            let line = s.cursor_position().line;
            s.set_value(text, window, cx);
            let last = s.text().lines_len().saturating_sub(1) as u32;
            s.set_cursor_position(Position::new(line.min(last), 0), window, cx);
        });
        self.refresh(window, cx);
    }

    /// Checks the file for changes (WYSIWY-5).
    pub fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let conflicted = self.doc.disk_changed;
        match self.doc.poll() {
            // A conflict that went away changes the status bar.
            Disk::Unchanged if conflicted != self.doc.disk_changed => cx.notify(),
            Disk::Unchanged => {}
            Disk::Reloaded => self.load_source(window, cx),
            Disk::Included => self.refresh(window, cx),
            Disk::Conflict => cx.notify(),
        }
    }

    /// Shows `doc` in place of the current document.
    pub fn set_document(&mut self, doc: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.doc = doc;
        self.show_fresh(window, cx);
    }

    /// Starts over on the diagram the document shows: no selection, fitted.
    fn show_fresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom = 1.0;
        self.pan = Point::default();
        self.selection.clear();
        self.label = None;
        self.fit_pending = true;
        self.load_source(window, cx);
    }

    /// Shows diagram block `i` of a Markdown file (WYSIWY-20).
    pub fn show_block(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.doc.show_block(i) {
            log::debug!("showing diagram {} of {}", i + 1, self.doc.name());
            self.show_fresh(window, cx);
        }
    }

    /// Shows the next (or with `back`, the previous) block of a Markdown file, wrapping around.
    fn step_block(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((n, count, _)) = self.doc.block_info() else {
            return;
        };
        let i = if back {
            (n + count - 2) % count
        } else {
            n % count
        };
        self.show_block(i, window, cx);
    }

    /// For a Markdown file with a block: previous and next buttons (disabled for one block)
    /// around `Diagram N of M (line L)`.
    fn block_switcher(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (n, count, line) = self.doc.block_info()?;
        let step = |id: &'static str, label: &'static str, back: bool| {
            div().debug_selector(move || id.to_owned()).child(
                Button::new(id)
                    .ghost()
                    .compact()
                    .label(label)
                    .disabled(count < 2)
                    .on_click(cx.listener(move |v, _, window, cx| v.step_block(back, window, cx))),
            )
        };
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(step("previous-diagram", "<", true))
                .child(if line == 0 {
                    // A Visio drawing's pages have no line.
                    format!("Page {n} of {count}")
                } else {
                    format!("Diagram {n} of {count} (line {line})")
                })
                .child(step("next-diagram", ">", false)),
        )
    }

    fn next_diagram(&mut self, _: &NextDiagram, window: &mut Window, cx: &mut Context<Self>) {
        self.step_block(false, window, cx);
    }

    fn previous_diagram(
        &mut self,
        _: &PreviousDiagram,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.step_block(true, window, cx);
    }

    pub fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        if dark != self.dark {
            self.dark = dark;
            self.scene = None;
            self.icons = None;
            KitTheme::change(theme_mode(dark), None, cx);
            cx.notify();
        }
    }

    /// Applies changed settings: the colors, the drawing's font, and the source pane.
    fn set_config(&mut self, config: Config, window: &mut Window, cx: &mut Context<Self>) {
        self.set_dark(effective_dark(window, cx), cx);
        if self.config.diagram_font != config.diagram_font {
            self.scene = None;
        }
        self.source
            .update(cx, |s, cx| configure(s, &config, window, cx));
        self.config = config;
        cx.notify();
    }

    /// The font chosen for the drawing and its exports.
    pub(crate) fn diagram_font(&self) -> &FontChoice {
        &self.config.diagram_font
    }

    /// The colors drawn with, at the default text size.
    fn colors(&self) -> Theme {
        if self.dark { Theme::DARK } else { Theme::LIGHT }
    }

    /// The theme of the drawing, at the chosen text size.
    pub fn theme(&self) -> Theme {
        self.theme_in(self.dark)
    }

    /// The light or dark theme at the chosen text size.
    pub(crate) fn theme_in(&self, dark: bool) -> Theme {
        let theme = if dark { Theme::DARK } else { Theme::LIGHT };
        match self.diagram_font().size {
            Some(size) => theme.with_font_size(size),
            None => theme,
        }
    }

    /// The font the drawing's text is measured and painted in.
    fn drawing_font(&self, window: &Window) -> gpui::Font {
        let mut font = window.text_style().font();
        if let Some(family) = &self.diagram_font().family {
            font.family = family.clone().into();
        }
        font
    }

    /// The drawing, built on first use after a change.
    pub fn scene(&mut self, window: &Window) -> Rc<Scene> {
        let theme = self.theme();
        if let Some(scene) = &self.scene {
            return scene.clone();
        }
        let metrics = Metrics {
            window,
            font: self.drawing_font(window),
        };
        let scene = match self.doc.scene(&metrics, &theme) {
            Ok(scene) => scene,
            Err(error) => {
                let error = error.context("cannot draw the document");
                log::error!("{}", error.report());
                self.notice = Some(error.report());
                crate::document::error_scene(&error, &theme)
            }
        };
        let scene = Rc::new(scene);
        self.scene = Some(scene.clone());
        scene
    }

    /// The shape bar's icons, built on first use after the theme changes.
    fn icons(&mut self, window: &Window) -> Rc<Vec<Scene>> {
        let theme = self.colors();
        self.icons
            .get_or_insert_with(|| {
                let metrics = Metrics {
                    window,
                    font: window.text_style().font(),
                };
                Rc::new(crate::shape_bar::icons(&theme, &metrics))
            })
            .clone()
    }

    pub fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        // A NaN zoom would stick, as every later zoom scales it.
        if !zoom.is_finite() {
            return;
        }
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        cx.notify();
    }

    fn actual_size(&mut self, _: &ActualSize, _: &mut Window, cx: &mut Context<Self>) {
        self.pan = Point::default();
        self.set_zoom(1.0, cx);
    }

    /// Whether the shape bar is shown: for the diagrams whose nodes take shapes, Mermaid
    /// flowcharts (WYSIWY-15).
    pub fn shows_shape_bar(&self) -> bool {
        self.doc.takes_shapes()
    }

    /// The part of the last painted drawing area the drawing is placed in (GUISHE-2).
    pub fn frame(&self) -> Bounds<Pixels> {
        frame(self.viewport.get(), self.shows_shape_bar())
    }

    /// Zooms so the whole drawing fits the last painted drawing area.
    fn fit_window(&mut self, _: &FitWindow, window: &mut Window, cx: &mut Context<Self>) {
        let scene = self.scene(window);
        let view = self.frame().size;
        if scene.width > 0.0 && scene.height > 0.0 && view.width > px(0.0) {
            let fit =
                (f32::from(view.width) / scene.width).min(f32::from(view.height) / scene.height);
            self.pan = Point::default();
            self.set_zoom(fit, cx);
        }
    }

    /// Re-reads the file, asking first when that would drop unsaved edits.
    pub(crate) fn reload(&mut self, _: &Reload, window: &mut Window, cx: &mut Context<Self>) {
        // An Untitled document has no file to re-read, so nothing to ask about.
        if self.doc.path.is_none() {
            return;
        }
        if !self.doc.is_edited() {
            self.reload_now(window, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Discard your changes to {}?", self.doc.name()),
            Some("Reload replaces them with the file's text."),
            &["Reload", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| match answer.await {
            Ok(0) => {
                log::debug!("reload: discarding unsaved edits");
                let _ = this.update_in(cx, |v, window, cx| v.reload_now(window, cx));
            }
            Ok(_) => log::debug!("reload cancelled"),
            Err(error) => {
                let error = sirene_core::Error::with_source("reload confirmation failed", error);
                let _ = this.update(cx, |v, cx| v.report_error(error, cx));
            }
        })
        .detach();
    }

    fn reload_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.doc.reload();
        self.load_source(window, cx);
    }

    fn toggle_source(&mut self, _: &ToggleSource, window: &mut Window, cx: &mut Context<Self>) {
        self.show_source = !self.show_source;
        let shown = self.show_source;
        settings::remember(cx, |s| s.show_source = shown);
        settings::save(cx);
        if self.show_source {
            self.source.update(cx, |s, cx| s.focus(window, cx));
        } else {
            window.focus(&self.drawing_focus, cx);
        }
        cx.notify();
    }

    fn toggle_styles(&mut self, _: &ToggleStyles, window: &mut Window, cx: &mut Context<Self>) {
        self.show_styles = !self.show_styles;
        // Opening the panel edits the first class of the selection, if any (WYSIWY-17).
        if self.show_styles {
            let first = self
                .selected_nodes()
                .iter()
                .find_map(|id| self.doc.chart.node(id)?.classes.first().cloned());
            if first.is_some() {
                let chart = &self.doc.chart;
                self.styles
                    .update(cx, |p, cx| p.edit_in(first, chart, window, cx));
            }
        }
        cx.notify();
    }

    fn toggle_full_screen(
        &mut self,
        _: &ToggleFullScreen,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.toggle_fullscreen();
    }

    fn find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        self.search(false, window, cx);
    }

    fn replace(&mut self, _: &Replace, window: &mut Window, cx: &mut Context<Self>) {
        self.search(true, window, cx);
    }

    /// Opens the source pane's search, showing the pane first when it is hidden (GUISHE-12).
    fn search(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.show_source {
            self.toggle_source(&ToggleSource, window, cx);
        }
        self.source.update(cx, |s, cx| {
            s.focus(window, cx);
            s.open_search(replace, cx);
        });
    }

    /// Shows the version, license, and home page in a dialog (GUISHE-15).
    fn about(&mut self, _: &About, window: &mut Window, cx: &mut Context<Self>) {
        crate::show_about(window, cx);
    }

    /// Saves to the file, asking for one first when there is none, and asking before replacing
    /// changes made on disk (WYSIWY-4). Resolves to whether the document was written.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        if self.doc.path.is_none() {
            return self.save_as(window, cx);
        }
        let Some(conflict) = self
            .doc
            .path
            .as_deref()
            .and_then(|path| self.doc.save_conflict(path))
        else {
            return Task::ready(self.write_file(window, cx, None));
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!(
                "{} changed on disk or could not be read. Overwrite it?",
                self.doc.name()
            ),
            Some("Saving replaces the existing file contents."),
            &["Overwrite", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| match answer.await {
            Ok(0) => {
                log::debug!("save: overwriting the changes made on disk");
                this.update_in(cx, |v, window, cx| {
                    v.write_file(window, cx, Some(&conflict))
                })
                .unwrap_or(false)
            }
            Ok(_) => {
                log::debug!("save cancelled");
                false
            }
            Err(error) => {
                let error = sirene_core::Error::with_source("overwrite confirmation failed", error);
                let _ = this.update(cx, |v, cx| v.report_error(error, cx));
                false
            }
        })
    }

    /// Writes the document to its file. Returns whether it was written.
    fn write_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        approved: Option<&crate::document::SaveConflict>,
    ) -> bool {
        let saved = self.doc.save_confirmed(approved).is_ok();
        self.refresh(window, cx);
        saved
    }

    /// Asks for a path and saves there.
    pub fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let dir = crate::dialog_dir(self.doc.path.as_deref());
        let name = match &self.doc.path {
            Some(_) => self.doc.name(),
            None => self.doc.suggested_name().to_owned(),
        };
        let chosen = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let path = match crate::dialog_result(chosen.await, "save as dialog failed") {
                Ok(Some(path)) => path,
                Ok(None) => {
                    log::debug!("save as cancelled");
                    return false;
                }
                Err(error) => {
                    let _ = this.update(cx, |v, cx| v.report_error(error, cx));
                    return false;
                }
            };
            log::debug!("save as {}", path.display());
            // A Markdown file's block saved alone leaves the file's other edits unsaved.
            let answer = match this.update_in(cx, |v, window, cx| {
                v.doc.save_as_drops_edits(&path).then(|| {
                    window.prompt(
                        PromptLevel::Warning,
                        &format!("Save only the shown diagram, without {}?", v.doc.name()),
                        Some("The unsaved edits to the Markdown file will be lost."),
                        &["Save Diagram", "Cancel"],
                        cx,
                    )
                })
            }) {
                Ok(answer) => answer,
                Err(error) => {
                    log::error!("save as window no longer available: {error:#}");
                    return false;
                }
            };
            if let Some(answer) = answer {
                match answer.await {
                    Ok(0) => {}
                    Ok(_) => {
                        log::debug!("save as cancelled");
                        return false;
                    }
                    Err(error) => {
                        let error =
                            sirene_core::Error::with_source("save as confirmation failed", error);
                        let _ = this.update(cx, |v, cx| v.report_error(error, cx));
                        return false;
                    }
                }
            }
            let conflict = this
                .update(cx, |v, _| v.doc.save_conflict(&path))
                .ok()
                .flatten();
            if conflict.is_some() {
                let answer = match this.update_in(cx, |v, window, cx| {
                    window.prompt(
                        PromptLevel::Warning,
                        &format!(
                            "{} changed on disk or could not be read. Overwrite it?",
                            v.doc.name()
                        ),
                        Some("Saving replaces the existing file contents."),
                        &["Overwrite", "Cancel"],
                        cx,
                    )
                }) {
                    Ok(answer) => answer,
                    Err(_) => return false,
                };
                match answer.await {
                    Ok(0) => {}
                    Ok(_) => return false,
                    Err(error) => {
                        let error =
                            sirene_core::Error::with_source("overwrite confirmation failed", error);
                        let _ = this.update(cx, |v, cx| v.report_error(error, cx));
                        return false;
                    }
                }
            }
            this.update_in(cx, |v, window, cx| {
                let saved = v
                    .doc
                    .save_as_confirmed(path.clone(), conflict.as_ref())
                    .is_ok();
                if saved {
                    settings::add_recent(&path, cx);
                }
                v.refresh(window, cx);
                saved
            })
            .unwrap_or(false)
        })
    }

    fn save_action(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        self.save(window, cx).detach();
    }

    fn save_as_action(&mut self, _: &SaveAs, window: &mut Window, cx: &mut Context<Self>) {
        self.save_as(window, cx).detach();
    }

    /// Asks whether to save unsaved edits (WYSIWY-6). Resolves to whether the window may
    /// close.
    pub fn confirm_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        if !self.doc.is_edited() {
            return Task::ready(true);
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Save changes to {}?", self.doc.name()),
            Some("Your changes will be lost if you don't save them."),
            &["Save", "Don't Save", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| match answer.await {
            Ok(0) => {
                log::debug!("close: saving first");
                match this.update_in(cx, |v, window, cx| v.save(window, cx)) {
                    Ok(saved) => saved.await,
                    Err(_) => false,
                }
            }
            Ok(1) => {
                log::debug!("close: discarding unsaved edits");
                true
            }
            Ok(_) => {
                log::debug!("close cancelled");
                false
            }
            Err(error) => {
                let error = sirene_core::Error::with_source("close confirmation failed", error);
                let _ = this.update(cx, |v, cx| v.report_error(error, cx));
                false
            }
        })
    }

    /// Closes the window once unsaved edits are dealt with.
    fn close_when_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let confirmed = self.confirm_close(window, cx);
        cx.spawn_in(window, async move |_, cx| {
            if confirmed.await {
                log::debug!("closing the window");
                let _ = cx.update(|window, cx| {
                    if settings::save_on_exit(cx) {
                        window.remove_window()
                    }
                });
            }
        })
        .detach();
    }

    fn close(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        self.close_when_confirmed(window, cx);
    }

    /// The platform asks before closing the window, e.g. from its title bar.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.doc.is_edited() {
            return settings::save_on_exit(cx);
        }
        self.close_when_confirmed(window, cx);
        false
    }

    /// An unedited Untitled window shows the first chosen file itself; otherwise the app opens
    /// new windows.
    fn open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_blank() {
            cx.propagate();
            return;
        }
        let chosen = cx.prompt_for_paths(crate::open_options());
        cx.spawn_in(window, async move |this, cx| {
            match crate::dialog_result(chosen.await, "open dialog failed") {
                Ok(Some(paths)) => {
                    let _ = this.update_in(cx, |v, window, cx| v.show_paths(&paths, window, cx));
                }
                Ok(None) => log::debug!("open cancelled"),
                Err(error) => {
                    let _ = this.update(cx, |v, cx| v.report_error(error, cx));
                }
            }
        })
        .detach();
    }

    /// Whether this window shows an unedited Untitled document.
    pub fn is_blank(&self) -> bool {
        self.doc.path.is_none() && !self.doc.is_edited()
    }

    /// Shows the first path here when this window is blank and no other window shows it, and
    /// opens the rest as `open_paths` does.
    pub fn show_paths(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let rest = match paths.split_first() {
            Some((first, rest)) if self.is_blank() && !crate::focus_existing(first, cx) => {
                settings::add_recent(first, cx);
                self.set_document(Document::open(first), window, cx);
                rest
            }
            _ => paths,
        };
        crate::open_paths(rest, cx).detach();
    }

    /// Opens the files dropped on the window, and says that directories are not (GUISHE-1).
    fn drop_files(&mut self, dropped: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let (dirs, files): (Vec<_>, Vec<_>) =
            (dropped.paths().iter().cloned()).partition(|path| path.is_dir());
        if !files.is_empty() {
            self.show_paths(&files, window, cx);
        }
        if let Some(dir) = dirs.first() {
            self.notice = Some(format!("cannot open {}: it is a directory", dir.display()));
            cx.notify();
        }
    }

    /// The drawing area, in window coordinates, from the last paint.
    #[cfg(test)]
    pub fn drawing_area(&self) -> Bounds<Pixels> {
        self.viewport.get()
    }

    /// Retains a failure in the status bar until the document next changes.
    pub(crate) fn report_error(&mut self, error: sirene_core::Error, cx: &mut Context<Self>) {
        log::error!("{}", error.report());
        self.notice = Some(error.report());
        cx.notify();
    }

    pub fn status(&self) -> String {
        self.notice.clone().unwrap_or_else(|| self.doc.status())
    }

    /// The status bar's message: an error in the kit theme's danger color and a warning in its
    /// warning color, which a click shows in the source pane (GUISHE-7).
    fn status_text(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = status_with_errors(
            self.status(),
            settings::last_error(cx),
            crate::last_app_error(cx),
        );
        let problem = self
            .notice
            .is_none()
            .then(|| self.doc.status_problem())
            .flatten()
            .map(|p| p.severity);
        let theme = cx.theme();
        let color = match problem {
            Some(Severity::Error) => Some(theme.danger),
            Some(_) => Some(theme.warning),
            None => None,
        };
        div()
            .id("status")
            .debug_selector(|| "status".to_owned())
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .when_some(color, |d, c| d.text_color(c))
            .when(problem.is_some(), |d| {
                d.cursor_pointer()
                    .on_click(cx.listener(|v, _, window, cx| v.show_status_problem(window, cx)))
            })
            .child(text)
    }

    /// Puts the source pane's cursor at the problem the status bar shows, showing the pane
    /// first when it is hidden (GUISHE-7).
    pub fn show_status_problem(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(start) = self.doc.status_problem().map(|p| p.range.start) else {
            return;
        };
        if !self.show_source {
            self.toggle_source(&ToggleSource, window, cx);
        }
        self.source.update(cx, |s, cx| {
            let at = s.text().offset_to_position(start);
            s.set_cursor_position(at, window, cx);
            s.focus(window, cx);
        });
    }

    /// Whether the drawing has the keyboard; it then shows a focus ring (GUISHE-12).
    pub fn drawing_focused(&self, window: &Window) -> bool {
        self.drawing_focus.is_focused(window)
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        self.replay(text::Undo, window, cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        self.replay(text::Redo, window, cx);
    }

    /// Undoes or redoes in the text field with the keyboard, such as a label's, else in the source
    /// pane, whose history has the changes made on the drawing too (WYSIWY-13).
    fn replay(&mut self, action: impl Action, window: &mut Window, cx: &mut Context<Self>) {
        if window.context_stack().iter().any(|c| c.contains("Input")) {
            window.dispatch_action(Box::new(action), cx);
            return;
        }
        let source = self.source.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| {
            source.dispatch_action(&action, window, cx);
        });
    }

    /// Edit > Select All reaches here when the drawing did not take it: the source pane or the
    /// label field has the keyboard, so it acts on that text (GUISHE-12).
    fn text_select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        window.dispatch_action(Box::new(text::SelectAll), cx);
    }
}

/// The text to underline for a problem at `range` of `src`: the range, or for an empty one the
/// character after it, or before it at the end of a line, where there is none after it on the
/// line (GUISHE-7).
pub fn underline(src: &str, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
    let at = range.start;
    if !range.is_empty() || !src.is_char_boundary(at) {
        return range;
    }
    match src[at..].chars().next() {
        Some(c) if c != '\n' && c != '\r' => at..at + c.len_utf8(),
        _ => match src[..at].chars().next_back() {
            Some(c) if c != '\n' && c != '\r' => at - c.len_utf8()..at,
            _ => range,
        },
    }
}

fn theme_mode(dark: bool) -> ThemeMode {
    if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    }
}

/// Keep the current document status visible alongside retained app-wide failures.
fn status_with_errors(
    mut status: String,
    settings_error: Option<&sirene_core::Error>,
    app_error: Option<&sirene_core::Error>,
) -> String {
    for error in [settings_error, app_error].into_iter().flatten() {
        status.push_str(" | ");
        status.push_str(&error.report());
    }
    status
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme();
        let scene = self.scene(window);
        let (zoom, pan, fit) = (self.zoom, self.pan, self.fit_pending);
        let viewport = self.viewport.clone();
        let this = cx.entity().downgrade();
        let menu_viewer = this.clone();
        let font = window.text_style().font();
        let drawing_font = self.drawing_font(window);
        let editor_font = settings::config(cx).editor_font.clone();
        // The window's own lines are the kit theme's, not the diagram's.
        let rule = cx.theme().border;
        let accent = paint::color(theme.accent);
        let selected = self.owners(&self.selection);
        let band = self.rubber_band(window);
        let ring = self.drawing_focused(window);
        let field = self.label_field(window, px(160.0));
        // The field covers the label it edits: opaque, with its text centered like a label.
        let field_bg = paint::color(theme.background);
        let shapes = self.shows_shape_bar();
        let shape_bar = shapes.then(|| {
            crate::shape_bar::bar(
                self.icons(window),
                font.clone(),
                paint::color(theme.background),
                rule,
                cx,
            )
        });
        let drawing = div()
            .id("drawing")
            .track_focus(&self.drawing_focus)
            .key_context("Drawing")
            .on_action(cx.listener(Self::select_all))
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .when(matches!(self.drag, Some(Drag::Pan { .. })), |d| {
                d.cursor_grabbing()
            })
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::middle_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Middle, cx.listener(Self::mouse_up))
            .child(
                canvas(
                    {
                        let scene = scene.clone();
                        move |bounds, _, cx| {
                            viewport.set(bounds);
                            // The first paint after a document is shown fits it (GUISHE-8).
                            let size = frame(bounds, shapes).size;
                            fit.then(|| {
                                this.update(cx, |v, cx| v.fit_on_open(&scene, size, cx))
                                    .ok()
                            })
                            .flatten()
                            .unwrap_or((zoom, pan))
                        }
                    },
                    move |bounds, (zoom, pan), window, cx| {
                        let at = place(&scene, zoom, pan, frame(bounds, shapes));
                        paint::paint(&scene, &at, Some(&bounds), &drawing_font, window, cx);
                        paint::outline(&scene, &selected, &at, accent, window);
                        if let Some((from, to)) = band {
                            paint::line(from, to, accent, window);
                        }
                        if ring {
                            paint::focus_ring(bounds, accent, window);
                        }
                    },
                )
                .size_full(),
            )
            .children(shape_bar)
            .children(field.map(|(input, at, width)| {
                div()
                    .absolute()
                    .left(at.x)
                    .top(at.y)
                    .w(width)
                    .on_action(cx.listener(|v, _: &Escape, window, cx| v.cancel_label(window, cx)))
                    .child(Input::new(&input).bg(field_bg).text_center())
            }))
            .context_menu(move |menu, window, cx| {
                crate::menu::build(&menu_viewer, menu, window, cx)
            });
        let editor = Editor::new(&self.source)
            .bordered(false)
            // A Visio drawing has no text to edit (VISIO-12).
            .readonly(self.doc.is_package())
            .size_full()
            .when_some(editor_font.family, |e, family| e.font_family(family))
            .when_some(editor_font.size, |e, size| e.text_size(px(size)));
        // A hidden source pane is still in the window, one pixel high above its top: its editor
        // holds the undo history, and only an editor in the window takes actions (WYSIWY-13).
        let (editor, hidden) = if self.show_source {
            (Some(editor), None)
        } else {
            let away = div()
                .absolute()
                .top(px(-10.0))
                .h(px(1.0))
                .w(px(self.source_width))
                .overflow_hidden()
                .child(editor);
            (None, Some(away))
        };
        // The source pane is as wide as last dragged, in any window (GUISHE-11).
        let panes = h_resizable("panes")
            .with_state(&self.panes)
            .on_resize(|state, _, cx| {
                if let Some(width) = state.read(cx).sizes().first().copied() {
                    let width = f32::from(width);
                    log::debug!("source pane resized to {width:.0}px");
                    settings::remember(cx, |s| s.source_width = width);
                }
            })
            .child(
                resizable_panel()
                    .size(px(self.source_width))
                    .size_range(px(settings::SOURCE_MIN)..px(4000.0))
                    // Window resizes go to the drawing.
                    .fixed()
                    .visible(self.show_source)
                    .child(
                        div()
                            .id("source")
                            .size_full()
                            .border_r_1()
                            .border_color(rule)
                            .children(editor),
                    ),
            )
            .child(
                resizable_panel().child(div().flex().flex_row().size_full().child(drawing).when(
                    self.show_styles,
                    |d| {
                        d.child(
                            div()
                                .id("styles-pane")
                                .w(px(STYLES_WIDTH))
                                .h_full()
                                .flex_none()
                                .border_l_1()
                                .border_color(rule)
                                .child(self.styles.clone()),
                        )
                    },
                )),
            );
        let body = div().flex().flex_row().flex_1().min_h_0().w_full();
        div()
            .track_focus(&self.focus)
            .key_context("Viewer")
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::actual_size))
            .on_action(cx.listener(Self::fit_window))
            .on_action(cx.listener(Self::zoom_to_selection))
            .on_action(cx.listener(Self::export_png))
            .on_action(cx.listener(Self::export_svg))
            .on_action(cx.listener(Self::export_pdf))
            .on_action(cx.listener(Self::copy_image))
            .on_action(cx.listener(Self::reload))
            .on_action(cx.listener(Self::toggle_source))
            .on_action(cx.listener(Self::toggle_styles))
            .on_action(cx.listener(Self::toggle_full_screen))
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(Self::replace))
            .on_action(cx.listener(Self::about))
            .on_action(cx.listener(Self::next_diagram))
            .on_action(cx.listener(Self::previous_diagram))
            .on_action(cx.listener(Self::save_action))
            .on_action(cx.listener(Self::save_as_action))
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::open))
            .on_action(cx.listener(Self::add_node))
            .on_action(cx.listener(Self::add_node_before))
            .on_action(cx.listener(Self::add_shape))
            .on_action(cx.listener(Self::set_direction))
            .on_action(cx.listener(Self::group))
            .on_action(cx.listener(Self::ungroup))
            .on_action(cx.listener(Self::keep_together))
            .on_action(cx.listener(Self::move_to))
            .on_action(cx.listener(Self::move_earlier))
            .on_action(cx.listener(Self::move_later))
            .on_action(cx.listener(Self::set_shape))
            .on_action(cx.listener(Self::set_stroke))
            .on_action(cx.listener(Self::set_arrows))
            .on_action(cx.listener(Self::set_cardinality))
            .on_action(cx.listener(Self::set_identifying))
            .on_action(cx.listener(Self::set_relationship_type))
            .on_action(cx.listener(Self::set_relation_kind))
            .on_action(cx.listener(Self::add_member))
            .on_action(cx.listener(Self::set_message_arrow))
            .on_action(cx.listener(Self::remove_member))
            .on_action(cx.listener(Self::longer_edge))
            .on_action(cx.listener(Self::shorter_edge))
            .on_action(cx.listener(Self::reverse_edge))
            .on_action(cx.listener(Self::connect_to))
            .on_action(cx.listener(Self::connect_from))
            // From the menus these act on the drawing whatever has the keyboard. Their keys are
            // the drawing's (GUISHE-12).
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::rename))
            .on_action(cx.listener(Self::deselect))
            .on_action(cx.listener(Self::pan_action))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::text_select_all))
            .on_drop(cx.listener(Self::drop_files))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(paint::color(theme.background))
            .text_color(paint::color(theme.text))
            .children(self.menu_bar.clone().map(|bar| {
                div()
                    .id("menu-bar")
                    .h(px(30.0))
                    .px_1()
                    .flex_none()
                    .border_b_1()
                    .border_color(rule)
                    .child(bar)
            }))
            .children(hidden)
            .child(body.child(panes))
            .child(
                div()
                    .id("status-bar")
                    .flex()
                    .flex_none()
                    .justify_between()
                    .gap_4()
                    .h(px(STATUS_HEIGHT))
                    .px_2()
                    .text_sm()
                    .border_t_1()
                    .border_color(rule)
                    .items_center()
                    .child(self.status_text(cx))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .children(self.block_switcher(cx))
                            .child(format!("{:.0}%", self.zoom * 100.0)),
                    ),
            )
            // A border around the window while files are dragged over it.
            .child(
                div()
                    .id("drop-files")
                    .absolute()
                    .inset_0()
                    .drag_over::<ExternalPaths>(move |style, _, _, _| {
                        style.border_2().border_color(accent)
                    }),
            )
    }
}

#[cfg(test)]
mod status_tests {
    use super::{status_with_errors, underline};
    use sirene_core::Error;

    /// A problem at the end of a line underlines the character before it.
    #[test]
    fn empty_ranges_underline_a_character() {
        let src = "ab\ncd\n\né";
        assert_eq!(underline(src, 0..2), 0..2);
        assert_eq!(underline(src, 1..1), 1..2);
        assert_eq!(underline(src, 2..2), 1..2);
        assert_eq!(underline(src, 6..6), 6..6);
        assert_eq!(underline(src, 7..7), 7..9);
        assert_eq!(underline(src, 9..9), 7..9);
        assert_eq!(underline("a\r\n", 1..1), 0..1);
        assert_eq!(underline(src, 8..8), 8..8);
        assert_eq!(underline(src, 40..40), 40..40);
    }

    #[test]
    fn current_status_remains_visible_with_retained_errors() {
        let settings = Error::new("settings failed");
        let app = Error::new("open failed");
        for current in ["save failed", "exported drawing"] {
            let status = status_with_errors(current.into(), Some(&settings), Some(&app));
            assert!(status.contains(current));
            assert!(status.contains("settings failed"));
            assert!(status.contains("open failed"));
        }
    }
}
