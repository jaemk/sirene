//! The app menus: the system menu bar on macOS, and a bar drawn in each window elsewhere
//! (GUISHE-12).

use std::path::PathBuf;

use gpui::component::GlobalState;
use gpui::component::input as text;
use gpui::{App, EntityId, Global, Menu, MenuItem, OsAction};
use sirene_core::flowchart::Direction;

use crate::action::*;
use crate::menu::DIRECTIONS;
use crate::navigation::PAN_STEP;
use crate::settings::{self, Appearance};
use crate::starters::{self, Starter};
use crate::{NewDiagram, OpenRecent, Pan, SetDirection};

/// Whether windows draw the menus themselves: everywhere but macOS, whose menu bar is the only
/// one gpui shows.
pub(crate) const IN_WINDOW_MENUS: bool = !cfg!(target_os = "macos");

/// What the menus show of a window and of the settings: which items are checked, which are
/// disabled, and the recent files.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct MenuState {
    pub recent: Vec<PathBuf>,
    pub appearance: Appearance,
    /// Whether the source pane, and the styles panel, are shown.
    pub source: bool,
    pub styles: bool,
    pub full_screen: bool,
    /// Whether the file has other diagrams to go to.
    pub more_diagrams: bool,
    /// The direction of a flowchart, and `None` for a diagram that takes none.
    pub direction: Option<Direction>,
}

impl MenuState {
    /// The menus of no window, with the current settings.
    pub fn of_settings(cx: &App) -> MenuState {
        MenuState {
            recent: settings::state(cx).recent.clone(),
            appearance: settings::config(cx).appearance,
            ..MenuState::default()
        }
    }
}

/// The window the platform's menus show the state of: the last diagram window used.
struct Front(EntityId);

impl Global for Front {}

/// Makes the platform's menus follow the viewer `id`.
pub(crate) fn set_front(id: EntityId, cx: &mut App) {
    cx.set_global(Front(id));
}

/// Whether the platform's menus follow the viewer `id`.
pub(crate) fn is_front(id: EntityId, cx: &App) -> bool {
    cx.try_global::<Front>().is_some_and(|front| front.0 == id)
}

/// Sets the menus for `state`: the platform's, and those a window's bar takes when it is next
/// built or reloaded.
pub(crate) fn set(state: &MenuState, cx: &mut App) {
    GlobalState::init(cx);
    let owned = menus(state).into_iter().map(Menu::owned).collect();
    GlobalState::global_mut(cx).set_app_menus(owned);
    cx.set_menus(menus(state));
}

fn menu(name: &str, items: Vec<MenuItem>) -> Menu {
    Menu {
        name: name.to_owned().into(),
        items,
        disabled: false,
    }
}

/// The app menus for `state`.
pub(crate) fn menus(state: &MenuState) -> Vec<Menu> {
    let mut menus = vec![
        app_menu(),
        file_menu(state),
        edit_menu(),
        view_menu(state),
        diagram_menu(state),
    ];
    // macOS lists the open windows in it.
    if cfg!(target_os = "macos") {
        menus.push(menu(
            "Window",
            vec![
                MenuItem::action("Minimize", Minimize),
                MenuItem::action("Zoom", ZoomWindow),
            ],
        ));
    }
    menus.push(menu(
        "Help",
        vec![
            MenuItem::action("sirene Documentation", OpenDocs),
            MenuItem::action("Keys", OpenKeys),
            MenuItem::action("Report an Issue", ReportIssue),
        ],
    ));
    menus
}

fn app_menu() -> Menu {
    let mut items = vec![
        MenuItem::action("About sirene", About),
        MenuItem::separator(),
        MenuItem::action("Settings...", OpenSettings),
        MenuItem::separator(),
    ];
    if cfg!(target_os = "macos") {
        items.extend([
            MenuItem::action("Hide sirene", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
        ]);
    }
    items.push(MenuItem::action("Quit sirene", Quit));
    menu("sirene", items)
}

/// A small document of each diagram type to start from. The types less used are in submenus of
/// their own, which keeps each short enough to show whole.
fn new_menu() -> Menu {
    let item = |(name, source): &Starter| MenuItem::action(*name, NewDiagram { source });
    let items = |starters: &[Starter]| starters.iter().map(item).collect();
    let mut all: Vec<MenuItem> = items(starters::MERMAID);
    all.extend([
        MenuItem::submenu(menu("More Mermaid", items(starters::MORE_MERMAID))),
        MenuItem::separator(),
        MenuItem::submenu(menu("PlantUML", items(starters::PLANTUML))),
        item(&starters::DOT),
    ]);
    menu("New Diagram", all)
}

fn file_menu(state: &MenuState) -> Menu {
    let mut recent: Vec<MenuItem> = state
        .recent
        .iter()
        .map(|p| MenuItem::action(p.display().to_string(), OpenRecent { path: p.clone() }))
        .collect();
    if !recent.is_empty() {
        recent.push(MenuItem::separator());
    }
    recent.push(MenuItem::action("Clear Recent", ClearRecent).disabled(state.recent.is_empty()));
    menu(
        "File",
        vec![
            MenuItem::action("New", New),
            MenuItem::submenu(new_menu()),
            MenuItem::action("Open...", Open),
            MenuItem::submenu(menu("Open Recent", recent)),
            MenuItem::separator(),
            MenuItem::action("Save", Save),
            MenuItem::action("Save As...", SaveAs),
            MenuItem::action("Reload", Reload),
            MenuItem::separator(),
            MenuItem::action("Export as PNG...", ExportPng),
            MenuItem::action("Export as SVG...", ExportSvg),
            MenuItem::action("Export as PDF...", ExportPdf),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ],
    )
}

fn edit_menu() -> Menu {
    menu(
        "Edit",
        vec![
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", text::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", text::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", text::Paste, OsAction::Paste),
            MenuItem::action("Copy Image", CopyImage),
            MenuItem::separator(),
            MenuItem::action("Find...", Find),
            MenuItem::action("Find and Replace...", Replace),
            MenuItem::separator(),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            MenuItem::action("Select Next Node", SelectNext),
            MenuItem::action("Select Previous Node", SelectPrevious),
            MenuItem::action("Deselect", Deselect),
        ],
    )
}

fn view_menu(state: &MenuState) -> Menu {
    let appearance = [
        ("Follow System", Appearance::System),
        ("Light", Appearance::Light),
        ("Dark", Appearance::Dark),
    ]
    .map(|(name, appearance)| {
        let item = match appearance {
            Appearance::System => MenuItem::action(name, AppearanceSystem),
            Appearance::Light => MenuItem::action(name, AppearanceLight),
            Appearance::Dark => MenuItem::action(name, AppearanceDark),
        };
        item.checked(state.appearance == appearance)
    });
    let pan = [
        ("Left", Pan::new(PAN_STEP, 0.0)),
        ("Right", Pan::new(-PAN_STEP, 0.0)),
        ("Up", Pan::new(0.0, PAN_STEP)),
        ("Down", Pan::new(0.0, -PAN_STEP)),
    ]
    .map(|(name, pan)| MenuItem::action(name, pan));
    let mut items = vec![
        MenuItem::action("Source Pane", ToggleSource).checked(state.source),
        MenuItem::action("Styles Panel", ToggleStyles).checked(state.styles),
        MenuItem::separator(),
        MenuItem::action("Zoom In", ZoomIn),
        MenuItem::action("Zoom Out", ZoomOut),
        MenuItem::action("Actual Size", ActualSize),
        MenuItem::action("Fit Window", FitWindow),
        MenuItem::action("Zoom to Selection", ZoomToSelection),
        MenuItem::submenu(menu("Pan", pan.into())),
        MenuItem::separator(),
        MenuItem::submenu(menu("Appearance", appearance.into())),
    ];
    // macOS adds its own full screen item to the View menu.
    if IN_WINDOW_MENUS {
        items.push(MenuItem::action("Full Screen", ToggleFullScreen).checked(state.full_screen));
    }
    menu("View", items)
}

fn diagram_menu(state: &MenuState) -> Menu {
    let directions = DIRECTIONS.map(|(name, direction)| {
        MenuItem::action(
            name,
            SetDirection {
                direction,
                subgraph: None,
            },
        )
        .checked(state.direction == Some(direction))
        .disabled(state.direction.is_none())
    });
    let one = !state.more_diagrams;
    menu(
        "Diagram",
        vec![
            MenuItem::action("Add Node", AddNode),
            MenuItem::action("Add Node Before", AddNodeBefore),
            MenuItem::separator(),
            MenuItem::action("Rename", Rename),
            MenuItem::action("Delete", Delete),
            MenuItem::separator(),
            MenuItem::action("Reverse Edge", ReverseEdge),
            MenuItem::action("Longer Edge", LongerEdge),
            MenuItem::action("Shorter Edge", ShorterEdge),
            MenuItem::separator(),
            MenuItem::submenu(menu("Direction", directions.into())),
            MenuItem::action("Group", Group),
            MenuItem::action("Keep Together", KeepTogether),
            MenuItem::action("Move Earlier", MoveEarlier),
            MenuItem::action("Move Later", MoveLater),
            MenuItem::separator(),
            MenuItem::action("Next Diagram", NextDiagram).disabled(one),
            MenuItem::action("Previous Diagram", PreviousDiagram).disabled(one),
        ],
    )
}
