//! Menus drawn in the window, Edit menu actions on text, the drawing's focus ring, and where
//! new windows open, in gpui's headless test platform (GUISHE-11, GUISHE-12).

use super::common;

use crate::document::{Document, STARTER};
use crate::{CASCADE, IN_WINDOW_MENUS, Redo, SelectAll, Undo};
use common::{open, open_another, source};
use gpui::component::GlobalState;
use gpui::component::input::Position;
use gpui::{Modifiers, OwnedMenuItem, TestAppContext, point, px};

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
    cx.update(|cx| crate::note_recent(&file, cx));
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
    assert_eq!(menus, ["sirene", "File", "Edit", "View", "Help"]);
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
