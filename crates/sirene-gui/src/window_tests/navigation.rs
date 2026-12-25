//! Moving around the drawing in gpui's headless test platform (GUISHE-8).

use super::common;

use crate::document::Document;
use crate::drawing::Item;
use crate::navigation::{PAN_FAR, PAN_STEP, SELECTION_ZOOM};
use crate::viewer::Viewer;
use crate::{ActualSize, Pan, ZoomToSelection};
use common::{SECONDARY, open};
use gpui::{
    Entity, Modifiers, MouseButton, PinchEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, point, px,
};

fn node(id: &str) -> Item {
    Item::Node(id.to_owned())
}

/// A left-to-right chain of `n` nodes, wider than the window.
fn wide(n: usize) -> String {
    let chain: Vec<String> = (0..n).map(|i| format!("N{i}[A long node label]")).collect();
    format!("flowchart LR\n{}\n", chain.join(" --> "))
}

/// Opens `src` in an active window, with the drawing focused.
fn open_src(
    cx: &mut TestAppContext,
    src: &str,
) -> (Entity<Viewer>, &'static mut VisualTestContext) {
    let (viewer, cx) = open(cx, Document::from_source(None, src.to_owned()));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    // Bottom right of the drawing area is empty in every test diagram.
    let area = viewer.read_with(cx, |v, _| v.drawing_area());
    let corner = area.origin + point(area.size.width - px(5.0), area.size.height - px(5.0));
    cx.simulate_click(corner, Modifiers::none());
    cx.run_until_parked();
    (viewer, cx)
}

fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn zoom_pan(viewer: &Entity<Viewer>, cx: &mut VisualTestContext) -> (f32, Point<Pixels>) {
    viewer.read_with(cx, |v, _| (v.zoom, v.pan))
}

fn selection(viewer: &Entity<Viewer>, cx: &mut VisualTestContext) -> Vec<Item> {
    viewer.read_with(cx, |v, _| v.selection.clone())
}

/// Whether `item` is drawn wholly inside the drawing area.
fn in_view(viewer: &Entity<Viewer>, cx: &mut VisualTestContext, item: &Item) -> bool {
    cx.update(|window, cx| {
        viewer.update(cx, |v, _| {
            let (lo, hi) = v.item_bounds(item, window).expect("item is drawn");
            let a = v.drawing_area();
            lo.x >= a.origin.x
                && lo.y >= a.origin.y
                && hi.x <= a.origin.x + a.size.width
                && hi.y <= a.origin.y + a.size.height
        })
    })
}

#[gpui::test]
fn large_drawings_fit_on_open(cx: &mut TestAppContext) {
    let (viewer, vcx) = open(cx, Document::from_source(None, wide(20)));
    let (zoom, pan) = zoom_pan(&viewer, vcx);
    assert!(zoom < 1.0, "{zoom}");
    assert_eq!(pan, Point::default());
    let width = vcx.update(|window, cx| viewer.update(cx, |v, _| v.scene(window).width));
    // Inside the frame: a margin all around, and below the shape bar.
    let frame = viewer.read_with(vcx, |v, _| v.frame());
    assert!(
        (zoom * width - f32::from(frame.size.width)).abs() < 2.0,
        "{zoom} {width}"
    );

    // Small drawings are not magnified.
    let (small, vcx) =
        common::open_another(cx, Document::from_source(None, "flowchart\nA\n".into()));
    assert_eq!(zoom_pan(&small, vcx).0, 1.0);

    // Showing another document in a blank window fits it too.
    let (blank, vcx) = common::open_another(cx, Document::untitled());
    let dir = tempfile::tempdir().unwrap();
    let path = common::write(dir.path(), "wide.mmd", &wide(40));
    blank.update_in(vcx, |v, window, cx| v.show_paths(&[path], window, cx));
    vcx.run_until_parked();
    assert!(zoom_pan(&blank, vcx).0 < 1.0);
}

#[gpui::test]
fn zoom_to_selection(cx: &mut TestAppContext) {
    let (viewer, cx) = open_src(cx, &wide(40));
    cx.dispatch_action(ActualSize);
    // Nothing selected: nothing happens.
    cx.dispatch_action(ZoomToSelection);
    assert_eq!(zoom_pan(&viewer, cx), (1.0, Point::default()));

    let far = node("N30");
    viewer.update(cx, |v, cx| v.select(vec![far.clone()], cx));
    keys(cx, &format!("{SECONDARY}-8"));
    let (zoom, _) = zoom_pan(&viewer, cx);
    assert_eq!(zoom, SELECTION_ZOOM);
    assert!(in_view(&viewer, cx, &far));
    let center = cx
        .update(|window, cx| viewer.update(cx, |v, _| v.item_center(&far, window)))
        .unwrap();
    let mid = viewer.read_with(cx, |v, _| v.frame()).center();
    assert!((center.x - mid.x).abs() < px(1.0) && (center.y - mid.y).abs() < px(1.0));

    // A wide selection zooms out to fit it.
    let ten: Vec<Item> = (0..10).map(|i| node(&format!("N{i}"))).collect();
    viewer.update(cx, |v, cx| v.select(ten.clone(), cx));
    cx.dispatch_action(ZoomToSelection);
    assert!(zoom_pan(&viewer, cx).0 < 1.0);
    for item in [&ten[0], &ten[9]] {
        assert!(in_view(&viewer, cx, item), "{item:?}");
    }
}

/// Zooming keeps what is under the pointer in place, and a key what is in the middle.
#[gpui::test]
fn zooming_keeps_its_place(cx: &mut TestAppContext) {
    let (viewer, cx) = open_src(cx, "flowchart TD\nA --> B --> C\n");
    let center = |cx: &mut VisualTestContext, id: &str| {
        cx.update(|window, cx| viewer.update(cx, |v, _| v.item_center(&node(id), window)))
            .unwrap()
    };
    let near = |a: Point<Pixels>, b: Point<Pixels>| {
        assert!(
            (a.x - b.x).abs() < px(0.1) && (a.y - b.y).abs() < px(0.1),
            "{a:?} {b:?}"
        );
    };
    let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));
    let at = center(cx, "C");
    let start = center(cx, "A");
    // In until the drawing is larger than the window, and out until it is smaller again.
    for lines in [-5.0, -5.0, -5.0, 5.0, 5.0, 5.0] {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Lines(point(0.0, lines)),
            modifiers: secondary,
            ..Default::default()
        });
        near(center(cx, "C"), at);
    }
    near(center(cx, "A"), start);
    let zoom = zoom_pan(&viewer, cx).0;
    assert!((zoom - 1.0).abs() < 1e-3, "{zoom}");

    let at = center(cx, "A");
    cx.simulate_event(PinchEvent {
        position: at,
        delta: 0.5,
        ..Default::default()
    });
    let zoom = zoom_pan(&viewer, cx).0;
    assert!((zoom - 1.5).abs() < 1e-3, "{zoom}");
    near(center(cx, "A"), at);
    // No further than the smallest zoom, where the drawing stays too.
    for _ in 0..2 {
        cx.simulate_event(PinchEvent {
            position: at,
            delta: -2.0,
            ..Default::default()
        });
        assert_eq!(zoom_pan(&viewer, cx).0, crate::viewer::MIN_ZOOM);
        near(center(cx, "A"), at);
    }

    // The keys zoom at the middle, here of a selected node.
    viewer.update(cx, |v, cx| v.select(vec![node("B")], cx));
    cx.dispatch_action(ZoomToSelection);
    let middle = viewer.read_with(cx, |v, _| v.frame()).center();
    near(center(cx, "B"), middle);
    keys(cx, &format!("{SECONDARY}-="));
    near(center(cx, "B"), middle);
    keys(cx, &format!("{SECONDARY}--"));
    keys(cx, &format!("{SECONDARY}--"));
    near(center(cx, "B"), middle);
}

/// Dragging with the middle button pans from anywhere, and changes neither the selection nor the
/// diagram.
#[gpui::test]
fn the_middle_button_pans(cx: &mut TestAppContext) {
    let (viewer, cx) = open_src(cx, "flowchart TD\nA --> B\n");
    let from = cx
        .update(|window, cx| viewer.update(cx, |v, _| v.item_center(&node("A"), window)))
        .unwrap();
    let source = common::source(&viewer, cx);
    let (button, none) = (MouseButton::Middle, Modifiers::none());
    cx.simulate_mouse_down(from, button, none);
    cx.simulate_mouse_move(from + point(px(30.0), px(20.0)), button, none);
    cx.simulate_mouse_move(from + point(px(50.0), px(-10.0)), button, none);
    cx.simulate_mouse_up(from + point(px(50.0), px(-10.0)), button, none);
    let moved = point(px(50.0), px(-10.0));
    assert_eq!(zoom_pan(&viewer, cx).1, moved);
    assert!(selection(&viewer, cx).is_empty());
    assert_eq!(common::source(&viewer, cx), source);
    // Until it is let go.
    cx.simulate_mouse_move(from, None, none);
    assert_eq!(zoom_pan(&viewer, cx).1, moved);
}

#[gpui::test]
fn owners_of_items_that_exist(cx: &mut TestAppContext) {
    use sirene_core::scene::Owner;
    let (viewer, cx) = open_src(cx, "flowchart LR\nA --> B\n");
    let items = [
        node("B"),
        Item::Edge(0),
        node("gone"),
        Item::Edge(5),
        node("A"),
        node("B"),
    ];
    let owners = viewer.read_with(cx, |v, _| v.owners(&items));
    let expected = [
        Owner::Node(1),
        Owner::Edge(0),
        Owner::Node(0),
        Owner::Node(1),
    ];
    assert_eq!(owners, expected);
    let one = viewer.read_with(cx, |v, _| {
        items.iter().filter_map(|i| v.owner(i)).collect::<Vec<_>>()
    });
    assert_eq!(one, expected);
}

#[gpui::test]
fn arrow_keys_pan(cx: &mut TestAppContext) {
    let (viewer, cx) = open_src(cx, "flowchart\nA --> B\n");
    let pan = |cx: &mut VisualTestContext| zoom_pan(&viewer, cx).1;
    cx.dispatch_action(Pan::new(3.0, -4.0));
    assert_eq!(pan(cx), point(px(3.0), px(-4.0)));
    cx.dispatch_action(ActualSize);
    keys(cx, "right");
    assert_eq!(pan(cx), point(px(-PAN_STEP), px(0.0)));
    keys(cx, "shift-left");
    assert_eq!(pan(cx), point(px(PAN_FAR - PAN_STEP), px(0.0)));
    keys(cx, "down");
    keys(cx, "up");
    keys(cx, "up");
    assert_eq!(pan(cx), point(px(PAN_FAR - PAN_STEP), px(PAN_STEP)));

    // While a label is being edited, the arrows move its cursor instead.
    viewer.update_in(cx, |v, window, cx| v.edit_label(node("A"), window, cx));
    cx.run_until_parked();
    keys(cx, "up");
    keys(cx, "left");
    assert_eq!(pan(cx), point(px(PAN_FAR - PAN_STEP), px(PAN_STEP)));
}

#[gpui::test]
fn keyboard_selection(cx: &mut TestAppContext) {
    let (viewer, cx) = open_src(cx, "flowchart TD\nA --> B --> C\n");
    keys(cx, &format!("{SECONDARY}-a"));
    assert_eq!(
        selection(&viewer, cx),
        [
            node("A"),
            node("B"),
            node("C"),
            Item::Edge(0),
            Item::Edge(1)
        ]
    );
    viewer.update(cx, |v, cx| v.select(Vec::new(), cx));
    keys(cx, "tab");
    assert_eq!(selection(&viewer, cx), [node("A")]);
    keys(cx, "tab");
    keys(cx, "tab");
    assert_eq!(selection(&viewer, cx), [node("C")]);
    keys(cx, "tab");
    assert_eq!(selection(&viewer, cx), [node("A")]);
    keys(cx, "shift-tab");
    assert_eq!(selection(&viewer, cx), [node("C")]);
    viewer.update(cx, |v, cx| v.select(vec![Item::Edge(0)], cx));
    keys(cx, "shift-tab");
    assert_eq!(selection(&viewer, cx), [node("C")]);

    // Keys go to the label field while it is open.
    viewer.update_in(cx, |v, window, cx| v.edit_label(node("B"), window, cx));
    cx.run_until_parked();
    keys(cx, &format!("{SECONDARY}-a"));
    keys(cx, "tab");
    assert_eq!(selection(&viewer, cx), [node("C")]);
}

/// Select All and Tab work on the diagrams drawn from `other` that take drawing edits: lists of
/// items, sequence diagrams, mindmaps, and timelines (GUISHE-8, WYSIWY-21, WYSIWY-26..28).
#[gpui::test]
fn keyboard_selection_on_scene_diagrams(cx: &mut TestAppContext) {
    let (viewer, cx) = open_src(cx, "pie\n\"A\" : 1\n\"B\" : 2\n\"C\" : 3\n");
    keys(cx, &format!("{SECONDARY}-a"));
    assert_eq!(selection(&viewer, cx), [node("0"), node("1"), node("2")]);
    viewer.update(cx, |v, cx| v.select(Vec::new(), cx));
    keys(cx, "tab");
    assert_eq!(selection(&viewer, cx), [node("0")]);
    keys(cx, "shift-tab");
    keys(cx, "shift-tab");
    assert_eq!(selection(&viewer, cx), [node("1")]);

    let show = |viewer: &Entity<Viewer>, cx: &mut VisualTestContext, src: &str| {
        viewer.update_in(cx, |v, window, cx| {
            v.set_document(Document::from_source(None, src.to_owned()), window, cx);
            window.focus(&v.drawing_focus, cx);
        });
        cx.run_until_parked();
    };
    show(&viewer, cx, "sequenceDiagram\nA->>B: hi\nB->>A: ok\n");
    keys(cx, &format!("{SECONDARY}-a"));
    assert_eq!(
        selection(&viewer, cx),
        [node("A"), node("B"), Item::Edge(0), Item::Edge(1)]
    );
    viewer.update(cx, |v, cx| v.select(vec![Item::Edge(1)], cx));
    keys(cx, "tab");
    assert_eq!(selection(&viewer, cx), [node("A")]);
    keys(cx, "tab");
    keys(cx, "tab");
    assert_eq!(selection(&viewer, cx), [node("A")]);

    show(&viewer, cx, "mindmap\n  root\n    a\n    b\n");
    keys(cx, "shift-tab");
    assert_eq!(selection(&viewer, cx), [node("2")]);
    keys(cx, &format!("{SECONDARY}-a"));
    assert_eq!(selection(&viewer, cx), [node("0"), node("1"), node("2")]);

    show(&viewer, cx, "timeline\n2020 : a : b\n2021 : c\n");
    keys(cx, &format!("{SECONDARY}-a"));
    assert_eq!(
        selection(&viewer, cx),
        [
            node("0"),
            node("1"),
            Item::Edge(0),
            Item::Edge(1),
            Item::Edge(2)
        ]
    );
    keys(cx, "tab");
    assert_eq!(selection(&viewer, cx), [node("0")]);
}

/// Looking up many items on a scene diagram gives what looking each up does.
#[gpui::test]
fn owners_on_scene_diagrams(cx: &mut TestAppContext) {
    use sirene_core::scene::Owner;
    let (viewer, cx) = open_src(cx, "sequenceDiagram\nA->>B: hi\nB->>A: ok\n");
    let items = [
        node("B"),
        Item::Edge(1),
        node("gone"),
        Item::Edge(2),
        node("A"),
    ];
    let expected = [Owner::Node(1), Owner::Edge(1), Owner::Node(0)];
    let (owners, one) = viewer.read_with(cx, |v, _| {
        let one: Vec<_> = items.iter().filter_map(|i| v.owner(i)).collect();
        (v.owners(&items), one)
    });
    assert_eq!(owners, expected);
    assert_eq!(one, expected);

    viewer.update_in(cx, |v, window, cx| {
        let src = "timeline\n2020 : a : b\n2021 : c\n";
        v.set_document(Document::from_source(None, src.into()), window, cx)
    });
    cx.run_until_parked();
    let items = [
        node("1"),
        node("2"),
        Item::Edge(2),
        Item::Edge(3),
        node("x"),
    ];
    let owners = viewer.read_with(cx, |v, _| v.owners(&items));
    assert_eq!(owners, [Owner::Node(1), Owner::Edge(2)]);
}

#[gpui::test]
fn tab_brings_the_node_into_view(cx: &mut TestAppContext) {
    let (viewer, cx) = open_src(cx, &wide(40));
    cx.dispatch_action(ActualSize);
    viewer.update(cx, |v, cx| v.select(vec![node("N30")], cx));
    assert!(!in_view(&viewer, cx, &node("N30")));
    keys(cx, "tab");
    assert_eq!(selection(&viewer, cx), [node("N31")]);
    assert!(in_view(&viewer, cx, &node("N31")));
    assert_eq!(zoom_pan(&viewer, cx).0, 1.0);
    // A node already in view does not move the drawing.
    let pan = zoom_pan(&viewer, cx).1;
    keys(cx, "shift-tab");
    assert_eq!(zoom_pan(&viewer, cx).1, pan);
    // Nor does an empty diagram fail.
    viewer.update_in(cx, |v, window, cx| {
        v.set_document(
            Document::from_source(None, "flowchart\n".into()),
            window,
            cx,
        )
    });
    keys(cx, "tab");
    assert!(selection(&viewer, cx).is_empty());
}
