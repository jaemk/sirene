//! The menus, Edit menu actions on text, the drawing's focus ring, and where new windows open,
//! in gpui's headless test platform (GUISHE-11, GUISHE-12).

use super::common;

use crate::document::{Document, STARTER};
use crate::menu_bar::{IN_WINDOW_MENUS, MenuState, menus};
use crate::settings::Appearance;
use crate::{
    AppearanceDark, CASCADE, Delete, Deselect, Find, Redo, Rename, Replace, SelectAll, SelectNext,
    ToggleFullScreen, ToggleSource, ToggleStyles, Undo, key_bindings,
};
use common::{open, open_another, source};
use gpui::component::GlobalState;
use gpui::component::input::Position;
use gpui::{MenuItem, Modifiers, OwnedMenuItem, TestAppContext, point, px};
use sirene_core::flowchart::Direction;

fn names(items: &[OwnedMenuItem]) -> Vec<String> {
    items
        .iter()
        .flat_map(|i| match i {
            OwnedMenuItem::Action { name, .. } => vec![name.clone()],
            OwnedMenuItem::Submenu(m) => names(&m.items),
            _ => Vec::new(),
        })
        .collect()
}

#[gpui::test]
fn windows_draw_the_menus_without_a_platform_menu_bar(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    let has_bar = viewer.read_with(vcx, |v, _| v.menu_bar.is_some());
    assert_eq!(has_bar, IN_WINDOW_MENUS);
    // The drawn menus are the platform's.
    let (drawn, platform) = cx.update(|cx| {
        let drawn: Vec<String> = GlobalState::global(cx)
            .app_menus()
            .iter()
            .flat_map(|m| names(&m.items))
            .collect();
        let platform: Vec<String> = cx
            .get_menus()
            .expect("menus are set")
            .iter()
            .flat_map(|m| names(&m.items))
            .collect();
        (drawn, platform)
    });
    assert_eq!(drawn, platform);
    assert!(drawn.contains(&"Dark".to_owned()));
    assert!(drawn.contains(&"Export as SVG...".to_owned()));
    // The bar sits above the panes.
    let top = viewer.read_with(vcx, |v, _| v.drawing_area().origin.y);
    if IN_WINDOW_MENUS {
        assert!(top >= px(30.0), "{top:?}");
    } else {
        assert_eq!(top, px(0.0));
    }

    // Open Recent follows the recent files.
    let dir = tempfile::tempdir().unwrap();
    let file = common::write(dir.path(), "a.mmd", "flowchart\nA\n");
    cx.update(|cx| crate::settings::add_recent(&file, cx));
    cx.run_until_parked();
    let drawn: Vec<String> = cx.update(|cx| {
        GlobalState::global(cx)
            .app_menus()
            .iter()
            .flat_map(|m| names(&m.items))
            .collect()
    });
    let shown = std::fs::canonicalize(&file).unwrap().display().to_string();
    assert!(drawn.contains(&shown), "{drawn:?}");
}

/// The items of `items`, those in submenus too: name, checked, and disabled.
fn flat(items: &[OwnedMenuItem]) -> Vec<(String, bool, bool)> {
    items
        .iter()
        .flat_map(|i| match i {
            OwnedMenuItem::Action {
                name,
                checked,
                disabled,
                ..
            } => vec![(name.clone(), *checked, *disabled)],
            OwnedMenuItem::Submenu(m) => flat(&m.items),
            _ => Vec::new(),
        })
        .collect()
}

/// The names of the checked and of the disabled items of the menus set last.
fn marked(cx: &mut TestAppContext) -> (Vec<String>, Vec<String>) {
    let items = cx.update(|cx| {
        let menus = GlobalState::global(cx).app_menus();
        menus
            .iter()
            .flat_map(|m| flat(&m.items))
            .collect::<Vec<_>>()
    });
    let names = |keep: fn(&(String, bool, bool)) -> bool| {
        (items.iter().filter(|i| keep(i)))
            .map(|i| i.0.clone())
            .collect()
    };
    (names(|i| i.1), names(|i| i.2))
}

#[gpui::test]
fn the_menus_show_what_is_on(cx: &mut TestAppContext) {
    let (first, vcx) = open(cx, Document::untitled());
    vcx.update(|window, _| window.activate_window());
    vcx.run_until_parked();
    // One flowchart, drawn top to bottom, and no recent files.
    let (checked, disabled) = marked(vcx);
    assert_eq!(checked, ["Source Pane", "Follow System", "Top to Bottom"]);
    assert_eq!(
        disabled,
        ["Clear Recent", "Next Diagram", "Previous Diagram"]
    );

    vcx.dispatch_action(ToggleSource);
    vcx.dispatch_action(ToggleStyles);
    vcx.dispatch_action(AppearanceDark);
    vcx.run_until_parked();
    let (checked, _) = marked(vcx);
    assert_eq!(checked, ["Styles Panel", "Dark", "Top to Bottom"]);
    vcx.dispatch_action(crate::SetDirection {
        direction: Direction::LeftRight,
        subgraph: None,
    });
    vcx.run_until_parked();
    assert_eq!(marked(vcx).0, ["Styles Panel", "Dark", "Left to Right"]);

    // Each window's menus are its own; the setting is everyone's.
    let dir = tempfile::tempdir().unwrap();
    let blocks = "```mermaid\npie\n\"A\": 1\n```\n\n```mermaid\nflowchart\nA\n```\n";
    let file = common::write(dir.path(), "a.md", blocks);
    let (second, vcx) = open_another(cx, Document::open(&file));
    let (checked, disabled) = marked(vcx);
    // Hiding the source pane is remembered for the windows opened next. A pie has no direction.
    assert_eq!(checked, ["Dark"]);
    let directions = ["Top to Bottom", "Left to Right", "Bottom to Top"];
    assert!(directions.iter().all(|d| disabled.contains(&(*d).into())));
    assert!(!disabled.contains(&"Next Diagram".to_owned()));
    let states = |cx: &TestAppContext| {
        let state = |v: &crate::Viewer| v.menu_state.clone();
        (
            first.read_with(cx, |v, _| state(v)),
            second.read_with(cx, |v, _| state(v)),
        )
    };
    let (a, b) = states(vcx);
    assert!(a.styles && !b.styles);
    assert!(!a.more_diagrams && b.more_diagrams);
    assert_eq!(
        (a.appearance, b.appearance),
        (Appearance::Dark, Appearance::Dark)
    );
}

/// The menus of the platform follow the window used last (GUISHE-12).
#[gpui::test]
fn the_platform_menus_follow_the_active_window(cx: &mut TestAppContext) {
    let (first, vcx) = open(cx, Document::untitled());
    let front = |cx: &mut TestAppContext, v: &gpui::Entity<crate::Viewer>| {
        cx.update(|cx| crate::menu_bar::is_front(v.entity_id(), cx))
    };
    assert!(front(vcx, &first));
    let (second, other) = open_another(vcx, Document::untitled());
    assert!(front(other, &second) && !front(other, &first));
    vcx.update(|window, _| window.activate_window());
    vcx.run_until_parked();
    assert!(front(vcx, &first) && !front(vcx, &second));
}

/// Every action is in a menu, has a key, or is in the drawing's right-click menu (GUISHE-5).
#[gpui::test]
fn every_action_can_be_reached(cx: &mut TestAppContext) {
    fn actions(items: &[MenuItem], names: &mut Vec<String>) {
        for item in items {
            match item {
                MenuItem::Action { action, .. } => names.push(action.name().to_owned()),
                MenuItem::Submenu(m) => actions(&m.items, names),
                _ => {}
            }
        }
    }
    cx.update(crate::init);
    let state = MenuState {
        recent: vec!["/a.mmd".into(), "/b/c.mmd".into()],
        ..MenuState::default()
    };
    let mut reached = Vec::new();
    for m in menus(&state) {
        // A longer popup scrolls, which nothing shows.
        assert!(
            m.items.len() <= 20,
            "{} has {} items",
            m.name,
            m.items.len()
        );
        actions(&m.items, &mut reached);
    }
    let no_state = menus(&MenuState::default());
    let mut without = Vec::new();
    for m in &no_state {
        actions(&m.items, &mut without);
    }
    assert_eq!(reached.len(), without.len() + 2, "one item a recent file");
    reached.extend((key_bindings().iter()).map(|k| k.action().name().to_owned()));
    let missing: Vec<&str> = cx.update(|cx| {
        (cx.all_action_names().iter().copied())
            .filter(|name| name.starts_with("sirene::"))
            .filter(|name| !reached.iter().any(|r| r == name))
            .map(|name| name.trim_start_matches("sirene::"))
            .collect()
    });
    let mut missing: Vec<&str> = missing
        .into_iter()
        // On macOS only.
        .filter(|name| {
            cfg!(target_os = "macos")
                || !["Hide", "HideOthers", "ShowAll", "Minimize", "ZoomWindow"].contains(name)
        })
        .collect();
    missing.sort_unstable();
    assert_eq!(
        missing,
        [
            "AddMember",
            "AddShape",
            "ConnectFrom",
            "ConnectTo",
            "MoveTo",
            "RemoveMember",
            "SetArrows",
            "SetCardinality",
            "SetIdentifying",
            "SetMessageArrow",
            "SetRelationKind",
            "SetRelationshipType",
            "SetShape",
            "SetStroke",
            "Ungroup",
        ]
    );
}

#[gpui::test]
fn the_window_fills_the_screen(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    vcx.update(|window, _| window.activate_window());
    for full in [true, false] {
        vcx.dispatch_action(ToggleFullScreen);
        vcx.run_until_parked();
        assert_eq!(vcx.update(|window, _| window.is_fullscreen()), full);
        // The platform reports the new size, which the test one leaves to the test.
        let size = vcx.update(|window, _| window.viewport_size());
        vcx.simulate_resize(size + gpui::size(px(1.0), px(0.0)));
        vcx.run_until_parked();
        assert_eq!(viewer.read_with(vcx, |v, _| v.menu_state.full_screen), full);
    }
}

/// Find searches the source from the drawing too, and shows a hidden source pane.
#[gpui::test]
fn find_searches_the_source(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    vcx.update(|window, _| window.activate_window());
    let search = |vcx: &mut gpui::VisualTestContext| {
        vcx.update(|_, cx| {
            let editor = viewer.read(cx).source.read(cx);
            let session = editor.search_session();
            let found = session.matcher.len();
            (session.open, session.replace_mode, found)
        })
    };
    vcx.dispatch_action(ToggleSource);
    vcx.run_until_parked();
    assert!(!viewer.read_with(vcx, |v, _| v.show_source));
    vcx.simulate_keystrokes(&format!("{}-f", common::SECONDARY));
    vcx.run_until_parked();
    assert!(viewer.read_with(vcx, |v, _| v.show_source));
    assert_eq!(search(vcx), (true, false, 0));
    // The search field has the keyboard.
    vcx.simulate_input("B");
    vcx.run_until_parked();
    assert_eq!(source(&viewer, vcx), STARTER);
    assert_eq!(search(vcx), (true, false, 1));
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert!(!search(vcx).0);
    vcx.dispatch_action(Replace);
    vcx.run_until_parked();
    assert!(search(vcx).1);
    vcx.dispatch_action(Find);
    vcx.run_until_parked();
    assert_eq!(search(vcx), (true, false, 1));
}

/// The Diagram menu's items act on the drawing while the source pane has the keyboard, but their
/// keys are the drawing's.
#[gpui::test]
fn menu_items_act_on_the_drawing_from_the_source_pane(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    vcx.update(|window, _| window.activate_window());
    vcx.run_until_parked();
    assert!(!vcx.update(|window, cx| viewer.read(cx).drawing_focused(window)));
    let pan = viewer.read_with(vcx, |v, _| v.pan);
    vcx.dispatch_action(crate::Pan::new(5.0, 0.0));
    vcx.dispatch_action(SelectNext);
    vcx.run_until_parked();
    let moved = viewer.read_with(vcx, |v, _| v.pan);
    assert_eq!(moved, pan + point(px(5.0), px(0.0)));
    assert_eq!(viewer.read_with(vcx, |v, _| v.selected_nodes()), ["A"]);
    vcx.dispatch_action(Deselect);
    vcx.dispatch_action(SelectNext);
    vcx.dispatch_action(Rename);
    vcx.run_until_parked();
    vcx.simulate_input("Start");
    vcx.simulate_keystrokes("enter");
    vcx.run_until_parked();
    assert_eq!(source(&viewer, vcx), "flowchart TD\n    A[Start] --> B\n");
    vcx.dispatch_action(Delete);
    vcx.run_until_parked();
    assert_eq!(source(&viewer, vcx), "flowchart TD\n    B\n");
}

/// Undo and Redo have the same keys in the source pane and on the drawing.
#[gpui::test]
fn redo_has_its_keys_everywhere(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    vcx.update(|window, _| window.activate_window());
    let redos: &[&str] = if cfg!(target_os = "macos") {
        &["cmd-shift-z"]
    } else {
        &["ctrl-shift-z", "ctrl-y"]
    };
    vcx.update(|window, cx| {
        let editor = viewer.read(cx).source.clone();
        editor.update(cx, |s, cx| {
            s.set_cursor_position(Position::new(1, 11), window, cx)
        });
    });
    vcx.simulate_input(" --> C");
    vcx.run_until_parked();
    let undo = format!("{}-z", common::SECONDARY);
    let typed = source(&viewer, vcx);
    for redo in redos {
        vcx.simulate_keystrokes(&undo);
        vcx.run_until_parked();
        assert_eq!(source(&viewer, vcx), STARTER, "{redo}");
        vcx.simulate_keystrokes(redo);
        vcx.run_until_parked();
        assert_eq!(source(&viewer, vcx), typed, "{redo}");
    }

    vcx.dispatch_action(ToggleSource);
    vcx.dispatch_action(crate::SetDirection {
        direction: Direction::LeftRight,
        subgraph: None,
    });
    vcx.run_until_parked();
    let turned = source(&viewer, vcx);
    assert_ne!(turned, typed);
    for redo in redos {
        vcx.simulate_keystrokes(&undo);
        vcx.run_until_parked();
        assert_eq!(source(&viewer, vcx), typed, "{redo}");
        vcx.simulate_keystrokes(redo);
        vcx.run_until_parked();
        assert_eq!(source(&viewer, vcx), turned, "{redo}");
    }
}

/// About shows the version in a dialog; Help names the docs and the issue tracker (GUISHE-15).
#[gpui::test]
fn about_and_help(cx: &mut TestAppContext) {
    let (title, detail) = crate::about();
    assert_eq!(title, format!("sirene {}", env!("CARGO_PKG_VERSION")));
    assert!(
        detail.contains("https://github.com/jaemk/sirene"),
        "{detail}"
    );
    let (_viewer, vcx) = open(cx, Document::untitled());
    vcx.dispatch_action(crate::About);
    vcx.run_until_parked();
    assert!(vcx.has_pending_prompt());
    vcx.simulate_prompt_answer("OK");
    vcx.run_until_parked();
    assert!(!vcx.has_pending_prompt());

    let menus: Vec<String> = cx.update(|cx| {
        cx.get_menus()
            .expect("menus are set")
            .iter()
            .map(|m| m.name.to_string())
            .collect()
    });
    let mut want = vec!["sirene", "File", "Edit", "View", "Diagram", "Help"];
    if cfg!(target_os = "macos") {
        want.insert(5, "Window");
    }
    assert_eq!(menus, want);
    assert!(crate::DOCS_URL.starts_with("https://"));
    assert!(crate::KEYS_URL.starts_with(crate::DOCS_URL));
    assert!(crate::SETTINGS_URL.starts_with(crate::DOCS_URL));
}

#[gpui::test]
fn edit_menu_acts_on_the_source_text(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    vcx.update(|window, _| window.activate_window());
    vcx.update(|window, cx| {
        let editor = viewer.read(cx).source.clone();
        editor.update(cx, |s, cx| {
            s.focus(window, cx);
            s.set_cursor_position(Position::new(1, 11), window, cx);
        });
    });
    vcx.simulate_input(" --> C");
    vcx.run_until_parked();
    assert_ne!(source(&viewer, vcx), STARTER);

    vcx.dispatch_action(Undo);
    vcx.run_until_parked();
    assert_eq!(source(&viewer, vcx), STARTER);
    vcx.dispatch_action(Redo);
    vcx.run_until_parked();
    assert_eq!(source(&viewer, vcx), "flowchart TD\n    A --> B --> C\n");

    vcx.dispatch_action(SelectAll);
    vcx.run_until_parked();
    let selected = vcx.update(|_, cx| viewer.read(cx).source.read(cx).selected_value().to_string());
    assert_eq!(selected, source(&viewer, vcx));
    // The drawing's selection is untouched.
    assert!(viewer.read_with(vcx, |v, _| v.selection.is_empty()));
}

#[gpui::test]
fn the_drawing_shows_when_it_has_the_keyboard(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    vcx.update(|window, _| window.activate_window());
    vcx.run_until_parked();
    let focused = |vcx: &mut gpui::VisualTestContext| {
        vcx.update(|window, cx| viewer.read(cx).drawing_focused(window))
    };
    // The source pane has the keyboard at first.
    assert!(!focused(vcx));
    let area = viewer.read_with(vcx, |v, _| v.drawing_area());
    vcx.simulate_click(area.origin + point(px(5.0), px(5.0)), Modifiers::none());
    vcx.run_until_parked();
    assert!(focused(vcx));
}

#[gpui::test]
fn new_windows_cascade(cx: &mut TestAppContext) {
    let (_, first) = open(cx, Document::untitled());
    first.update(|window, _| window.activate_window());
    let a = first.update(|window, _| window.bounds());
    let (_, second) = open_another(cx, Document::untitled());
    let b = second.update(|window, _| window.bounds());
    assert_eq!(b.size, a.size);
    assert_eq!(b.origin, a.origin + point(px(CASCADE), px(CASCADE)));

    // So does one opened with the window's own key, over a Settings window opened since.
    second.update(|window, _| window.activate_window());
    cx.update(|cx| cx.dispatch_action(&crate::OpenSettings));
    cx.run_until_parked();
    second.update(|window, _| window.activate_window());
    second.simulate_keystrokes(&format!("{}-n", common::SECONDARY));
    second.run_until_parked();
    let newest = *cx.windows().last().expect("a window opened");
    let c = cx.update(|cx| newest.update(cx, |_, window, _| window.bounds()));
    let c = c.unwrap();
    assert_eq!(c.origin, b.origin + point(px(CASCADE), px(CASCADE)));
}
