//! `accTitle` and `accDescr` in SVG (DISPLA-15).

use sirene_core::diagram::{Kind, lower};
use sirene_core::scene::Theme;

fn svg(src: &str) -> String {
    lower(src).svg(&Theme::LIGHT).unwrap()
}

/// Every type that has the statements writes them, whichever model it lowers to.
#[test]
fn every_type_writes_its_title_and_description() {
    for (header, body) in [
        ("flowchart LR", "A --> B"),
        ("swimlane-beta", "subgraph S\nA\nend"),
        ("stateDiagram-v2", "A --> B"),
        ("classDiagram", "class A"),
        ("erDiagram", "A {\nint id\n}"),
        ("requirementDiagram", "element A {\n}"),
        ("usecase-beta", "actor A"),
        ("sequenceDiagram", "A->>B: hi"),
        ("gitGraph", "commit"),
        ("timeline", "2020 : a"),
        ("pie", "\"A\" : 1"),
        ("gantt", "a : 2024-01-01, 1d"),
        ("journey", "a: 3: Me"),
        ("quadrantChart", "A: [0.5, 0.5]"),
        ("xychart-beta", "bar [1, 2]"),
        ("packet-beta", "0-7: \"a\""),
        ("radar-beta", "axis a, b, c\ncurve x{1, 2, 3}"),
        ("treemap-beta", "\"A\": 1"),
        ("block-beta", "a"),
        ("architecture-beta", "service a(server)[A]"),
        ("C4Context", "Person(a, \"A\")"),
        ("info", "showInfo"),
        ("wardley-beta", "component A [0.5, 0.5]"),
        ("cynefin-beta", ""),
    ] {
        let src = format!("{header}\naccTitle: Name\naccDescr: What it shows\n{body}\n");
        let l = lower(&src);
        assert_eq!(l.diagnostics, [], "{src}");
        assert_eq!(l.accessible.title.as_deref(), Some("Name"), "{src}");
        let svg = l.svg(&Theme::LIGHT).unwrap();
        assert!(
            svg.contains(
                " role=\"graphics-document document\">\n<title>Name</title>\n\
                 <desc>What it shows</desc>\n<rect "
            ),
            "{src}\n{svg}"
        );
        assert!(Kind::of(&src) == l.kind);
    }
}

#[test]
fn text_is_decoded_trimmed_and_escaped() {
    let got = svg(
        "flowchart LR\n  accTitle: first\n  accTitle: A &amp; B #lt; <C>\n  accDescr {\n    one\n\n      two\n  }\n  a\n",
    );
    assert!(
        got.contains("<title>A &amp; B &lt; &lt;C&gt;</title>\n<desc>one\n\ntwo</desc>\n"),
        "{got}"
    );
}

#[test]
fn a_drawing_without_them_has_no_role() {
    for src in ["flowchart LR\na\n", "flowchart LR\naccTitle:\na\n"] {
        let got = svg(src);
        assert!(
            !got.contains("role=") && !got.contains("<title>") && !got.contains("<desc>"),
            "{got}"
        );
    }
}

/// A description alone is enough for the role.
#[test]
fn a_description_alone() {
    let got = svg("pie\naccDescr: Shares\n\"A\" : 1\n");
    assert!(
        got.contains("role=\"graphics-document document\">\n<desc>Shares</desc>\n"),
        "{got}"
    );
}
