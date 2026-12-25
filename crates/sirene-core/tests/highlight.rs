use sirene_core::diagram::Lang;
use sirene_core::highlight::{Class, highlight};

/// The classified spans of `src` as their text and class.
fn spans(src: &str, lang: Option<Lang>) -> Vec<(&str, Class)> {
    let spans = highlight(src, lang);
    let mut last = 0;
    for (r, _) in &spans {
        assert!(r.start >= last && r.end > r.start, "{r:?} after {last}");
        last = r.end;
    }
    spans.into_iter().map(|(r, c)| (&src[r], c)).collect()
}

#[track_caller]
fn has(spans: &[(&str, Class)], want: &[(&str, Class)]) {
    for w in want {
        assert!(spans.contains(w), "missing {w:?} in {spans:?}");
    }
}

#[test]
fn mermaid_spans_come_from_the_parser() {
    let s = spans(
        "%% note\nflowchart LR\n  A[\"Start\"] --> B\n  classDef hot fill:#f00\n",
        None,
    );
    has(
        &s,
        &[
            ("%% note", Class::Comment),
            ("flowchart", Class::Keyword),
            ("LR", Class::Keyword),
            ("A", Class::Name),
            ("\"Start\"", Class::String),
            ("-->", Class::Operator),
            ("[", Class::Punctuation),
            ("classDef", Class::Keyword),
            ("fill:#f00", Class::Attribute),
        ],
    );
}

#[test]
fn dot_spans() {
    let s = spans("digraph g { a -> b [label=\"x\"] }", Some(Lang::Dot));
    has(
        &s,
        &[
            ("digraph", Class::Keyword),
            ("->", Class::Operator),
            ("\"x\"", Class::String),
        ],
    );
}

#[test]
fn plantuml_lines_are_scanned() {
    let s = spans(
        "@startuml\n' note\nparticipant \"Web App\" as w #red\nw -> db : select 1 as x\n@enduml\n",
        None,
    );
    has(
        &s,
        &[
            ("@startuml", Class::Keyword),
            ("' note", Class::Comment),
            ("participant", Class::Keyword),
            ("\"Web App\"", Class::String),
            ("->", Class::Operator),
            ("@enduml", Class::Keyword),
        ],
    );
    // A message's label is plain text.
    assert!(!s.contains(&("1", Class::Number)), "{s:?}");
    // Preprocessor variables are names; the line break after `@enduml` is not a span.
    let s = spans("@startuml\n!$x = 3\n@enduml\n", None);
    has(&s, &[("$x", Class::Name), ("3", Class::Number)]);
    assert!(s.iter().all(|(t, _)| !t.trim().is_empty()), "{s:?}");
    let s = spans("@startuml\nclass A {\n}\nA <|-- B\n@enduml\n", None);
    has(&s, &[("class", Class::Keyword), ("<|--", Class::Operator)]);
}

#[test]
fn tex_spans() {
    let s = spans("\\frac{1}{x^2} \\é % half\n", Some(Lang::Latex));
    has(
        &s,
        &[
            ("\\frac", Class::Keyword),
            ("1", Class::Number),
            ("^", Class::Operator),
            ("\\é", Class::Keyword),
            ("% half", Class::Comment),
        ],
    );
}

#[test]
fn any_text_gives_ordered_spans_on_char_boundaries() {
    for src in [
        "",
        "flowchart\r  é[ü] --\u{3e}",
        "@startuml\n\"unclosed é\n#\n-\n@enduml",
        "\\",
        "pie\n \"a\" : 1\n",
        "quadrantChart\n  x-axis Löw --> High\n",
    ] {
        for lang in [
            None,
            Some(Lang::Mermaid),
            Some(Lang::Dot),
            Some(Lang::PlantUml),
            Some(Lang::Latex),
        ] {
            spans(src, lang);
        }
    }
}
