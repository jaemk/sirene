use super::*;
use crate::scene::Approx;
use crate::visio::testpkg::{Builder, cell, geometry, rect_geometry, row, shape, xform};

fn t(
    pin: (f64, f64),
    size: (f64, f64),
    loc: (f64, f64),
    angle: f64,
    flip: (bool, bool),
) -> Transform {
    Transform {
        pin_x: pin.0,
        pin_y: pin.1,
        w: size.0,
        h: size.1,
        loc_x: loc.0,
        loc_y: loc.1,
        angle,
        flip_x: flip.0,
        flip_y: flip.1,
    }
}

fn close(a: (f64, f64), b: (f64, f64)) {
    assert!(
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
        "{a:?} != {b:?}"
    );
}

#[test]
fn the_origin_of_a_shape_is_the_pin_less_the_locpin() {
    let m = Mat::shape(&t((5.0, 3.0), (2.0, 1.0), (1.0, 0.5), 0.0, (false, false)));
    close(m.apply((0.0, 0.0)), (4.0, 2.5));
    close(m.apply((2.0, 1.0)), (6.0, 3.5));
    close(m.apply((1.0, 0.5)), (5.0, 3.0));
}

#[test]
fn rotation_is_counterclockwise_about_the_pin() {
    let m = Mat::shape(&t(
        (5.0, 3.0),
        (2.0, 1.0),
        (1.0, 0.5),
        std::f64::consts::FRAC_PI_2,
        (false, false),
    ));
    // The local point right of the pin by 1 goes up by 1.
    close(m.apply((2.0, 0.5)), (5.0, 4.0));
    // The local origin is (-1, -0.5) from the pin; rotated 90 degrees it is (0.5, -1).
    close(m.apply((0.0, 0.0)), (5.5, 2.0));
}

#[test]
fn flips_mirror_the_shape_before_the_pin_offset() {
    let m = Mat::shape(&t((5.0, 3.0), (2.0, 1.0), (0.0, 0.0), 0.0, (true, false)));
    // x' = 2 - x, then minus a LocPinX of 0.
    close(m.apply((0.0, 0.0)), (7.0, 3.0));
    close(m.apply((2.0, 1.0)), (5.0, 4.0));
    let both = Mat::shape(&t((0.0, 0.0), (2.0, 1.0), (0.0, 0.0), 0.0, (true, true)));
    close(both.apply((0.5, 0.25)), (1.5, 0.75));
}

#[test]
fn a_child_transform_follows_its_parent() {
    let group = Mat::shape(&t(
        (10.0, 10.0),
        (4.0, 4.0),
        (2.0, 2.0),
        0.0,
        (false, false),
    ));
    let child = Mat::shape(&t((1.0, 1.0), (1.0, 1.0), (0.5, 0.5), 0.0, (false, false)));
    let total = group.after(&child);
    // The child's origin is (0.5, 0.5) in the group's frame; the group's origin is (8, 8).
    close(total.apply((0.0, 0.0)), (8.5, 8.5));
}

#[test]
fn colors() {
    assert_eq!(PALETTE.len(), 24);
    assert_eq!(
        rgba([1, 2, 3], 0.0),
        Color {
            r: 1,
            g: 2,
            b: 3,
            a: 255
        }
    );
    assert_eq!(rgba([1, 2, 3], 1.0).a, 0);
    assert_eq!(rgba([1, 2, 3], 0.5).a, 128);
}

fn read(b: &Builder) -> Visio {
    crate::visio::read(&b.build()).unwrap().0
}

/// Draws the first page of `v` after `setup` has set the drawer's budgets: its elements and
/// warnings.
fn draw_with(
    v: &Visio,
    setup: impl FnOnce(&mut Drawer<'_, Approx>),
) -> (Vec<Element>, Vec<String>) {
    let page = v.current().unwrap();
    let mut d = Drawer::new(v.document(), &Approx, None, page_size(page).unwrap());
    setup(&mut d);
    let root = d.root;
    for s in &page.shapes {
        d.shape(&root, s, None, 0).unwrap();
    }
    (d.elements, d.warnings)
}

fn texts(elements: &[Element]) -> usize {
    elements
        .iter()
        .filter(|e| matches!(e.primitive, Primitive::Text { .. }))
        .count()
}

fn instances(n: u32, attrs: &str) -> String {
    (0..n)
        .map(|i| shape(10 + i, attrs, &xform(4.0, 4.0, 2.0, 2.0)))
        .collect()
}

/// A geometry section of `rows` NURBS rows over 258 control points each (4081 points sampled).
fn nurbs_geometry(rows: u32) -> String {
    let quads = vec!["1,0,0,1"; 256].join(",");
    let mut out = vec![row("MoveTo", 0, &[("X", 0.0), ("Y", 0.0)])];
    out.extend((1..=rows).map(|i| {
        format!(
            r#"<Row T="NURBSTo" IX="{i}"><Cell N="X" V="2"/><Cell N="Y" V="0"/><Cell N="E" V="" F="NURBS(1,3,1,1,{quads})"/></Row>"#
        )
    }));
    geometry(0, "", &out)
}

#[test]
fn master_instances_share_the_point_budget() {
    let master = shape(1, "", &(xform(4.0, 4.0, 2.0, 2.0) + &nurbs_geometry(4)));
    let v = read(
        &Builder::new()
            .page(8.0, 8.0, &instances(8, r#"Master="5""#))
            .master(5, &master),
    );
    // A row is one point and a NURBS row 4081 more.
    let per_instance = 1 + 4 * (1 + 4081);
    let (elements, warnings) = draw_with(&v, |d| d.points = 3 * per_instance + 5);
    // Each open, filled, stroked instance is two paths; the fourth is past the budget.
    assert_eq!(elements.len(), 6);
    assert!(
        warnings.iter().any(|w| w.contains("geometry points")),
        "{warnings:?}"
    );
}

#[test]
fn inherited_character_rows_are_charged_per_instance() {
    let rows: String = (0..100)
        .map(|r| {
            let cells: String = (0..9).map(|c| cell(&format!("c{c}"), 1)).collect();
            format!(r#"<Row IX="{r}">{cells}</Row>"#)
        })
        .collect();
    let master = shape(
        1,
        "",
        &format!(
            r#"{}<Section N="Character">{rows}</Section><Text>x</Text>"#,
            xform(4.0, 4.0, 2.0, 2.0)
        ),
    );
    let v = read(
        &Builder::new()
            .page(8.0, 8.0, &instances(10, r#"Master="5""#))
            .master(5, &master),
    );
    // Each instance reads the master's 100 rows and copies the 9 cells of row 0, the only row
    // its text uses: 109.
    let (elements, warnings) = draw_with(&v, |d| d.cells = limits::MAX_PAGE_CELLS - 3 * 109);
    assert_eq!(texts(&elements), 3);
    assert!(
        warnings.iter().any(|w| w.contains("section cells")),
        "{warnings:?}"
    );
    let (elements, warnings) = draw_with(&v, |_| {});
    assert_eq!(texts(&elements), 10);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn rows_named_by_markers_still_format_the_text() {
    let body = format!(
        r##"{}<Section N="Character"><Row IX="0">{}</Row><Row IX="1">{}</Row><Row IX="2">{}{}</Row></Section><Text>a<cp IX="2"/>b</Text>"##,
        xform(4.0, 4.0, 2.0, 2.0),
        cell("Size", 0.2),
        cell("Style", 1),
        cell("Style", 3),
        cell("Color", "#ff0000"),
    );
    let v = read(&Builder::new().page(8.0, 8.0, &shape(1, "", &body)));
    let (elements, _) = draw_with(&v, |_| {});
    let runs: Vec<(String, f32, bool, bool, u8)> = elements
        .iter()
        .filter_map(|e| match &e.primitive {
            Primitive::Text {
                text,
                size,
                style,
                color,
                ..
            } => Some((text.clone(), *size, style.bold, style.italic, color.r)),
            _ => None,
        })
        .collect();
    let size = (0.2 * PX) as f32;
    assert_eq!(
        runs,
        [
            ("a".to_owned(), size, false, false, 0),
            ("b".to_owned(), size, true, true, 255)
        ]
    );
}

#[test]
fn text_markers_count_toward_the_text_budget() {
    let body = format!(
        r#"{}<Text>a<cp IX="0"/>b<pp IX="0"/>c</Text>"#,
        xform(4.0, 4.0, 2.0, 2.0)
    );
    let v = read(&Builder::new().page(8.0, 8.0, &shape(1, "", &body)));
    let (elements, _) = draw_with(&v, |d| d.text_bytes = limits::MAX_PAGE_TEXT - 5);
    assert_eq!(texts(&elements), 1);
    let (elements, warnings) = draw_with(&v, |d| d.text_bytes = limits::MAX_PAGE_TEXT - 4);
    assert_eq!(texts(&elements), 0);
    assert!(
        warnings.iter().any(|w| w.contains("bytes of text")),
        "{warnings:?}"
    );
}

/// The master shape search before the index: the first match level by level within each
/// subtree, depth first across subtrees.
fn find_shape(shapes: &[Shape], id: u32, depth: usize) -> Option<&Shape> {
    if depth > limits::MAX_GROUP_DEPTH {
        return None;
    }
    shapes.iter().find(|s| s.id == id).or_else(|| {
        shapes
            .iter()
            .find_map(|s| find_shape(&s.children, id, depth + 1))
    })
}

#[test]
fn the_master_shape_index_finds_what_the_search_found() {
    // IDs repeat across levels and subtrees; `foreign` tells the copies apart.
    let leaf = |id: u32, tag: &str| Shape {
        id,
        foreign: Some(tag.to_owned()),
        ..Shape::default()
    };
    let group = |id: u32, tag: &str, children: Vec<Shape>| Shape {
        children,
        ..leaf(id, tag)
    };
    let mut deep = leaf(9, "deep");
    for _ in 0..=limits::MAX_GROUP_DEPTH {
        deep = group(100, "chain", vec![deep]);
    }
    let shapes = vec![
        group(
            1,
            "a",
            vec![
                group(3, "a3", vec![leaf(4, "a3-4"), leaf(5, "a3-5")]),
                leaf(6, "a6"),
            ],
        ),
        group(2, "b", vec![leaf(4, "b4"), leaf(3, "b3"), leaf(7, "b7")]),
        deep,
    ];
    let mut index = HashMap::new();
    index_shapes(&shapes, 0, &mut index);
    for id in [1, 2, 3, 4, 5, 6, 7, 9, 100, 999] {
        assert_eq!(
            index.get(&id).map(|s| &s.foreign),
            find_shape(&shapes, id, 0).map(|s| &s.foreign),
            "{id}"
        );
    }
    assert_eq!(index[&4].foreign.as_deref(), Some("a3-4"));
    assert!(!index.contains_key(&9));
}

#[test]
fn huge_geometry_and_text_cells_are_skipped_with_a_warning() {
    let geom = geometry(
        0,
        "",
        &[
            row("MoveTo", 1, &[("X", 0.0), ("Y", 0.0)]),
            row("LineTo", 2, &[("X", 1e300), ("Y", 1.0)]),
            row("LineTo", 3, &[("X", 1.0), ("Y", 1.0)]),
        ],
    );
    let body = format!(
        r#"{}{geom}{}<Text>hello</Text>"#,
        xform(4.0, 4.0, 2.0, 2.0),
        cell("TxtPinX", "1e300")
    );
    let v = read(&Builder::new().page(8.0, 8.0, &shape(1, "", &body)));
    let (elements, warnings) = draw_with(&v, |_| {});
    assert_eq!(texts(&elements), 0);
    for e in &elements {
        if let Primitive::Path { segments, .. } = &e.primitive {
            // The shape's origin is (3, 3) inches: (288, 480) px, and (1, 1) is (384, 384).
            assert_eq!(
                segments[..2],
                [
                    Segment::Move(Pt::new(288.0, 480.0)),
                    Segment::Line(Pt::new(384.0, 384.0))
                ]
            );
        }
    }
    assert!(
        warnings.iter().any(|w| w.contains("over 1e6")),
        "{warnings:?}"
    );
    assert!(
        warnings.iter().any(|w| w.contains("text block")),
        "{warnings:?}"
    );
}

#[test]
fn a_master_size_scale_past_the_limit_skips_the_geometry() {
    let master = shape(
        1,
        "",
        &format!(
            "{}{}{}{}",
            cell("Width", "1e-8"),
            cell("Height", 1),
            rect_geometry(1.0, 1.0),
            cell("PinX", 1)
        ),
    );
    let v = read(
        &Builder::new()
            .page(8.0, 8.0, &instances(1, r#"Master="5""#))
            .master(5, &master),
    );
    let (elements, warnings) = draw_with(&v, |_| {});
    assert!(elements.is_empty(), "{}", elements.len());
    assert!(
        warnings.iter().any(|w| w.contains("its master's")),
        "{warnings:?}"
    );
}
