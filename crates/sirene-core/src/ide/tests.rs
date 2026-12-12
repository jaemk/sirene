//! Tests for the editing engine (LSP-T1).

use super::*;

/// The labels completed at the `|` in `src`.
fn labels(src: &str, lang: Option<Lang>) -> Vec<String> {
    let offset = src.find('|').expect("a cursor");
    let src = src.replacen('|', "", 1);
    complete(&src, offset, lang)
        .into_iter()
        .map(|c| c.label)
        .collect()
}

/// The source with the `|` removed, and the cursor's offset.
fn at_cursor(src: &str) -> (String, usize) {
    let offset = src.find('|').expect("a cursor");
    (src.replacen('|', "", 1), offset)
}

fn has(labels: &[String], want: &str) -> bool {
    labels.iter().any(|l| l == want)
}

#[test]
fn headers_come_first() {
    let all = labels("|", None);
    for want in [
        "flowchart",
        "sequenceDiagram",
        "digraph",
        "@startuml",
        "C4Context",
    ] {
        assert!(has(&all, want), "{want} in {all:?}");
    }
    assert_eq!(labels("seq|", None), ["sequenceDiagram"]);
    assert_eq!(labels("%% a comment\n\ndig|", None), ["digraph"]);
    assert_eq!(labels("---\ntitle: x\n---\npi|", None), ["pie"]);
    assert_eq!(labels("dig|", Some(Lang::Mermaid)), Vec::<String>::new());
    assert!(has(&labels("@st|", Some(Lang::PlantUml)), "@startmindmap"));
    assert!(
        !has(&labels("@st|", Some(Lang::PlantUml)), "@startchronology") || {
            crate::plantuml::start_words().contains(&"chronology")
        }
    );
}

#[test]
fn every_mermaid_header_is_detected() {
    for (h, kind) in Kind::mermaid_headers() {
        assert_eq!(
            Kind::of_lang(&format!("{h}\n"), Some(Lang::Mermaid)),
            kind,
            "{h}"
        );
    }
}

#[test]
fn mermaid_keywords_then_names() {
    let got = labels("flowchart LR\n  Alpha --> Beta\n  su|", None);
    assert_eq!(got, ["subgraph"]);
    let got = labels("flowchart LR\n  Alpha --> Beta\n  |", None);
    assert!(
        has(&got, "classDef") && has(&got, "Alpha") && has(&got, "Beta"),
        "{got:?}"
    );
    let got = labels("flowchart LR\n  Alpha --> Beta\n  A|", None);
    assert_eq!(got, ["accTitle", "accDescr", "Alpha"]);
    // Mid-line only names, and never the word being typed.
    let got = labels("flowchart LR\n  Alpha --> Beta\n  Beta --> Al|", None);
    assert_eq!(got, ["Alpha"]);
    let got = labels("sequenceDiagram\n  Alice->>Bob: hi\n  Bob->>Al|", None);
    assert_eq!(got, ["Alice"]);
    let got = labels("sequenceDiagram\n  Alice->>Bob: hi\n  au|", None);
    assert_eq!(got, ["autonumber"]);
    let got = labels("gitGraph\n  commit\n  branch develop\n  checkout d|", None);
    assert_eq!(got, ["develop"]);
}

#[test]
fn shapes_classes_and_themes() {
    let got = labels("flowchart LR\n  A@{ shape: ci|", None);
    assert!(has(&got, "circle") && has(&got, "circ"), "{got:?}");
    assert!(
        got.iter()
            .all(|l| l.starts_with("ci") || l.starts_with("Ci")),
        "{got:?}"
    );
    let got = labels("flowchart L|\n  A", None);
    assert_eq!(got, ["LR"]);
    let got = labels("flowchart LR\n  subgraph s\n    direction |\n  end", None);
    assert_eq!(got, ["TB", "TD", "BT", "LR", "RL"]);
    assert!(labels("sequenceDiagram |\n", None).is_empty());
    let got = labels("flowchart LR\n  classDef hot fill:#f00\n  A:::h|", None);
    assert_eq!(got, ["hot"]);
    let got = labels(
        "flowchart LR\n  classDef hot fill:#f00\n  A\n  class A,B |",
        None,
    );
    assert_eq!(got, ["hot"]);
    let got = labels("%%{init: {\"theme\": \"fo|", None);
    assert_eq!(got, ["forest"]);
    let got = labels("---\nconfig:\n  theme: ne|\n---\nflowchart LR\n  A", None);
    assert_eq!(got, ["neutral", "neo", "neo-dark"]);
}

#[test]
fn nothing_in_comments_labels_or_escapes() {
    assert!(labels("flowchart LR\n  A --> B\n  %% su|", None).is_empty());
    assert!(labels("flowchart LR\n  A[\"su|\"] --> B", None).is_empty());
    assert!(labels("flowchart LR\n  A[\"a\\n|\"]", None).is_empty());
    assert!(labels("flowchart LR\n  Alpha --> B[Some A|", None).is_empty());
    assert!(labels("sequenceDiagram\n  Alice->>Bob: hi Al|", None).is_empty());
    assert!(labels("@startuml\nAlice -> Bob : hi Al|\n@enduml", None).is_empty());
}

#[test]
fn dot_attributes_values_and_colors() {
    let got = labels("digraph { a [sh|] }", None);
    assert_eq!(got, ["shape"]);
    let got = labels("digraph { a -> b [arrowh|] }", None);
    assert_eq!(got, ["arrowhead"]);
    let got = labels("digraph { node [shape=ci|] }", None);
    assert_eq!(got, ["circle"]);
    let got = labels("digraph { a [color=\"lightb|\"] }", None);
    assert!(has(&got, "lightblue"), "{got:?}");
    let got = labels("digraph {\n  a -> b\n  e|\n}", None);
    assert_eq!(got, ["edge"]);
    let got = labels("digraph {\n  alpha -> b\n  b -> al|\n}", None);
    assert_eq!(got, ["alpha"]);
    let got = labels("digraph {\n  rankd|\n}", None);
    assert_eq!(got, ["rankdir"]);
}

#[test]
fn dot_tables_match_the_lowering() {
    use crate::dot::lower;
    for a in lower::GRAPH_ATTRS
        .iter()
        .chain(lower::NODE_ATTRS)
        .chain(lower::EDGE_ATTRS)
    {
        assert!(vocab::dot_attribute(a).is_some(), "{a}");
    }
    for v in vocab::dot_values("shape") {
        assert!(lower::shape(v).is_some(), "{v}");
    }
    for v in vocab::dot_values("arrowhead") {
        assert!(lower::arrow(v).is_some(), "{v}");
    }
}

#[test]
fn plantuml_directives_settings_and_colors() {
    let got = labels("@startuml\n!def|\n@enduml", None);
    assert_eq!(got, ["!define", "!definelong"]);
    let got = labels("@startuml\nA -> B : %str|\n@enduml", None);
    assert_eq!(got, ["%strlen", "%string"]);
    let got = labels("@startuml\nskinparam ArrowC|\n@enduml", None);
    assert_eq!(got, ["ArrowColor"]);
    let got = labels("@startuml\nskinparam Backg|\n@enduml", None);
    assert_eq!(got, ["BackgroundColor"]);
    let got = labels("@startuml\nactor A #lightb|\n@enduml", None);
    assert!(has(&got, "#lightblue"), "{got:?}");
    let got = labels(
        "@startuml\nparticipant Alice\nAlice -> Bob\npartic|\n@enduml",
        None,
    );
    assert_eq!(got, ["participant"]);
    let got = labels(
        "@startuml\nparticipant Alice\nAlice -> Bob\nBob -> Al|\n@enduml",
        None,
    );
    assert_eq!(got, ["Alice"]);
    let got = labels("@startuml\nA -> B\n@en|", None);
    assert_eq!(got, ["@enduml"]);
}

#[test]
fn skinparams_are_read() {
    let settings = crate::plantuml::skinparams();
    assert!(settings.len() > 20, "{settings:?}");
    for s in [
        "ArrowColor",
        "BackgroundColor",
        "ClassBackgroundColor",
        "NoteFontColor",
    ] {
        assert!(settings.iter().any(|x| x == s), "{s} in {settings:?}");
    }
}

#[test]
fn tex_commands_in_formulas() {
    let got = labels("\\dfra|", Some(Lang::Latex));
    assert_eq!(got, ["\\dfrac"]);
    let got = labels("flowchart LR\n  A[\"$$\\alp|$$\"]", None);
    assert_eq!(got, ["\\alpha"]);
    let got = labels("@startuml\nA -> B : <latex>\\sq|</latex>\n@enduml", None);
    assert!(has(&got, "\\sqrt"), "{got:?}");
    let c = complete("\\alph", 5, Some(Lang::Latex));
    assert_eq!(c[0].replace, 0..5);
    assert_eq!(c[0].detail.as_deref(), Some("α"));
}

#[test]
fn hover_words() {
    let hover_at = |s: &str, lang| {
        let (src, offset) = at_cursor(s);
        hover(&src, offset, lang).map(|h| (src[h.range].to_owned(), h.text))
    };
    let (word, text) =
        hover_at("flowchart LR\n  A[Start] --> B\n  sub|graph x\n  end", None).unwrap();
    assert_eq!(word, "subgraph");
    assert!(text.contains("group of nodes"), "{text}");
    let (word, text) = hover_at("flowchart LR\n  |A[Start] --> B\n  A --> C", None).unwrap();
    assert_eq!(word, "A");
    assert!(
        text.contains("Start") && text.contains("2 mentions"),
        "{text}"
    );
    let (_, text) = hover_at("flowch|art LR\n  A", None).unwrap();
    assert_eq!(text, "Starts a flowchart");
    let (_, text) = hover_at("flowchart LR\n  A@{ shape: circ| }", None).unwrap();
    assert!(text.contains("`circle`"), "{text}");
    let (word, text) = hover_at("digraph { a [sha|pe=box] }", None).unwrap();
    assert_eq!(word, "shape");
    assert!(
        text.contains("node's shape") && text.ends_with("On: node"),
        "{text}"
    );
    let (_, text) = hover_at("digraph { graph [lab|el=x] }", None).unwrap();
    assert!(text.ends_with("On: graph, node, edge"), "{text}");
    let (word, text) = hover_at("\\al|pha + 1", Some(Lang::Latex)).unwrap();
    assert_eq!(
        (word.as_str(), text.as_str()),
        ("\\alpha", "`\\alpha` draws α")
    );
    let (word, _) = hover_at("@startuml\n!def|ine X 1\n@enduml", None).unwrap();
    assert_eq!(word, "!define");
    assert!(hover_at("flowchart LR\n  %% sub|graph", None).is_none());
}

#[test]
fn definitions_and_references() {
    let (src, offset) = at_cursor("flowchart LR\n  A --> B\n  |B --> C");
    let refs = references(&src, offset, None);
    assert_eq!(refs.len(), 2, "{refs:?}");
    assert!(refs.iter().all(|r| &src[r.clone()] == "B"), "{refs:?}");
    assert_eq!(definition(&src, offset, None), Some(refs[0].clone()));

    let (src, offset) =
        at_cursor("sequenceDiagram\n  Alice->>Bob: hi\n  Bob->>|Alice: ok\n  %% Alice");
    let refs = references(&src, offset, None);
    assert_eq!(refs.len(), 2, "{refs:?}");
    assert!(refs.iter().all(|r| &src[r.clone()] == "Alice"), "{refs:?}");

    let (src, offset) = at_cursor("digraph {\n  a -> b\n  |b -> c\n}");
    assert_eq!(references(&src, offset, None).len(), 2);
}

#[test]
fn document_symbols() {
    let src = "flowchart LR\n  A[Start] --> B\n  subgraph S [Group]\n    C\n  end\n";
    let got: Vec<(String, SymbolKind, String)> = symbols(src, None)
        .into_iter()
        .map(|s| (s.name, s.kind, s.label))
        .collect();
    assert_eq!(
        got,
        [
            ("A".to_owned(), SymbolKind::Node, "Start".to_owned()),
            ("B".to_owned(), SymbolKind::Node, "B".to_owned()),
            ("S".to_owned(), SymbolKind::Cluster, "Group".to_owned()),
            ("C".to_owned(), SymbolKind::Node, "C".to_owned()),
        ]
    );
}

#[test]
fn offsets_inside_characters_are_safe() {
    let src = "flowchart LR\n  é --> ü";
    for offset in 0..=src.len() + 2 {
        complete(src, offset, None);
        hover(src, offset, None);
        definition(src, offset, None);
    }
}

/// No offset of the examples panics, and every range answered is inside the source on character
/// boundaries.
#[test]
fn examples_at_every_offset() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| Lang::of_path(p).is_some())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let ok = |src: &str, r: &Range<usize>| {
        r.start <= r.end && src.is_char_boundary(r.start) && src.is_char_boundary(r.end)
    };
    for path in paths {
        let src = std::fs::read_to_string(&path).unwrap();
        let lang = Lang::of_path(&path);
        // Every offset of the first lines, then a sample of the rest.
        let offsets = (0..src.len().min(150)).chain((150..src.len()).step_by(37));
        for offset in offsets.chain([src.len()]) {
            for c in complete(&src, offset, lang) {
                assert!(
                    ok(&src, &c.replace) && c.replace.end <= offset,
                    "{path:?} {offset} {c:?}"
                );
            }
            if let Some(h) = hover(&src, offset, lang) {
                assert!(ok(&src, &h.range), "{path:?} {offset} {h:?}");
            }
            for r in references(&src, offset, lang) {
                assert!(ok(&src, &r), "{path:?} {offset} {r:?}");
            }
        }
        for s in symbols(&src, lang) {
            assert!(ok(&src, &s.range), "{path:?} {s:?}");
        }
    }
}

/// Every Mermaid keyword appears in its type's spec.
#[test]
fn keywords_are_documented() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec");
    let mut missing = Vec::new();
    for &kind in Kind::ALL {
        let Some(spec) = vocab::spec(kind) else {
            continue;
        };
        let text = std::fs::read_to_string(dir.join(format!("{spec}.md")))
            .expect(spec)
            .to_lowercase();
        for (kw, _) in vocab::keywords(kind) {
            let kw = kw.to_lowercase();
            // At the start or end of a code span.
            if !text.contains(&format!("`{kw}")) && !text.contains(&format!(" {kw}`")) {
                missing.push(format!("{spec}: {kw}"));
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn mentions_skip_labels_and_strings() {
    let src = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/checkout.puml"
    ))
    .unwrap();
    let at = src.find("as Shop").unwrap() + 4;
    let refs = references(&src, at, None);
    assert_eq!(refs.len(), 10, "{refs:?}");
    assert!(refs.iter().all(|r| &src[r.clone()] == "Shop"));
    assert!(!refs.iter().any(|r| src[..r.start].ends_with("\"Web ")));

    let (src, offset) =
        at_cursor("sequenceDiagram\n  |Alice->>Bob: hi Alice\n  Note over Bob: Alice");
    assert_eq!(references(&src, offset, None).len(), 1);
    // Not inside a flowchart edge's `|label|`.
    let src = "flowchart LR\n  subgraph one\n    A\n  end\n  B -->|one one| one";
    assert_eq!(references(src, src.len(), None).len(), 2);
    let src = "flowchart LR\n  A --> B\n  B -->|go to A| C\n  C -->|A";
    assert!(complete(src, src.len(), None).is_empty());
    // ER cardinalities are not brackets.
    let src = "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  ORDER |o--|{ C";
    let got: Vec<String> = complete(src, src.len(), None)
        .into_iter()
        .map(|c| c.label)
        .collect();
    assert_eq!(got, ["CUSTOMER"]);
    // A DOT cluster opened after a `{` on its line.
    let (src, offset) = at_cursor("digraph { subgraph |cluster_a { a } a -> b }");
    assert_eq!(references(&src, offset, None).len(), 1);
    // A quoted name is its own mention.
    let (src, offset) =
        at_cursor("@startuml\n\"Web Shop\" -> B\n|\"Web Shop\" -> B : Web Shop\n@enduml");
    assert_eq!(references(&src, offset + 1, None).len(), 2);
}
