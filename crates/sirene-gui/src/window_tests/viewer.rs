//! The window's drawing in gpui's headless test platform (GUISHE-*).

use std::path::Path;

use super::common;

use crate::document::Document;
use crate::viewer::{MAX_ZOOM, MIN_ZOOM, POLL, Viewer};
use crate::{ActualSize, CloseWindow, FitWindow, Reload, ToggleSource};
use common::{SECONDARY, open, texts, write};
use gpui::{
    ExternalPaths, FileDropEvent, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, TouchPhase,
    VisualTestContext, point, px,
};
use sirene_core::scene::{Primitive, Segment, Theme};

#[gpui::test]
fn shows_a_file(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.mmd", "flowchart LR\nA[Alpha] --> B[Beta]\n");
    let (viewer, cx) = open(cx, Document::open(&path));
    assert_eq!(cx.window_title().as_deref(), Some("a.mmd"));
    assert_eq!(texts(&viewer, cx), ["Alpha", "Beta"]);
    viewer.read_with(cx, |v, _| {
        assert_eq!(v.status(), "a.mmd");
        assert_eq!(v.theme(), Theme::LIGHT);
    });
}

#[gpui::test]
fn new_documents_start_with_a_flowchart(cx: &mut TestAppContext) {
    let (viewer, cx) = open(cx, Document::untitled());
    assert_eq!(cx.window_title().as_deref(), Some("Untitled"));
    assert_eq!(texts(&viewer, cx), ["A", "B"]);
}

#[gpui::test]
fn reloads_when_the_file_changes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.mmd", "flowchart LR\nA --> B\n");
    let (viewer, cx) = open(cx, Document::open(&path));
    write(dir.path(), "a.mmd", "flowchart LR\nA --> B --> C\n");
    cx.executor().advance_clock(POLL);
    cx.run_until_parked();
    assert_eq!(texts(&viewer, cx), ["A", "B", "C"]);

    write(dir.path(), "a.mmd", "flowchart LR\nlinkStyle 4 color:red\n");
    cx.dispatch_action(Reload);
    cx.run_until_parked();
    let status = viewer.read_with(cx, |v, _| v.status());
    assert!(status.starts_with("2:11: error: "), "{status}");
}

/// A click on a problem in the status bar puts the source pane's cursor there, showing the
/// pane (GUISHE-7).
#[gpui::test]
fn the_status_bar_shows_its_problem(cx: &mut TestAppContext) {
    let src = "flowchart TD\n    A --> B\n    B --> C{Ok?\n";
    let (viewer, cx) = open(cx, Document::from_source(None, src.into()));
    cx.dispatch_action(ToggleSource);
    let start = viewer.read_with(cx, |v, _| {
        assert!(!v.show_source);
        let p = v.doc.status_problem().expect("an error");
        assert_eq!(p.severity, sirene_core::Severity::Error);
        p.range.start
    });
    let status = cx.debug_bounds("status").expect("the status is drawn");
    cx.simulate_click(
        status.origin + point(px(20.0), px(10.0)),
        Default::default(),
    );
    cx.run_until_parked();
    cx.update(|window, cx| {
        let v = viewer.read(cx);
        assert!(v.show_source);
        let editor = v.source.read(cx);
        assert_eq!(editor.cursor(), start);
        assert!(gpui::Focusable::focus_handle(editor, cx).is_focused(window));
    });

    // A status without a problem has nothing to show.
    viewer.update_in(cx, |v, window, cx| {
        v.set_document(
            Document::from_source(None, "flowchart TD\n    A --> B\n".into()),
            window,
            cx,
        );
        assert!(v.doc.status_problem().is_none());
    });
}

#[gpui::test]
fn zoom_keys(cx: &mut TestAppContext) {
    let (viewer, cx) = open(cx, Document::from_source(None, "flowchart\nA\n".into()));
    let zoom = |cx: &mut VisualTestContext| viewer.read_with(cx, |v, _| v.zoom);
    cx.simulate_keystrokes(&format!("{SECONDARY}-="));
    assert_eq!(zoom(cx), 1.25);
    cx.simulate_keystrokes(&format!("{SECONDARY}--"));
    cx.simulate_keystrokes(&format!("{SECONDARY}--"));
    assert_eq!(zoom(cx), 0.8);
    cx.simulate_keystrokes(&format!("{SECONDARY}-0"));
    assert_eq!(zoom(cx), 1.0);
    viewer.update(cx, |v, cx| v.set_zoom(100.0, cx));
    assert_eq!(zoom(cx), MAX_ZOOM);
    viewer.update(cx, |v, cx| v.set_zoom(0.0, cx));
    assert_eq!(zoom(cx), MIN_ZOOM);
}

#[gpui::test]
fn scrolling_pans_and_zooms(cx: &mut TestAppContext) {
    let (viewer, cx) = open(cx, Document::from_source(None, "flowchart\nA\n".into()));
    // Over the drawing, which is right of the source pane.
    let scroll = |modifiers| ScrollEvent {
        position: point(px(900.0), px(300.0)),
        delta: ScrollDelta::Pixels(point(px(3.0), px(-40.0))),
        modifiers,
        touch_phase: TouchPhase::Moved,
        ..Default::default()
    };
    cx.simulate_event(scroll(Modifiers::default()));
    viewer.read_with(cx, |v, _| {
        assert_eq!(v.pan, point(px(3.0), px(-40.0)));
        assert_eq!(v.zoom, 1.0);
    });
    let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));
    cx.simulate_event(scroll(secondary));
    viewer.read_with(cx, |v, _| {
        assert!((v.zoom - 0.2f32.exp()).abs() < 1e-4, "{}", v.zoom);
    });
    cx.dispatch_action(ActualSize);
    viewer.read_with(cx, |v, _| {
        assert_eq!((v.zoom, v.pan), (1.0, Default::default()))
    });
}

/// Dropped files open: the first here when the window is blank, the others in new ones.
#[gpui::test]
fn dropped_files_open(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let [a, b] = ["a.mmd", "b.mmd"].map(|name| write(dir.path(), name, "flowchart\nA\n"));
    let (viewer, vcx) = open(cx, Document::untitled());
    let drop = |vcx: &mut VisualTestContext, paths: &[&Path]| {
        // Over the source pane, which must not take the paths as text.
        let position = point(px(200.0), px(300.0));
        let paths = ExternalPaths(paths.iter().map(|p| p.to_path_buf()).collect());
        vcx.simulate_event(FileDropEvent::Entered { position, paths });
        vcx.simulate_event(FileDropEvent::Pending { position });
        vcx.simulate_event(FileDropEvent::Submit { position });
        vcx.run_until_parked();
    };
    drop(vcx, &[dir.path()]);
    let status = viewer.read_with(vcx, |v, _| v.status());
    assert!(status.contains("it is a directory"), "{status}");
    assert_eq!(vcx.windows().len(), 1);

    drop(vcx, &[&a, dir.path(), &b]);
    let shown = |v: &Viewer| v.doc.path.clone();
    assert_eq!(viewer.read_with(vcx, |v, _| shown(v)), Some(a.clone()));
    assert_eq!(vcx.windows().len(), 2);
    // One that a window shows already opens no other.
    drop(vcx, &[&a, &b]);
    assert_eq!(vcx.windows().len(), 2);
}

#[gpui::test]
fn fit_window(cx: &mut TestAppContext) {
    let chain: Vec<String> = (0..40)
        .map(|i| format!("N{i}[A long node label]"))
        .collect();
    let wide = format!("flowchart LR\n{}\n", chain.join(" --> "));
    let (viewer, cx) = open(cx, Document::from_source(None, wide));
    cx.dispatch_action(FitWindow);
    let (zoom, width) = cx.update(|window, cx| {
        let pane = window.viewport_size().width * 0.6;
        viewer.update(cx, |v, _| (v.zoom, v.scene(window).width / f32::from(pane)))
    });
    assert!(zoom < 1.0, "{zoom}");
    assert!((zoom * width - 1.0).abs() < 0.2, "{zoom} {width}");
}

#[gpui::test]
fn follows_the_appearance(cx: &mut TestAppContext) {
    let (viewer, cx) = open(cx, Document::from_source(None, "flowchart\nA\n".into()));
    viewer.update(cx, |v, cx| v.set_dark(true, cx));
    let background = cx.update(|window, cx| viewer.update(cx, |v, _| v.scene(window).background));
    assert_eq!(background, Theme::DARK.background);
    viewer.update(cx, |v, cx| v.set_dark(true, cx));
    viewer.read_with(cx, |v, _| assert_eq!(v.theme(), Theme::DARK));
    let kit_dark = cx.update(|_, cx| gpui::component::Theme::global(cx).is_dark());
    assert!(kit_dark);
}

/// Arcs, cubic jogs, and dashed strokes all reach the painter.
#[gpui::test]
fn paints_every_segment_kind(cx: &mut TestAppContext) {
    let src = "flowchart LR\nA((round)) -.-> B([pill]) --> C\nA --> D --> C\nA --> E --> F --> C\n";
    let (viewer, cx) = open(cx, Document::from_source(None, src.into()));
    let scene = cx.update(|window, cx| viewer.update(cx, |v, _| v.scene(window)));
    let segments = || {
        scene.elements.iter().flat_map(|e| match &e.primitive {
            Primitive::Path { segments, .. } => segments.as_slice(),
            _ => &[],
        })
    };
    assert!(segments().any(|s| matches!(s, Segment::Arc { .. })));
    assert!(segments().any(|s| matches!(s, Segment::Cubic { .. })));
    assert!(scene.elements.iter().any(|e| matches!(
        &e.primitive,
        Primitive::Path { stroke: Some(s), .. } if s.dash.is_some()
    )));
    cx.dispatch_action(FitWindow);
    cx.run_until_parked();
}

#[gpui::test]
fn close_window(cx: &mut TestAppContext) {
    let (_viewer, vcx) = open(cx, Document::untitled());
    vcx.dispatch_action(CloseWindow);
    vcx.run_until_parked();
    assert!(cx.windows().is_empty());
}

/// Two windows on one file would write over each other's edits.
#[gpui::test]
fn a_file_asked_for_while_it_opens_has_one_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let a = write(dir.path(), "a.mmd", "flowchart\nA\n");
    let b = write(dir.path(), "b.mmd", "flowchart\nB\n");
    cx.update(|cx| {
        crate::init(cx);
        crate::open_paths(std::slice::from_ref(&a), cx).detach();
        crate::open_paths(&[a.clone(), b, a.clone()], cx).detach();
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);

    // Closed, it opens again.
    for window in cx.windows() {
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
    }
    cx.run_until_parked();
    cx.update(|cx| crate::open_paths(&[a], cx).detach());
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
}

#[gpui::test]
fn open_windows_for_paths(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let a = write(dir.path(), "a.mmd", "flowchart\nA\n");
    cx.update(|cx| {
        crate::init(cx);
        crate::open_paths(&[a.clone(), dir.path().join("missing.mmd")], cx).detach();
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);

    // A file already open, however it is spelled, brings its window forward.
    let same = dir.path().join(".").join("a.mmd");
    cx.update(|cx| crate::open_paths(&[a.clone(), same, a.clone()], cx).detach());
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);

    // Including when a blank window is asked to show it.
    let (viewer, vcx) = open(cx, Document::untitled());
    viewer.update_in(vcx, |v, window, cx| {
        v.show_paths(std::slice::from_ref(&a), window, cx)
    });
    vcx.run_until_parked();
    assert_eq!(cx.windows().len(), 3);
    viewer.read_with(vcx, |v, _| assert!(v.is_blank()));
}
