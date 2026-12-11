//! Editor and drawing fonts, in gpui's headless test platform (GUISHE-14).

mod common;

use common::open;
use gpui::{Modifiers, TestAppContext, VisualTestContext};
use sirene_core::scene::{Primitive, Theme, font};
use sirene_gui::ToggleFonts;
use sirene_gui::document::Document;
use sirene_gui::export::Format;
use sirene_gui::settings::{self, Settings};

fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let bounds = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not shown"));
    vcx.simulate_click(bounds.center(), Modifiers::none());
    vcx.run_until_parked();
}

#[gpui::test]
fn the_panel_sets_text_sizes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings");
    cx.update(|cx| cx.set_global(Settings::load(file.clone())));
    let doc = common::write(dir.path(), "a.mmd", "flowchart LR\n  A --> B\n");
    let (viewer, vcx) = open(cx, Document::open(&doc));
    let sizes = |vcx: &mut VisualTestContext| {
        viewer.update_in(vcx, |v, window, _| {
            v.scene(window)
                .elements
                .iter()
                .filter_map(|e| match &e.primitive {
                    Primitive::Text { size, .. } => Some(*size),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    };
    let line_height = |vcx: &mut VisualTestContext| {
        viewer.read_with(vcx, |v, cx| v.source.read(cx).line_height().unwrap())
    };
    assert_eq!(sizes(vcx), [14.0, 14.0]);
    let before = line_height(vcx);

    vcx.dispatch_action(ToggleFonts);
    vcx.run_until_parked();
    click(vcx, "diagram-size-larger");
    assert_eq!(sizes(vcx), [15.0, 15.0]);
    assert_eq!(
        viewer.read_with(vcx, |v, _| v.theme()),
        Theme::LIGHT.with_font_size(15.0)
    );
    for _ in 0..3 {
        click(vcx, "editor-size-larger");
    }
    assert!(line_height(vcx) > before);
    let saved = Settings::load(file.clone());
    assert_eq!(saved.diagram_font.size, Some(15.0));
    assert!(saved.editor_font.size.is_some());

    click(vcx, "diagram-size-reset");
    click(vcx, "editor-size-reset");
    assert_eq!(sizes(vcx), [14.0, 14.0]);
    assert_eq!(line_height(vcx), before);
    assert_eq!(Settings::load(file).diagram_font.size, None);
}

#[gpui::test]
fn exports_use_the_diagram_font(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (viewer, vcx) = open(cx, Document::untitled());
    let svg = dir.path().join("a.svg");
    let set = |vcx: &mut VisualTestContext, family: &str| {
        vcx.update(|_, cx| {
            settings::update(cx, |s| s.diagram_font.family = Some(family.to_owned()));
        });
        vcx.run_until_parked();
    };

    set(vcx, "no such family 4f1c");
    assert!(!viewer.update(vcx, |v, cx| v.export_to(Format::Svg, &svg, cx)));
    let status = viewer.read_with(vcx, |v, _| v.status());
    assert!(status.contains("no installed font family"), "{status}");

    // A machine may have no system fonts.
    let Some(family) = font::families().into_iter().next() else {
        return;
    };
    set(vcx, &family);
    assert!(viewer.update(vcx, |v, cx| v.export_to(Format::Svg, &svg, cx)));
    let written = std::fs::read_to_string(&svg).unwrap();
    assert!(
        written.contains(&format!("font-family=\"'{family}', ")),
        "{written}"
    );
}
