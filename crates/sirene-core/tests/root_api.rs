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
