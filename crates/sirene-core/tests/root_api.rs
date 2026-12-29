//! The entry points a consumer reaches from the crate root.

use sirene_core::{Diagnostic, Diagram, Kind, Lang, Lowered, Severity, Theme, lower, lower_as};

#[test]
fn draws_from_root_imports() {
    let l: Lowered = lower("graph TD; A-->B");
    assert!(!l.has_errors());
    assert_eq!(l.kind, Kind::Flowchart);
    assert!(matches!(l.diagram, Diagram::Graph(_)));
    assert!(l.svg(&Theme::LIGHT).unwrap().starts_with("<svg"));
    let p = lower_as("A -> B", Some(Lang::PlantUml));
    assert_eq!(p.kind, Kind::PlantUml);
}

#[test]
fn reports_errors_and_displays_them() {
    let l = lower("not a diagram");
    assert!(l.has_errors());
    assert!(l.errors().all(|d| d.severity == Severity::Error));
    let d: &Diagnostic = l.errors().next().unwrap();
    assert_eq!(d.to_string(), format!("error: {}", d.message));
    assert_eq!(Severity::Warning.to_string(), "warning");
    assert_eq!(Kind::Sequence.to_string(), "sequence diagram");
}

/// The types that the root functions give are named from outside the crate.
#[test]
fn names_every_type_a_drawing_gives() {
    use sirene_core::diagram::Included;
    use sirene_core::lower_in;
    use sirene_core::markdown::{Part, parts};
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("b.puml"), "A -> B\n").unwrap();
    let src = "@startuml\n!include b.puml\n@enduml\n";
    let l = lower_in(src, Some(Lang::PlantUml), dir.path());
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    let files: &[Included] = &l.files;
    assert_eq!(files[0].path(), dir.path().join("b.puml"));
    assert!(!files[0].changed());
    let page: Vec<Part> = parts("```dot\ndigraph { a -> b }\n```\n\n$x^2$\n");
    let kinds: Vec<Kind> = page.iter().map(|p| p.lower().kind).collect();
    assert_eq!(kinds, [Kind::Dot, Kind::Latex]);
}

#[cfg(feature = "png")]
#[test]
fn writes_a_png_from_outside() {
    use sirene_core::scene::png::{Options, Quality};
    let l = lower("graph TD; A-->B");
    let width = |options: &Options| {
        let png = l.png(&Theme::LIGHT, options).unwrap();
        u32::from_be_bytes(png[16..20].try_into().unwrap())
    };
    let one = width(&Options::new(Quality::Draft).with_scale(1.0));
    let three = width(&Options::new(Quality::Draft).with_scale(3.0));
    assert!(three.abs_diff(3 * one) <= 3, "{one} {three}");
}

/// A renderer's own additions to a scene, with the open types built from outside the crate.
#[test]
fn builds_a_scene_from_outside() {
    use sirene_core::scene::{Color, Element, Owner, Primitive, Pt, Scene, Segment, Stroke, svg};
    let mut theme = Theme::LIGHT;
    theme.font_size = 20.0;
    let mut dashed = Stroke::new(2.0, theme.text);
    dashed.dash = Some((4.0, 2.0));
    let line = vec![
        Segment::Move(Pt::new(0.0, 5.0)),
        Segment::Line(Pt::new(80.0, 5.0)),
    ];
    let text = Primitive::text(
        "hi",
        Pt::new(40.0, 20.0),
        theme.font_size,
        Color::rgb(0x102030),
    );
    let elements = vec![
        Element::new(Owner::Diagram, Primitive::path(line, None, Some(dashed))),
        Element::new(Owner::Node(0), text),
    ];
    let svg = svg::write(&Scene::new(80.0, 40.0, theme.background, elements));
    assert!(svg.contains("stroke-dasharray=\"4 2\""), "{svg}");
    assert!(svg.contains(">hi<") && svg.contains("#102030"), "{svg}");
}
