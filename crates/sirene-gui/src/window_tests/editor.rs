//! The source pane and document editing in gpui's headless test platform (WYSIWY-*).

use super::common;

use crate::document::{Document, STARTER};
use crate::viewer::{POLL, Viewer};
use crate::{CloseWindow, New, NewDiagram, Open, Reload, Save, SaveAs};
use common::{SECONDARY, open, open_another, source, texts, write};
use futures::FutureExt;
use gpui::component::input::Position;
use gpui::{Entity, TestAppContext, VisualTestContext};

/// Types `text` at `line` and `column` (0-based) in the source pane.
fn type_at(
    viewer: &Entity<Viewer>,
    cx: &mut VisualTestContext,
    line: u32,
    column: u32,
    text: &str,
) {
    cx.update(|window, cx| {
        let editor = viewer.read(cx).source.clone();
        editor.update(cx, |s, cx| {
            s.focus(window, cx);
            s.set_cursor_position(Position::new(line, column), window, cx);
        });
    });
    cx.simulate_input(text);
    cx.run_until_parked();
}

fn title(cx: &mut VisualTestContext) -> String {
    cx.window_title().unwrap_or_default()
}

#[gpui::test]
fn the_pane_shows_the_source(cx: &mut TestAppContext) {
    let (viewer, cx) = open(cx, Document::untitled());
    assert_eq!(source(&viewer, cx), STARTER);
    viewer.read_with(cx, |v, _| assert!(v.show_source));
}

#[gpui::test]
fn typing_redraws_and_marks_the_document(cx: &mut TestAppContext) {
    let (viewer, cx) = open(cx, Document::untitled());
    type_at(&viewer, cx, 1, 11, " --> C");
    assert_eq!(source(&viewer, cx), "flowchart TD\n    A --> B --> C\n");
    assert_eq!(texts(&viewer, cx), ["A", "B", "C"]);
    assert_eq!(title(cx), "Untitled (edited)");
    assert_eq!(viewer.read_with(cx, |v, _| v.status()), "Untitled (edited)");

    cx.simulate_keystrokes(&format!("{SECONDARY}-z"));
    cx.run_until_parked();
    assert_eq!(source(&viewer, cx), STARTER);
    assert_eq!(title(cx), "Untitled");
}

#[gpui::test]
fn diagnostics_show_in_the_editor(cx: &mut TestAppContext) {
    let src = "flowchart\nclick Z cb\nlinkStyle 9 color:red\n";
    let (viewer, cx) = open(cx, Document::from_source(None, src.into()));
    let count = |viewer: &Entity<Viewer>, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let editor = viewer.read(cx).source.read(cx);
            editor.diagnostics().map_or(0, |d| d.len())
        })
    };
    assert_eq!(count(&viewer, cx), 2);
    // Deleting the bad `linkStyle` line clears its error.
    cx.update(|window, cx| {
        let editor = viewer.read(cx).source.clone();
        editor.update(cx, |s, cx| {
            s.replace_all("flowchart\nclick Z cb\n", window, cx)
        });
    });
    cx.run_until_parked();
    assert_eq!(count(&viewer, cx), 1);
    let status = viewer.read_with(cx, |v, _| v.status());
    assert!(status.starts_with("2:7: warning:"), "{status}");
}

#[gpui::test]
fn hiding_the_pane_keeps_its_text(cx: &mut TestAppContext) {
    let (viewer, cx) = open(cx, Document::untitled());
    type_at(&viewer, cx, 1, 11, " --> C");
    cx.simulate_keystrokes(&format!("{SECONDARY}-e"));
    viewer.read_with(cx, |v, _| assert!(!v.show_source));
    cx.simulate_keystrokes(&format!("{SECONDARY}-e"));
    viewer.read_with(cx, |v, _| assert!(v.show_source));
    assert_eq!(source(&viewer, cx), "flowchart TD\n    A --> B --> C\n");
}

#[gpui::test]
fn saves_to_the_file(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.mmd", "flowchart LR\nA --> B\n");
    let (viewer, cx) = open(cx, Document::open(&path));
    type_at(&viewer, cx, 1, 7, " --> C");
    assert_eq!(title(cx), "a.mmd (edited)");
    cx.simulate_keystrokes(&format!("{SECONDARY}-s"));
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "flowchart LR\nA --> B --> C\n"
    );
    assert_eq!(title(cx), "a.mmd");
}

#[gpui::test]
fn saving_untitled_asks_for_a_path(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("b.mmd");
    let (viewer, vcx) = open(cx, Document::untitled());
    type_at(&viewer, vcx, 1, 11, " --> C");
    vcx.dispatch_action(Save);
    vcx.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    let chosen = target.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "flowchart TD\n    A --> B --> C\n"
    );
    assert_eq!(title(vcx), "b.mmd");

    // Save As writes a copy elsewhere and shows it; a cancelled prompt changes nothing.
    let copy = dir.path().join("c.mmd");
    vcx.dispatch_action(SaveAs);
    vcx.run_until_parked();
    let chosen = copy.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    cx.run_until_parked();
    assert!(copy.exists());
    assert_eq!(title(vcx), "c.mmd");
    vcx.dispatch_action(SaveAs);
    vcx.run_until_parked();
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    assert_eq!(title(vcx), "c.mmd");
}

#[gpui::test]
fn failed_saves_show_the_error(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.mmd", "flowchart LR\nA\n");
    let (viewer, cx) = open(cx, Document::open(&path));
    type_at(&viewer, cx, 1, 1, " --> B");
    std::fs::remove_dir_all(dir.path()).unwrap();
    cx.dispatch_action(Save);
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Overwrite");
    cx.run_until_parked();
    let status = viewer.read_with(cx, |v, _| v.status());
    assert!(status.starts_with("cannot write "), "{status}");
    assert_eq!(title(cx), "a.mmd (edited)");
}

#[gpui::test]
fn disk_changes_reach_the_editor(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.mmd", "flowchart LR\nA --> B\nB --> C\n");
    let (viewer, cx) = open(cx, Document::open(&path));
    type_at(&viewer, cx, 2, 0, "");
    write(dir.path(), "a.mmd", "flowchart LR\nA --> B\nB --> D\n");
    cx.executor().advance_clock(POLL);
    cx.run_until_parked();
    assert_eq!(source(&viewer, cx), "flowchart LR\nA --> B\nB --> D\n");
    let line = cx.update(|_, cx| viewer.read(cx).source.read(cx).cursor_position().line);
    assert_eq!(line, 2);

    // Under unsaved edits the file's text waits until Reload.
    type_at(&viewer, cx, 1, 7, " --> X");
    write(dir.path(), "a.mmd", "flowchart LR\nA --> Theirs\n");
    cx.executor().advance_clock(POLL);
    cx.run_until_parked();
    assert_eq!(
        source(&viewer, cx),
        "flowchart LR\nA --> B --> X\nB --> D\n"
    );
    let status = viewer.read_with(cx, |v, _| v.status());
    assert_eq!(status, "a.mmd changed on disk; Reload discards your edits");
    // Reload asks before dropping the edits; Cancel keeps them.
    cx.dispatch_action(Reload);
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(
        source(&viewer, cx),
        "flowchart LR\nA --> B --> X\nB --> D\n"
    );
    cx.dispatch_action(Reload);
    cx.run_until_parked();
    cx.simulate_prompt_answer("Reload");
    cx.run_until_parked();
    assert_eq!(source(&viewer, cx), "flowchart LR\nA --> Theirs\n");
    assert_eq!(title(cx), "a.mmd");

    // Unedited, Reload does not ask.
    write(dir.path(), "a.mmd", "flowchart LR\nA --> Again\n");
    cx.dispatch_action(Reload);
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert_eq!(source(&viewer, cx), "flowchart LR\nA --> Again\n");
}

/// Reload on an Untitled document has no file to re-read: it neither asks nor drops the edits.
#[gpui::test]
fn reload_on_untitled_does_nothing(cx: &mut TestAppContext) {
    let (viewer, cx) = open(cx, Document::untitled());
    type_at(&viewer, cx, 1, 11, " --> C");
    cx.dispatch_action(Reload);
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert_eq!(source(&viewer, cx), "flowchart TD\n    A --> B --> C\n");
    assert_eq!(title(cx), "Untitled (edited)");
}

/// VISIO-12: a Visio drawing's source pane is read-only; another document shown in the same
/// window can be typed in again.
#[gpui::test]
fn package_source_pane_is_read_only(cx: &mut TestAppContext) {
    use crate::document::testpkg::{Builder, rect_geometry, shape, xform};
    let sh = shape(
        1,
        "",
        &format!("{}{}", xform(1.0, 1.0, 2.0, 1.0), rect_geometry(2.0, 1.0)),
    );
    let bytes = Builder::new().page(6.0, 4.0, &sh).build();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.vsdx");
    std::fs::write(&path, &bytes).unwrap();
    let (viewer, cx) = open(cx, Document::open(&path));
    type_at(&viewer, cx, 0, 0, "flowchart");
    assert_eq!(source(&viewer, cx), "");
    viewer.update_in(cx, |v, window, cx| {
        v.set_document(Document::untitled(), window, cx)
    });
    cx.run_until_parked();
    type_at(&viewer, cx, 1, 11, " --> C");
    assert_eq!(source(&viewer, cx), "flowchart TD\n    A --> B --> C\n");
}

/// Saving over changes made on disk asks first.
#[gpui::test]
fn saving_over_disk_changes_asks(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.mmd", "flowchart LR\nA\n");
    let (viewer, cx) = open(cx, Document::open(&path));
    type_at(&viewer, cx, 1, 1, " --> Mine");
    write(dir.path(), "a.mmd", "flowchart LR\nA --> Theirs\n");
    // Save before the next poll catches the external change.
    let saved = viewer.update_in(cx, |v, window, cx| v.save(window, cx));
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(saved.now_or_never(), Some(false));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "flowchart LR\nA --> Theirs\n"
    );
    assert_eq!(title(cx), "a.mmd (edited)");

    cx.dispatch_action(Save);
    cx.run_until_parked();
    cx.simulate_prompt_answer("Overwrite");
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "flowchart LR\nA --> Mine\n"
    );
    assert_eq!(title(cx), "a.mmd");
}

#[gpui::test]
fn closing_asks_about_unsaved_edits(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.mmd", "flowchart LR\nA\n");
    let (viewer, vcx) = open(cx, Document::open(&path));
    type_at(&viewer, vcx, 1, 1, " --> B");

    vcx.dispatch_action(CloseWindow);
    vcx.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);

    vcx.dispatch_action(CloseWindow);
    vcx.run_until_parked();
    cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "flowchart LR\nA --> B\n"
    );
}

#[gpui::test]
fn closing_can_drop_the_edits(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::untitled());
    type_at(&viewer, vcx, 1, 11, " --> C");
    let closes = vcx.update(|window, cx| viewer.update(cx, |v, cx| v.should_close(window, cx)));
    assert!(!closes);
    vcx.run_until_parked();
    cx.simulate_prompt_answer("Don't Save");
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn quitting_stops_at_cancel(cx: &mut TestAppContext) {
    let (_, vcx) = open(cx, Document::untitled());
    let unedited = vcx.update(|window, cx| {
        let viewer = crate::viewer_in(window, cx).unwrap();
        viewer.update(cx, |v, cx| v.should_close(window, cx))
    });
    assert!(unedited);
    let (edited, ecx) = open_another(cx, Document::untitled());
    type_at(&edited, ecx, 1, 11, " --> C");

    let quit = cx.update(crate::confirm_quit);
    cx.run_until_parked();
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(quit.now_or_never(), Some(false));

    let quit = cx.update(crate::confirm_quit);
    cx.run_until_parked();
    cx.simulate_prompt_answer("Don't Save");
    cx.run_until_parked();
    assert_eq!(quit.now_or_never(), Some(true));
}

#[gpui::test]
fn new_and_open(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let a = write(dir.path(), "a.mmd", "flowchart\nA\n");
    let b = write(dir.path(), "b.mmd", "flowchart\nB\n");
    let (viewer, vcx) = open(cx, Document::untitled());
    vcx.dispatch_action(New);
    vcx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);

    // A blank window shows the first file and opens the rest.
    vcx.dispatch_action(Open);
    vcx.run_until_parked();
    let (a2, b2) = (a.clone(), b.clone());
    cx.simulate_path_prompt_response(move |_| Some(vec![a2, b2]));
    cx.run_until_parked();
    assert_eq!(title(vcx), "a.mmd");
    assert_eq!(source(&viewer, vcx), "flowchart\nA\n");
    assert_eq!(cx.windows().len(), 3);

    // A window showing a file leaves Open to the app, which opens new windows for files not
    // already open and brings forward the windows of those that are.
    let c = write(dir.path(), "c.mmd", "flowchart\nC\n");
    vcx.dispatch_action(Open);
    vcx.run_until_parked();
    cx.simulate_path_prompt_response(move |_| Some(vec![b, c]));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 4);
    assert_eq!(title(vcx), "a.mmd");
}

/// File > New Diagram opens a document of the type chosen, saved under its language's extension.
#[gpui::test]
fn new_diagram_of_a_type(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (_, vcx) = open(cx, Document::untitled());
    let source_text = crate::starters::DOT.1;
    vcx.dispatch_action(NewDiagram {
        source: source_text,
    });
    vcx.run_until_parked();
    let window = *cx.windows().last().unwrap();
    assert_eq!(cx.windows().len(), 2);
    let viewer = window
        .update(cx, |_, window, cx| crate::viewer_in(window, cx).unwrap())
        .unwrap();
    let mut vcx = gpui::VisualTestContext::from_window(window, cx);
    assert_eq!(title(&mut vcx), "Untitled");
    assert_eq!(source(&viewer, &mut vcx), source_text);
    let suggested = |v: &gpui::Entity<crate::Viewer>, cx: &TestAppContext| {
        v.read_with(cx, |v, _| v.doc.suggested_name())
    };
    assert_eq!(suggested(&viewer, &vcx), "diagram.dot");
    // It is as blank as any new document, so Open shows its file there.
    let file = write(dir.path(), "a.puml", "@startuml\nA -> B\n@enduml\n");
    vcx.dispatch_action(Open);
    vcx.run_until_parked();
    cx.simulate_path_prompt_response(move |_| Some(vec![file]));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    assert_eq!(title(&mut vcx), "a.puml");
    assert_eq!(suggested(&viewer, &vcx), "diagram.puml");
}

#[gpui::test]
fn saving_unreadable_original_asks_before_overwrite(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("invalid.mmd");
    std::fs::write(&path, [0xff]).unwrap();
    let (viewer, cx) = open(cx, Document::open(&path));
    let saved = viewer.update_in(cx, |v, window, cx| v.save(window, cx));
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(saved.now_or_never(), Some(false));
    assert_eq!(std::fs::read(&path).unwrap(), [0xff]);
}
