#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]
#![doc = include_str!("../README.md")]
// The window's behavior: GUISHE-* in spec/gui-shell.md, WYSIWY-* in spec/wysiwyg-editing.md.

mod assist;
mod document;
mod drawing;
mod export;
mod graph;
mod highlight;
mod menu;
mod navigation;
mod paint;
mod preferences;
mod refusal;
mod sequence;
mod settings;
mod shape_bar;
mod styles;
mod viewer;

use std::path::{Path, PathBuf};

use futures::StreamExt;
use gpui::{
    AnyWindowHandle, App, Bounds, Entity, KeyBinding, Menu, MenuItem, PathPromptOptions,
    PromptLevel, QuitMode, Task, TitlebarOptions, Window, WindowBounds, WindowOptions, prelude::*,
    px, size,
};

use document::Document;
use gpui::component::input as text;
use navigation::{PAN_FAR, PAN_STEP};
use settings::{Appearance, Files, Settings};
use sirene_core::flowchart::{Arrow, Direction, Shape, Stroke};
use viewer::Viewer;

/// Turns a platform dialog's nested result into an explicit cancel, choice, or error.
pub(crate) fn dialog_result<T>(
    result: std::result::Result<anyhow::Result<Option<T>>, futures::channel::oneshot::Canceled>,
    operation: &str,
) -> sirene_core::Result<Option<T>> {
    match result {
        Ok(Ok(choice)) => Ok(choice),
        Ok(Err(error)) => Err(sirene_core::Error::with_boxed_source(
            operation,
            error.reallocate_into_boxed_dyn_error_without_backtrace(),
        )),
        Err(error) => Err(sirene_core::Error::with_source(operation, error)),
    }
}

/// The last app-level failure remains observable when no dialog window was available.
struct ApplicationError(sirene_core::Error);
impl gpui::Global for ApplicationError {}

fn report_app_error(error: sirene_core::Error, cx: &mut App) {
    if log::log_enabled!(log::Level::Error) {
        log::error!("{}", error.report());
    } else {
        use std::io::Write;
        let _ = writeln!(std::io::stderr().lock(), "error: {}", error.report());
    }
    cx.set_global(ApplicationError(error));
    cx.refresh_windows();
}

pub(crate) fn last_app_error(cx: &App) -> Option<&sirene_core::Error> {
    cx.try_global::<ApplicationError>().map(|error| &error.0)
}

// `actions!` makes `pub` structs; this private module keeps them out of the crate's API.
mod action {
    gpui::actions!(
        sirene,
        [
            /// Zoom in one step.
            ZoomIn,
            /// Zoom out one step.
            ZoomOut,
            /// Show the drawing at 100%, unpanned.
            ActualSize,
            /// Zoom so the whole drawing fits the window.
            FitWindow,
            /// Re-read the file now, dropping unsaved edits.
            Reload,
            /// Open a window with a new document.
            New,
            /// Choose files to open.
            Open,
            /// Write the document to its file.
            Save,
            /// Write the document to a chosen file.
            SaveAs,
            /// Show or hide the source pane.
            ToggleSource,
            /// Close the focused window.
            CloseWindow,
            /// Quit the application.
            Quit,
            /// Add a node, connected from the selected node.
            AddNode,
            /// Edit the label of the selected item.
            Rename,
            /// Delete the selected nodes and edges.
            Delete,
            /// Clear the selection.
            Deselect,
            /// Undo the last change made on the drawing.
            Undo,
            /// Redo the last change undone on the drawing.
            Redo,
            /// Zoom and pan so the selection fills the drawing area.
            ZoomToSelection,
            /// Select every node and edge.
            SelectAll,
            /// Select the next node in source order.
            SelectNext,
            /// Select the previous node in source order.
            SelectPrevious,
            /// Write the drawing to a chosen PNG file.
            ExportPng,
            /// Write the drawing to a chosen SVG file.
            ExportSvg,
            /// Put the drawing on the clipboard as an image.
            CopyImage,
            /// Draw light or dark as the system does.
            AppearanceSystem,
            /// Always draw light.
            AppearanceLight,
            /// Always draw dark.
            AppearanceDark,
            /// Forget the recent files.
            ClearRecent,
            /// Add a node with an edge from it to the selected node.
            AddNodeBefore,
            /// Reverse the selected edges.
            ReverseEdge,
            /// Make the selected edges span one more rank.
            LongerEdge,
            /// Make the selected edges span one rank fewer.
            ShorterEdge,
            /// Put the selected nodes in a new subgraph.
            Group,
            /// Lay out the two selected nodes as if linked, with an invisible edge.
            KeepTogether,
            /// Swap the selected item's statement with the one before it.
            MoveEarlier,
            /// Swap the selected item's statement with the one after it.
            MoveLater,
            /// Show or hide the styles panel.
            ToggleStyles,
            /// Show a Markdown file's next diagram block.
            NextDiagram,
            /// Show a Markdown file's previous diagram block.
            PreviousDiagram,
            /// Show the version, license, and home page.
            About,
            /// Show the Settings window.
            OpenSettings,
            /// Open the documentation in the browser.
            OpenDocs,
            /// Open the list of keys in the browser.
            OpenKeys,
            /// Open the issue tracker in the browser.
            ReportIssue,
            /// Hide the app (macOS).
            Hide,
            /// Hide the other apps (macOS).
            HideOthers,
            /// Show every app (macOS).
            ShowAll,
        ]
    );
}
use action::*;

/// The documentation, its pages on keys and settings, and the issue tracker (GUISHE-15).
pub(crate) const DOCS_URL: &str = "https://jaemk.github.io/sirene/";
pub(crate) const KEYS_URL: &str = "https://jaemk.github.io/sirene/guide/keys.html";
pub(crate) const SETTINGS_URL: &str = "https://jaemk.github.io/sirene/guide/settings.html";
pub(crate) const ISSUES_URL: &str = "https://github.com/jaemk/sirene/issues";

/// The About dialog's title and text (GUISHE-15).
pub(crate) fn about() -> (String, String) {
    (
        format!("sirene {}", env!("CARGO_PKG_VERSION")),
        format!(
            "Diagram editor and viewer.\nMIT or Apache-2.0.\n{}",
            env!("CARGO_PKG_REPOSITORY")
        ),
    )
}

/// Shows the About dialog over `window`.
pub(crate) fn show_about(window: &mut Window, cx: &mut App) {
    let (title, detail) = about();
    let answer = window.prompt(PromptLevel::Info, &title, Some(&detail), &["OK"], cx);
    // The only answer is OK.
    cx.spawn(async move |_| {
        let _ = answer.await;
    })
    .detach();
}

/// Set the direction of the diagram, or of subgraph `subgraph` (WYSIWY-16).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct SetDirection {
    pub direction: Direction,
    pub subgraph: Option<String>,
}

/// Remove subgraph `id`, keeping what is in it (WYSIWY-16).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct Ungroup {
    pub id: String,
}

/// Move the selected nodes into subgraph `subgraph`, or out to the top level (WYSIWY-16).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct MoveTo {
    pub subgraph: Option<String>,
}

/// Give the selected nodes a shape (WYSIWY-14).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct SetShape {
    pub shape: Shape,
}

/// Add a node of a shape, linked from the selected node (WYSIWY-15).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct AddShape {
    pub shape: Shape,
}

/// Give the selected edges a stroke (WYSIWY-14).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct SetStroke {
    pub stroke: Stroke,
}

/// Give the selected edges arrowheads (WYSIWY-14).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct SetArrows {
    pub start: Option<Arrow>,
    pub end: Option<Arrow>,
}

/// Set the cardinality at the start (or end) of the selected relationships of an ER diagram
/// (WYSIWY-24).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct SetCardinality {
    pub start: bool,
    pub marker: Arrow,
}

/// Make the selected relationships of an ER diagram identifying (a solid line) or not
/// (WYSIWY-24).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct SetIdentifying {
    pub identifying: bool,
}

/// Set the arrow (`->>`, `-->`, ...) of the selected messages of a sequence diagram (WYSIWY-21).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct SetMessageArrow {
    pub arrow: String,
}

/// Add an attribute, or a method, to the one selected class of a class diagram, through the
/// label field (WYSIWY-23).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct AddMember {
    pub method: bool,
}

/// Remove member `n` of the one selected class of a class diagram (WYSIWY-23).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct RemoveMember {
    pub n: usize,
}

/// Set the kind (`Inheritance`, `Composition`, ...) of the selected relations of a class diagram
/// (WYSIWY-23).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct SetRelationKind {
    pub kind: String,
}

/// Set the type (`satisfies`, `traces`, ...) of the selected relationships of a requirement
/// diagram (WYSIWY-25).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct SetRelationshipType {
    pub kind: String,
}

/// Add an edge from each selected node to node `id` (WYSIWY-14).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct ConnectTo {
    pub id: String,
}

/// Add an edge from node `id` to each selected node (WYSIWY-14).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct ConnectFrom {
    pub id: String,
}

/// Open a file from File > Open Recent.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct OpenRecent {
    pub path: PathBuf,
}

/// Move the drawing by `x` and `y` screen pixels (the arrow keys show more of the side they
/// point to, so the drawing moves the other way).
#[derive(Clone, Copy, PartialEq, Debug, gpui::Action)]
#[action(namespace = sirene, no_json)]
pub(crate) struct Pan {
    pub x: f32,
    pub y: f32,
}

impl Pan {
    pub const fn new(x: f32, y: f32) -> Pan {
        Pan { x, y }
    }
}

/// A keystroke with the secondary modifier: Cmd on macOS, Ctrl elsewhere.
macro_rules! secondary {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

/// Secondary-shift-] and secondary-shift-[ as the platform reports them: Linux and FreeBSD name
/// a shifted symbol by the symbol it types, without shift (`ctrl-}`).
const fn next_previous_keys() -> (&'static str, &'static str) {
    if cfg!(any(target_os = "linux", target_os = "freebsd")) {
        ("ctrl-}", "ctrl-{")
    } else {
        (secondary!("shift-]"), secondary!("shift-["))
    }
}

/// Key bindings (GUISHE-5).
pub(crate) fn key_bindings() -> Vec<KeyBinding> {
    let (next, previous) = next_previous_keys();
    vec![
        KeyBinding::new(secondary!("="), ZoomIn, None),
        KeyBinding::new(secondary!("+"), ZoomIn, None),
        KeyBinding::new(secondary!("-"), ZoomOut, None),
        KeyBinding::new(secondary!("0"), ActualSize, None),
        KeyBinding::new(secondary!("9"), FitWindow, None),
        KeyBinding::new(secondary!("r"), Reload, None),
        KeyBinding::new(secondary!("n"), New, None),
        KeyBinding::new(secondary!("o"), Open, None),
        KeyBinding::new(secondary!("s"), Save, None),
        KeyBinding::new(secondary!("shift-s"), SaveAs, None),
        KeyBinding::new(secondary!("e"), ToggleSource, None),
        KeyBinding::new(secondary!("i"), ToggleStyles, None),
        KeyBinding::new(next, NextDiagram, None),
        KeyBinding::new(previous, PreviousDiagram, None),
        KeyBinding::new(secondary!("w"), CloseWindow, None),
        KeyBinding::new(secondary!("q"), Quit, None),
        KeyBinding::new(secondary!(","), OpenSettings, None),
        KeyBinding::new("escape", CloseWindow, Some("Preferences")),
        KeyBinding::new(secondary!("shift-n"), AddNode, None),
        KeyBinding::new("enter", Rename, Some("Drawing")),
        KeyBinding::new("backspace", Delete, Some("Drawing")),
        KeyBinding::new("delete", Delete, Some("Drawing")),
        KeyBinding::new("escape", Deselect, Some("Drawing")),
        KeyBinding::new(secondary!("z"), Undo, Some("Drawing")),
        KeyBinding::new(secondary!("shift-z"), Redo, Some("Drawing")),
        KeyBinding::new(secondary!("8"), ZoomToSelection, None),
        KeyBinding::new("left", Pan::new(PAN_STEP, 0.0), Some("Drawing")),
        KeyBinding::new("shift-left", Pan::new(PAN_FAR, 0.0), Some("Drawing")),
        KeyBinding::new("right", Pan::new(-PAN_STEP, 0.0), Some("Drawing")),
        KeyBinding::new("shift-right", Pan::new(-PAN_FAR, 0.0), Some("Drawing")),
        KeyBinding::new("up", Pan::new(0.0, PAN_STEP), Some("Drawing")),
        KeyBinding::new("shift-up", Pan::new(0.0, PAN_FAR), Some("Drawing")),
        KeyBinding::new("down", Pan::new(0.0, -PAN_STEP), Some("Drawing")),
        KeyBinding::new("shift-down", Pan::new(0.0, -PAN_FAR), Some("Drawing")),
        KeyBinding::new(secondary!("a"), SelectAll, Some("Drawing")),
        KeyBinding::new("tab", SelectNext, Some("Drawing")),
        KeyBinding::new("shift-tab", SelectPrevious, Some("Drawing")),
        KeyBinding::new(secondary!("g"), Group, Some("Drawing")),
        KeyBinding::new("alt-up", MoveEarlier, Some("Drawing")),
        KeyBinding::new("alt-down", MoveLater, Some("Drawing")),
        KeyBinding::new(secondary!("shift-e"), ExportPng, None),
        KeyBinding::new(secondary!("shift-c"), CopyImage, None),
        // The app menu's keys on macOS; elsewhere `ctrl-h` stays free.
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-h", Hide, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-alt-h", HideOthers, None),
        // Completion on request in the source pane (LSP-7).
        KeyBinding::new(
            "ctrl-space",
            text::ShowCompletions,
            Some("Input && mode == editor"),
        ),
    ]
}

fn menu(name: &str, items: Vec<MenuItem>) -> Menu {
    Menu {
        name: name.to_owned().into(),
        items,
        disabled: false,
    }
}

/// The app menus, with `recent` under File > Open Recent (GUISHE-10).
pub(crate) fn menus(recent: &[PathBuf]) -> Vec<Menu> {
    let mut recent: Vec<MenuItem> = recent
        .iter()
        .map(|p| MenuItem::action(p.display().to_string(), OpenRecent { path: p.clone() }))
        .collect();
    if !recent.is_empty() {
        recent.push(MenuItem::separator());
    }
    recent.push(MenuItem::action("Clear Recent", ClearRecent));
    let mut app = vec![
        MenuItem::action("About sirene", About),
        MenuItem::separator(),
        MenuItem::action("Settings...", OpenSettings),
        MenuItem::separator(),
    ];
    if cfg!(target_os = "macos") {
        app.extend([
            MenuItem::action("Hide sirene", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
        ]);
    }
    app.push(MenuItem::action("Quit sirene", Quit));
    vec![
        menu("sirene", app),
        menu(
            "File",
            vec![
                MenuItem::action("New", New),
                MenuItem::action("Open...", Open),
                MenuItem::submenu(menu("Open Recent", recent)),
                MenuItem::separator(),
                MenuItem::action("Save", Save),
                MenuItem::action("Save As...", SaveAs),
                MenuItem::action("Reload", Reload),
                MenuItem::separator(),
                MenuItem::action("Export as PNG...", ExportPng),
                MenuItem::action("Export as SVG...", ExportSvg),
                MenuItem::separator(),
                MenuItem::action("Close Window", CloseWindow),
            ],
        ),
        menu(
            "Edit",
            vec![
                MenuItem::action("Undo", Undo),
                MenuItem::action("Redo", Redo),
                MenuItem::separator(),
                MenuItem::action("Cut", text::Cut),
                MenuItem::action("Copy", text::Copy),
                MenuItem::action("Paste", text::Paste),
                MenuItem::action("Copy Image", CopyImage),
                MenuItem::separator(),
                MenuItem::action("Add Node", AddNode),
                MenuItem::action("Add Node Before", AddNodeBefore),
                MenuItem::action("Rename", Rename),
                MenuItem::action("Reverse Edge", ReverseEdge),
                MenuItem::action("Longer Edge", LongerEdge),
                MenuItem::action("Shorter Edge", ShorterEdge),
                MenuItem::action("Delete", Delete),
                MenuItem::separator(),
                MenuItem::action("Group", Group),
                MenuItem::action("Keep Together", KeepTogether),
                MenuItem::action("Move Earlier", MoveEarlier),
                MenuItem::action("Move Later", MoveLater),
                MenuItem::separator(),
                MenuItem::action("Select All", SelectAll),
                MenuItem::action("Select Next Node", SelectNext),
                MenuItem::action("Select Previous Node", SelectPrevious),
                MenuItem::action("Deselect", Deselect),
            ],
        ),
        menu(
            "View",
            vec![
                MenuItem::action("Show or Hide Source", ToggleSource),
                MenuItem::action("Show or Hide Styles", ToggleStyles),
                MenuItem::action("Next Diagram", NextDiagram),
                MenuItem::action("Previous Diagram", PreviousDiagram),
                MenuItem::submenu(menu(
                    "Appearance",
                    vec![
                        MenuItem::action("Follow System", AppearanceSystem),
                        MenuItem::action("Light", AppearanceLight),
                        MenuItem::action("Dark", AppearanceDark),
                    ],
                )),
                MenuItem::separator(),
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
                MenuItem::action("Actual Size", ActualSize),
                MenuItem::action("Fit Window", FitWindow),
                MenuItem::action("Zoom to Selection", ZoomToSelection),
                MenuItem::separator(),
                MenuItem::action("Pan Left", Pan::new(PAN_STEP, 0.0)),
                MenuItem::action("Pan Right", Pan::new(-PAN_STEP, 0.0)),
                MenuItem::action("Pan Up", Pan::new(0.0, PAN_STEP)),
                MenuItem::action("Pan Down", Pan::new(0.0, -PAN_STEP)),
            ],
        ),
        menu(
            "Help",
            vec![
                MenuItem::action("sirene Documentation", OpenDocs),
                MenuItem::action("Keys", OpenKeys),
                MenuItem::action("Report an Issue", ReportIssue),
            ],
        ),
    ]
}

/// Initializes GPUI Kit and registers key bindings, menus, and app-wide actions.
pub(crate) fn init(cx: &mut App) {
    gpui::init(cx);
    cx.bind_keys(key_bindings());
    refresh_menus(cx);
    cx.on_action(|_: &Quit, cx| {
        let quit = confirm_quit(cx);
        cx.spawn(async move |cx| {
            if quit.await {
                cx.update(|cx| {
                    if settings::save_on_exit(cx) {
                        cx.quit()
                    }
                });
            }
        })
        .detach();
    });
    // The active window can be read only once its key or menu is dealt with.
    cx.on_action(|_: &New, cx| {
        cx.defer(|cx| open_or_report(Document::untitled(), cx).detach());
    });
    cx.on_action(|_: &OpenSettings, cx| cx.defer(preferences::open));
    preferences::close_with_last_viewer(cx);
    cx.on_action(|_: &Open, cx| prompt_open(cx));
    cx.on_action(|a: &OpenRecent, cx| {
        open_paths(std::slice::from_ref(&a.path), cx).detach();
    });
    cx.on_action(|_: &ClearRecent, cx| {
        settings::remember(cx, |s| s.recent.clear());
        settings::save(cx);
        refresh_menus(cx);
    });
    cx.on_action(|_: &AppearanceSystem, cx| set_appearance(Appearance::System, cx));
    cx.on_action(|_: &AppearanceLight, cx| set_appearance(Appearance::Light, cx));
    cx.on_action(|_: &AppearanceDark, cx| set_appearance(Appearance::Dark, cx));
    cx.on_action(|_: &OpenDocs, cx| cx.open_url(DOCS_URL));
    cx.on_action(|_: &OpenKeys, cx| cx.open_url(KEYS_URL));
    cx.on_action(|_: &ReportIssue, cx| cx.open_url(ISSUES_URL));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
}

/// Whether windows draw the app menus themselves: everywhere but macOS, whose menu bar is the
/// only one gpui shows (GUISHE-12).
pub(crate) const IN_WINDOW_MENUS: bool = !cfg!(target_os = "macos");

/// Sets the menus from the current settings, for the platform and for menu bars drawn in
/// windows.
pub(crate) fn refresh_menus(cx: &mut App) {
    let recent = settings::state(cx).recent.clone();
    gpui::component::GlobalState::init(cx);
    gpui::component::GlobalState::global_mut(cx)
        .set_app_menus(menus(&recent).into_iter().map(Menu::owned).collect());
    cx.set_menus(menus(&recent));
}

fn set_appearance(appearance: Appearance, cx: &mut App) {
    log::debug!("appearance: {appearance:?}");
    settings::update(cx, |s| s.appearance = appearance);
}

/// Puts `path` first in File > Open Recent.
pub(crate) fn note_recent(path: &Path, cx: &mut App) {
    settings::add_recent(path, cx);
    refresh_menus(cx);
}

/// Opens a window showing `doc`, at the last window size.
pub(crate) fn open_window(
    doc: Document,
    cx: &mut App,
) -> Task<anyhow::Result<(AnyWindowHandle, Entity<Viewer>)>> {
    let want = settings::state(cx).window.unwrap_or((1200.0, 760.0));
    let (w, h) = settings::fit_window(want, screen(cx));
    let size = size(px(w), px(h));
    let bounds = cascade(size, cx).unwrap_or_else(|| Bounds::centered(None, size, cx));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(doc.title().into()),
            ..Default::default()
        }),
        app_id: Some("sirene".into()),
        ..Default::default()
    };
    gpui::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Viewer::new(doc, window, cx))
    })
}

/// The usable size of the display a new window opens on: the active window's, else the
/// primary display's.
fn screen(cx: &mut App) -> Option<(f32, f32)> {
    let active = cx.active_window().and_then(|w| {
        w.update(cx, |_, window, cx| {
            window.display(cx).map(|d| d.visible_bounds().size)
        })
        .ok()
        .flatten()
    });
    let size = active.or_else(|| cx.primary_display().map(|d| d.visible_bounds().size))?;
    Some((f32::from(size.width), f32::from(size.height)))
}

/// How far each new window is moved from the last one (GUISHE-11).
pub(crate) const CASCADE: f32 = 28.0;

/// Bounds of `size` below and right of the newest diagram window, when they stay on its display.
fn cascade(size: gpui::Size<gpui::Pixels>, cx: &mut App) -> Option<Bounds<gpui::Pixels>> {
    let newest = cx.windows().into_iter().rev();
    let (origin, display) = cx.active_window().into_iter().chain(newest).find_map(|w| {
        w.update(cx, |_, window, cx| {
            viewer_in(window, cx)?;
            let display = window.display(cx).map(|d| d.bounds());
            Some((window.bounds().origin, display))
        })
        .ok()
        .flatten()
    })?;
    let bounds = Bounds::new(origin + gpui::point(px(CASCADE), px(CASCADE)), size);
    let fits = display.is_none_or(|d| {
        d.contains(&bounds.origin)
            && bounds.bottom_right().x <= d.bottom_right().x
            && bounds.bottom_right().y <= d.bottom_right().y
    });
    fits.then_some(bounds)
}

/// The files whose windows are still opening, which `focus_existing` cannot find yet.
#[derive(Default)]
struct Opening(Vec<PathBuf>);

impl gpui::Global for Opening {}

/// Opens a window showing `doc`; the task ends once it is open.
fn open_or_report(doc: Document, cx: &mut App) -> Task<()> {
    if let Some(p) = &doc.path {
        note_recent(p, cx);
    }
    let name = doc.name();
    let file = (doc.path.as_deref()).and_then(|p| std::fs::canonicalize(p).ok());
    if let Some(file) = &file {
        cx.default_global::<Opening>().0.push(file.clone());
    }
    let window = open_window(doc, cx);
    cx.spawn(async move |cx| {
        let opened = window.await;
        cx.update(|cx| {
            if let Some(file) = file {
                cx.default_global::<Opening>().0.retain(|f| *f != file);
            }
            match opened {
                Ok(_) => log::debug!("opened a window for {name}"),
                Err(e) => report_app_error(
                    sirene_core::Error::with_boxed_source(
                        format!("cannot open a window for {name}"),
                        e.reallocate_into_boxed_dyn_error_without_backtrace(),
                    ),
                    cx,
                ),
            }
        });
    })
}

/// Asks for files and opens each in a new window.
pub(crate) fn prompt_open(cx: &mut App) {
    let chosen = cx.prompt_for_paths(open_options());
    cx.spawn(
        async move |cx| match dialog_result(chosen.await, "open dialog failed") {
            Ok(Some(paths)) => cx.update(|cx| open_paths(&paths, cx)).await,
            Ok(None) => log::debug!("open cancelled"),
            Err(error) => cx.update(|cx| report_app_error(error, cx)),
        },
    )
    .detach();
}

pub(crate) fn open_options() -> PathPromptOptions {
    PathPromptOptions {
        files: true,
        directories: false,
        multiple: true,
        prompt: None,
    }
}

/// Opens each path in a new window, or brings forward the window already showing it. They open
/// in turn, as each one's place depends on the last (GUISHE-11).
pub(crate) fn open_paths(paths: &[PathBuf], cx: &mut App) -> Task<()> {
    let paths = paths.to_vec();
    cx.spawn(async move |cx| {
        for p in paths {
            let opening = cx.update(|cx| {
                if focus_existing(&p, cx) {
                    log::debug!(
                        "{} is already open; brought its window forward",
                        p.display()
                    );
                    return None;
                }
                Some(open_or_report(Document::open(&p), cx))
            });
            if let Some(opening) = opening {
                opening.await;
            }
        }
    })
}

/// Brings forward the window showing `path` (compared after resolving links and `..`), if any.
/// True also while that window is still opening.
pub(crate) fn focus_existing(path: &Path, cx: &mut App) -> bool {
    let Ok(want) = std::fs::canonicalize(path) else {
        return false;
    };
    for handle in cx.windows() {
        let found = handle.update(cx, |_, window, cx| {
            let shows = viewer_in(window, cx).is_some_and(|v| {
                let shown = v.read(cx).doc.path.as_deref();
                shown.and_then(|p| std::fs::canonicalize(p).ok()).as_ref() == Some(&want)
            });
            if shows {
                window.activate_window();
            }
            shows
        });
        if found.unwrap_or(false) {
            return true;
        }
    }
    cx.try_global::<Opening>()
        .is_some_and(|opening| opening.0.contains(&want))
}

/// Where Save As and Export dialogs start (GUISHE-9, WYSIWY-4): the document's directory, else
/// the working directory, unless that is the filesystem root (as for an app started from
/// Finder), then the home directory.
pub(crate) fn dialog_dir(doc: Option<&Path>) -> PathBuf {
    let home = ["HOME", "USERPROFILE"]
        .iter()
        .find_map(|k| std::env::var_os(k).filter(|v| !v.is_empty()))
        .map(PathBuf::from);
    dialog_dir_from(doc, std::env::current_dir().ok(), home)
}

/// `dialog_dir`, given the working and home directories.
pub(crate) fn dialog_dir_from(
    doc: Option<&Path>,
    cwd: Option<PathBuf>,
    home: Option<PathBuf>,
) -> PathBuf {
    if let Some(dir) = doc
        .and_then(Path::parent)
        .filter(|d| !d.as_os_str().is_empty())
    {
        return dir.to_owned();
    }
    let usable = cwd.filter(|d| d.parent().is_some());
    usable.or(home).unwrap_or_default()
}

/// The editor in `window`, if it shows one.
pub(crate) fn viewer_in(window: &Window, cx: &App) -> Option<Entity<Viewer>> {
    gpui::base::Root::read(window, cx)
        .view()
        .clone()
        .downcast::<Viewer>()
        .ok()
}

/// Asks each window with unsaved edits whether to save them, stopping at the first Cancel
/// (WYSIWY-6). Resolves to whether the app may quit.
pub(crate) fn confirm_quit(cx: &mut App) -> Task<bool> {
    let windows = cx.windows();
    cx.spawn(async move |cx| {
        for handle in windows {
            let asked = handle.update(cx, |_, window, cx| {
                viewer_in(window, cx).map(|v| v.update(cx, |v, cx| v.confirm_close(window, cx)))
            });
            if let Ok(Some(asked)) = asked
                && !asked.await
            {
                log::debug!("quit cancelled");
                return false;
            }
        }
        log::debug!("quitting");
        true
    })
}

/// The local path of a `file://` URL, percent-decoded. A URL naming another host has none.
pub(crate) fn url_path(url: &str) -> Option<PathBuf> {
    let Some(rest) = url.strip_prefix("file://") else {
        log::debug!("ignoring {url}: not a file:// URL");
        return None;
    };
    let slash = rest.find('/')?;
    if !matches!(&rest[..slash], "" | "localhost") {
        log::debug!("ignoring {url}: it names another host");
        return None;
    }
    let rest = &rest[slash..];
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = match bytes.get(i..i + 3) {
            Some([b'%', h, l]) if h.is_ascii_hexdigit() && l.is_ascii_hexdigit() => {
                let digit = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
                Some(digit(*h) * 16 + digit(*l))
            }
            _ => None,
        };
        match escaped {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    bytes_path(out)
}

/// A path from raw bytes: any bytes on Unix, UTF-8 elsewhere.
#[cfg(unix)]
fn bytes_path(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

#[cfg(not(unix))]
fn bytes_path(bytes: Vec<u8>) -> Option<PathBuf> {
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// Runs the app, opening a window per path, or a new document when there are none
/// (GUISHE-1). Files the platform asks to open, e.g. from Finder, open in new windows.
pub fn run(paths: Vec<PathBuf>) {
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<Vec<String>>();
    let app = gpui::application()
        .with_assets(gpui::assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed);
    app.on_open_urls(move |urls| {
        log::debug!("the platform asked to open {urls:?}");
        let _ = tx.unbounded_send(urls);
    });
    app.run(move |cx| {
        if let Some(files) = Files::find() {
            cx.set_global(Settings::load(files));
        }
        init(cx);
        settings::watch(cx);
        log::debug!("app started; opening {paths:?}");
        let opening = if paths.is_empty() {
            open_or_report(Document::untitled(), cx)
        } else {
            open_paths(&paths, cx)
        };
        cx.spawn(async move |cx| {
            opening.await;
            cx.update(|cx| cx.activate(true));
        })
        .detach();
        cx.spawn(async move |cx| {
            while let Some(urls) = rx.next().await {
                let paths: Vec<PathBuf> = urls.iter().filter_map(|u| url_path(u)).collect();
                cx.update(|cx| open_paths(&paths, cx)).await;
            }
        })
        .detach();
    });
}

#[cfg(test)]
mod window_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// ERRORH-5: only an explicit empty choice is cancellation.
    #[test]
    fn dialog_errors_are_distinct_from_cancellation() {
        use std::error::Error as _;
        assert_eq!(
            dialog_result::<usize>(Ok(Ok(None)), "choose file").unwrap(),
            None
        );
        assert_eq!(
            dialog_result(Ok(Ok(Some(3))), "choose file").unwrap(),
            Some(3)
        );
        let source = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "portal denied");
        let error =
            dialog_result::<usize>(Ok(Err(anyhow::Error::new(source))), "choose file").unwrap_err();
        assert!(error.report().contains("portal denied"));
        assert_eq!(
            error
                .source()
                .unwrap()
                .downcast_ref::<std::io::Error>()
                .unwrap()
                .kind(),
            std::io::ErrorKind::PermissionDenied
        );
        let (sender, receiver) =
            futures::channel::oneshot::channel::<anyhow::Result<Option<usize>>>();
        drop(sender);
        let result = futures::executor::block_on(receiver);
        let error = dialog_result(result, "choose file").unwrap_err();
        assert!(
            error
                .source()
                .unwrap()
                .downcast_ref::<futures::channel::oneshot::Canceled>()
                .is_some()
        );
    }

    #[test]
    fn file_urls() {
        assert_eq!(
            url_path("file:///Users/me/a%20b.mmd"),
            Some(PathBuf::from("/Users/me/a b.mmd"))
        );
        assert_eq!(
            url_path("file://localhost/tmp/%E6%97%A5.mmd"),
            Some(PathBuf::from("/tmp/日.mmd"))
        );
        assert_eq!(url_path("file:///a%2"), Some(PathBuf::from("/a%2")));
        assert_eq!(url_path("file:///a%zz"), Some(PathBuf::from("/a%zz")));
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let p = url_path("file:///a%ff").unwrap();
            assert_eq!(p.as_os_str().as_bytes(), b"/a\xff");
        }
        assert_eq!(url_path("file://host"), None);
        assert_eq!(url_path("file://otherhost/etc/a.mmd"), None);
        assert_eq!(url_path("https://example.com/a.mmd"), None);
    }

    #[test]
    fn dialog_dirs() {
        let p = PathBuf::from;
        let (cwd, home) = (Some(p("/work")), Some(p("/home/me")));
        assert_eq!(
            dialog_dir_from(Some(Path::new("/d/a.mmd")), cwd.clone(), home.clone()),
            p("/d")
        );
        // A bare file name has an empty parent; use the working directory.
        assert_eq!(
            dialog_dir_from(Some(Path::new("a.mmd")), cwd.clone(), home.clone()),
            p("/work")
        );
        assert_eq!(dialog_dir_from(None, cwd, home.clone()), p("/work"));
        // An app started from Finder runs in `/`.
        let root = std::env::current_dir()
            .unwrap()
            .ancestors()
            .last()
            .unwrap()
            .to_owned();
        assert_eq!(
            dialog_dir_from(None, Some(root), home.clone()),
            p("/home/me")
        );
        assert_eq!(dialog_dir_from(None, None, home), p("/home/me"));
        assert_eq!(dialog_dir_from(None, None, None), p(""));
        assert!(dialog_dir(None).is_absolute());
    }

    #[test]
    fn every_action_has_a_menu_item_and_key() {
        /// The actions in `items`, in submenus too.
        fn actions(items: &[MenuItem]) -> Vec<String> {
            items
                .iter()
                .flat_map(|i| match i {
                    MenuItem::Action { name, .. } => vec![name.to_string()],
                    MenuItem::Submenu(m) => actions(&m.items),
                    _ => Vec::new(),
                })
                .collect()
        }
        let all = |recent: &[PathBuf]| -> Vec<String> {
            menus(recent)
                .iter()
                .flat_map(|m| actions(&m.items))
                .collect()
        };
        // macOS adds Hide sirene, Hide Others, and Show All, and keys for the first two.
        let mac = if cfg!(target_os = "macos") { 3 } else { 0 };
        assert_eq!(all(&[]).len(), 52 + mac);
        let recent = [PathBuf::from("/a.mmd"), PathBuf::from("/b/c.mmd")];
        let names = all(&recent);
        assert_eq!(names.len(), 54 + mac);
        assert!(names.contains(&"/b/c.mmd".to_owned()));
        assert_eq!(key_bindings().len(), 43 + mac / 3 * 2);
    }
}
