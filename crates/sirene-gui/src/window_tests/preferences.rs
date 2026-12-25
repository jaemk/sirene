//! The Settings window, and what its settings do, in gpui's headless test platform (GUISHE-10,
//! GUISHE-14, GUISHE-16).

use super::common;

use std::path::Path;

use crate::document::Document;
use crate::export::Format;
use crate::preferences::{Preferences, tests::shown};
use crate::settings::{
    self, Appearance, Config, ExportBackground, ExportTheme, Files, FontChoice, Scroll, Settings,
};
use crate::viewer::Viewer;
use crate::{CloseWindow, OpenSettings};
use common::{SECONDARY, open, open_another};
use gpui::component::input::Position;
use gpui::component::setting::SettingItem;
use gpui::{
    Entity, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px,
};
use sirene_core::scene::png::Quality;
use sirene_core::scene::{Primitive, Theme, font};

/// Keeps the settings in `dir`.
fn use_settings(cx: &mut TestAppContext, dir: &Path) -> Files {
    let files = Files::in_dir(dir);
    cx.update(|cx| cx.set_global(Settings::load(files.clone())));
    files
}

/// The Settings window, opened from the menu.
fn open_settings(cx: &mut TestAppContext) -> (Entity<Preferences>, &'static mut VisualTestContext) {
    cx.update(|cx| cx.dispatch_action(&OpenSettings));
    cx.run_until_parked();
    let (handle, view) = cx.update(shown).expect("the Settings window is open");
    let vcx = VisualTestContext::from_window(handle, cx).into_mut();
    vcx.run_until_parked();
    (view, vcx)
}

fn configure(vcx: &mut VisualTestContext, f: impl FnOnce(&mut Config)) {
    vcx.update(|_, cx| settings::update(cx, f));
    vcx.run_until_parked();
}

fn text_sizes(viewer: &Entity<Viewer>, vcx: &mut VisualTestContext) -> Vec<f32> {
    viewer.update_in(vcx, |v, window, _| {
        let scene = v.scene(window);
        let sizes = scene.elements.iter().filter_map(|e| match &e.primitive {
            Primitive::Text { size, .. } => Some(*size),
            _ => None,
        });
        sizes.collect()
    })
}

/// There is one Settings window. It closes by its keys, and with the last diagram.
#[gpui::test]
fn the_window_opens_once_and_closes_with_the_last_diagram(cx: &mut TestAppContext) {
    let (_viewer, vcx) = open(cx, Document::untitled());
    vcx.update(|window, _| window.activate_window());
    vcx.simulate_keystrokes(&format!("{SECONDARY}-,"));
    vcx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    let (_, scx) = open_settings(cx);
    assert_eq!(cx.windows().len(), 2);
    // Its own key does not open another.
    scx.simulate_keystrokes(&format!("{SECONDARY}-,"));
    scx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    scx.simulate_keystrokes("escape");
    scx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);

    // The test platform leaves a closed window active.
    vcx.update(|window, _| window.activate_window());
    let (_, scx) = open_settings(cx);
    scx.simulate_keystrokes(&format!("{SECONDARY}-w"));
    scx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);

    let (_other, ocx) = open_another(cx, Document::untitled());
    ocx.update(|window, _| window.activate_window());
    open_settings(cx);
    ocx.dispatch_action(CloseWindow);
    ocx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    vcx.dispatch_action(CloseWindow);
    vcx.run_until_parked();
    assert!(cx.windows().is_empty());
}

/// Every setting has a control, which shows its default and can go back to it.
#[gpui::test]
fn every_setting_can_be_reset(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let files = use_settings(cx, dir.path());
    let (_viewer, _) = open(cx, Document::untitled());
    let (view, scx) = open_settings(cx);
    let resettable = |scx: &mut VisualTestContext| {
        scx.update(|_, cx| {
            let items = view.read(cx).items(cx).into_iter();
            let resettable = items.map(|i| match i {
                SettingItem::Item { field, .. } => field.is_resettable(cx),
                SettingItem::Element { .. } => false,
            });
            resettable.collect::<Vec<_>>()
        })
    };
    assert_eq!(resettable(scx), [false; 13]);
    let font = || FontChoice {
        family: Some("Fira Code".to_owned()),
        size: Some(16.5),
    };
    configure(scx, |c| {
        *c = Config {
            appearance: Appearance::Dark,
            scroll: Scroll::Zoom,
            editor_font: font(),
            line_numbers: false,
            wrap: false,
            tab_size: 4,
            completion: false,
            diagram_font: font(),
            export_theme: ExportTheme::Light,
            export_background: ExportBackground::Transparent,
            png_quality: Quality::Draft,
        }
    });
    assert_eq!(resettable(scx), [true; 13]);
    let saved = std::fs::read_to_string(&files.settings).unwrap();
    assert_eq!(saved.lines().count(), 13);
    scx.update(|window, cx| {
        for item in view.read(cx).items(cx) {
            if let SettingItem::Item { field, .. } = item {
                field.reset(window, cx);
            }
        }
    });
    scx.run_until_parked();
    assert_eq!(resettable(scx), [false; 13]);
    assert_eq!(std::fs::read_to_string(&files.settings).unwrap(), "");
}

/// The file is written with every key in a comment when there is none, and opened.
#[gpui::test]
fn opens_the_settings_file(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let files = use_settings(cx, &dir.path().join("conf"));
    let (_viewer, _) = open(cx, Document::untitled());
    let (view, scx) = open_settings(cx);
    let button = scx
        .debug_bounds("open-settings-file")
        .expect("the button is shown");
    scx.simulate_click(button.center(), Modifiers::none());
    scx.run_until_parked();
    let written = std::fs::read_to_string(&files.settings).unwrap();
    assert_eq!(written, Config::template());
    assert_eq!(view.read_with(scx, |v, cx| v.problems(cx)), [""; 0]);
    // One that exists is opened as it is.
    std::fs::write(&files.settings, "# mine\n").unwrap();
    view.update(scx, |v, cx| v.open_file(cx));
    assert_eq!(
        std::fs::read_to_string(&files.settings).unwrap(),
        "# mine\n"
    );
}

/// A change made to the file is applied to open windows, and its mistakes are listed.
#[gpui::test]
fn follows_the_file(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let files = use_settings(cx, dir.path());
    let (viewer, vcx) = open(cx, Document::untitled());
    let (view, scx) = open_settings(cx);
    cx.update(settings::watch);
    let edit = |cx: &mut TestAppContext, text: &str| {
        std::fs::write(&files.settings, text).unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
    };
    edit(cx, "appearance = dark\ndiagram_font_size = 20\n");
    assert_eq!(
        viewer.read_with(vcx, |v, _| v.theme()),
        Theme::DARK.with_font_size(20.0)
    );
    edit(cx, "a = 1\nb = 1\nc = 1\nd = 1\ne = 1\n");
    assert_eq!(viewer.read_with(vcx, |v, _| v.theme()), Theme::LIGHT);
    assert_eq!(
        view.read_with(scx, |v, cx| v.problems(cx)),
        [
            "line 1: unknown key 'a'",
            "line 2: unknown key 'b'",
            "line 3: unknown key 'c'",
            "and 2 more"
        ]
    );
    // A file being replaced is missing for a moment.
    edit(cx, "appearance = dark\n");
    std::fs::remove_file(&files.settings).unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(viewer.read_with(vcx, |v, _| v.theme()), Theme::DARK);
}

#[gpui::test]
fn text_sizes_are_applied(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    let line_height = |vcx: &mut VisualTestContext| {
        viewer.read_with(vcx, |v, cx| v.source.read(cx).line_height().unwrap())
    };
    assert_eq!(text_sizes(&viewer, vcx), [14.0, 14.0]);
    let before = line_height(vcx);
    configure(vcx, |c| {
        c.diagram_font.size = Some(15.0);
        c.editor_font.size = Some(24.0);
    });
    assert_eq!(text_sizes(&viewer, vcx), [15.0, 15.0]);
    assert!(line_height(vcx) > before);
    configure(vcx, |c| *c = Config::default());
    assert_eq!(text_sizes(&viewer, vcx), [14.0, 14.0]);
    assert_eq!(line_height(vcx), before);
}

/// The source pane's settings are applied to open windows and to new ones.
#[gpui::test]
fn the_source_pane_follows_its_settings(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    vcx.update(|window, _| window.activate_window());
    /// The source after Tab at the start of its second line.
    fn indented(viewer: &Entity<Viewer>, vcx: &mut VisualTestContext) -> String {
        vcx.update(|window, cx| {
            let editor = viewer.read(cx).source.clone();
            editor.update(cx, |s, cx| {
                s.set_value("flowchart\nA", window, cx);
                s.focus(window, cx);
                s.set_cursor_position(Position::new(1, 0), window, cx);
            });
        });
        vcx.simulate_keystrokes("tab");
        vcx.run_until_parked();
        common::source(viewer, vcx)
    }
    assert_eq!(indented(&viewer, vcx), "flowchart\n  A");
    configure(vcx, |c| c.tab_size = 4);
    assert_eq!(indented(&viewer, vcx), "flowchart\n    A");
    let (other, ocx) = open_another(cx, Document::untitled());
    ocx.update(|window, _| window.activate_window());
    assert_eq!(indented(&other, ocx), "flowchart\n    A");
}

/// Scrolling pans or zooms, and does the other with the secondary modifier (GUISHE-3).
#[gpui::test]
fn scrolling_pans_or_zooms(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    let scroll = |vcx: &mut VisualTestContext, modifiers: Modifiers| {
        let (zoom, area) = viewer.read_with(vcx, |v, _| (v.zoom, v.drawing_area()));
        vcx.simulate_event(ScrollEvent {
            position: area.center(),
            delta: ScrollDelta::Pixels(point(px(0.0), px(40.0))),
            modifiers,
            ..Default::default()
        });
        vcx.run_until_parked();
        viewer.read_with(vcx, |v, _| v.zoom) != zoom
    };
    let secondary = vcx.update(|_, cx| Modifiers::secondary_key(cx));
    assert!(!scroll(vcx, Modifiers::none()));
    assert!(scroll(vcx, secondary));
    configure(vcx, |c| c.scroll = Scroll::Zoom);
    assert!(scroll(vcx, Modifiers::none()));
    assert!(!scroll(vcx, secondary));
}

#[gpui::test]
fn exports_use_the_diagram_font(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (viewer, vcx) = open(cx, Document::untitled());
    let svg = dir.path().join("a.svg");
    configure(vcx, |c| {
        c.diagram_font.family = Some("no such family 4f1c".to_owned())
    });
    assert!(!viewer.update(vcx, |v, cx| v.export_to(Format::Svg, &svg, cx)));
    let status = viewer.read_with(vcx, |v, _| v.status());
    assert!(status.contains("no installed font family"), "{status}");

    // A machine may have no system fonts.
    let Some(family) = font::families().into_iter().next() else {
        return;
    };
    configure(vcx, |c| c.diagram_font.family = Some(family.clone()));
    assert!(viewer.update(vcx, |v, cx| v.export_to(Format::Svg, &svg, cx)));
    let written = std::fs::read_to_string(&svg).unwrap();
    assert!(
        written.contains(&format!("font-family=\"'{family}', ")),
        "{written}"
    );
}

/// Exports take their colors and detail from the settings (GUISHE-9).
#[gpui::test]
fn exports_use_the_chosen_colors_and_quality(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (viewer, vcx) = open(cx, Document::untitled());
    let export = |vcx: &mut VisualTestContext, format: Format| {
        let path = dir.path().join("a").with_extension(format.extension());
        assert!(viewer.update(vcx, |v, cx| v.export_to(format, &path, cx)));
        std::fs::read(path).unwrap()
    };
    let light = export(vcx, Format::Svg);
    configure(vcx, |c| c.appearance = Appearance::Dark);
    let dark = export(vcx, Format::Svg);
    assert_ne!(light, dark);
    configure(vcx, |c| c.export_theme = ExportTheme::Light);
    assert_eq!(export(vcx, Format::Svg), light);
    configure(vcx, |c| {
        c.appearance = Appearance::Light;
        c.export_theme = ExportTheme::Dark;
    });
    assert_eq!(export(vcx, Format::Svg), dark);
    configure(vcx, |c| c.export_background = ExportBackground::Transparent);
    let clear = String::from_utf8(export(vcx, Format::Svg)).unwrap();
    let dark = String::from_utf8(dark).unwrap();
    let page = "<rect width=\"100%\" height=\"100%\" fill=\"#1e1e1e\"/>\n";
    assert_eq!(clear, dark.replacen(page, "", 1));

    /// A PNG's width, from its header.
    fn width(png: &[u8]) -> u32 {
        u32::from_be_bytes([png[16], png[17], png[18], png[19]])
    }
    let fine = width(&export(vcx, Format::Png));
    configure(vcx, |c| c.png_quality = Quality::Draft);
    let draft = width(&export(vcx, Format::Png));
    assert!(fine >= draft * 3, "{fine} {draft}");
}
