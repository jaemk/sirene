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
    assert_eq!(got, ["%strlen", "%string", "%strpos"]);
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
fn plantuml_themes() {
    let got = labels("@startuml\n!theme ceru|\n@enduml", None);
    assert_eq!(got, ["cerulean", "cerulean-outline"]);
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

/// Ids that are not in the source are not shown or completed.
#[test]
fn made_up_names_are_shown_as_written() {
    let names = |src: &str| -> Vec<String> {
        for c in complete(src, src.len(), None) {
            assert!(!c.label.contains([':', '*']), "{}", c.label);
        }
        symbols(src, None).into_iter().map(|s| s.name).collect()
    };
    assert_eq!(names("stateDiagram-v2\n  [*] --> A\n  "), ["[*]", "A"]);
    assert_eq!(
        names("classDiagram\n  class A\n  note \"Look here\"\n  "),
        ["A", "Look here"]
    );
    let steps = names("@startuml\nstart\n:Read it;\nstop\n@enduml\n");
    assert!(steps.contains(&"Read it".to_owned()), "{steps:?}");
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

#[test]
fn markdown_blocks_and_formulas() {
    let md = "# Doc\n\n```mermaid\nflowchart LR\n  Alpha --> Beta\n  Al\n```\n\n\
> ```dot\n> digraph { a [sh] }\n> ```\n\nText $\\alp$ and\n\n- ```plantuml\n  @startuml\n  Bob -> Ann\n  @enduml\n  ```\n";
    let labels = |offset| -> Vec<String> {
        markdown::complete(md, offset)
            .into_iter()
            .map(|c| c.label)
            .collect()
    };
    let end = |s: &str| md.find(s).unwrap() + s.len();
    // In a Mermaid block, its names; the replaced range is in the Markdown.
    let got = markdown::complete(md, end("  Al"));
    assert_eq!(
        got.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(),
        ["Alpha"]
    );
    assert_eq!(&md[got[0].replace.clone()], "Al");
    // In a blockquote's DOT block, past its `> `.
    assert_eq!(labels(end("[sh")), ["shape"]);
    // In inline math.
    assert!(labels(end("$\\alp")).contains(&"\\alpha".to_owned()));
    // Outside any block, nothing; after a fence, the info words.
    assert!(labels(end("# Do")).is_empty());
    let fence = "text\n```pl";
    assert_eq!(
        markdown::complete(fence, fence.len())
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>(),
        ["plantuml"]
    );
    let closing = "```mermaid\npie\n```";
    assert!(markdown::complete(closing, closing.len()).is_empty());

    // Names, hover, and symbols in a list item's PlantUML block.
    let bob = md.find("Bob").unwrap();
    let refs = markdown::references(md, bob + 1);
    assert_eq!(
        refs.iter().map(|r| &md[r.clone()]).collect::<Vec<_>>(),
        ["Bob"]
    );
    assert_eq!(markdown::definition(md, bob), Some(bob..bob + 3));
    let alpha = md.find("Alpha").unwrap();
    let h = markdown::hover(md, alpha).unwrap();
    assert_eq!(&md[h.range], "Alpha");
    let names: Vec<String> = markdown::symbols(md)
        .into_iter()
        .map(|s| md[s.range].to_owned())
        .collect();
    assert!(
        names.starts_with(&["Alpha".to_owned(), "Beta".to_owned()]),
        "{names:?}"
    );
    assert!(
        names.contains(&"Bob".to_owned()) && names.contains(&"a".to_owned()),
        "{names:?}"
    );

    // Diagnostics land in the Markdown, and the spans skip the quote markers.
    let bad = "Text\n\n> ```mermaid\n> flowchart LR\n>   A -->\n> ```\n";
    let d = markdown::diagnostics(bad);
    assert!(!d.is_empty());
    let start = usize::from(d[0].range.start());
    assert!(start > bad.find("A -->").unwrap(), "{d:?}");
    // A block that a site generator fills has no problems.
    let include = "```mermaid\n{{#include a.mmd}}\n```\n";
    assert!(markdown::diagnostics(include).is_empty());
    let spans = markdown::highlight(md);
    assert!(spans.windows(2).all(|w| w[0].0.end <= w[1].0.start));
    assert!(spans.iter().all(|(r, _)| !md[r.clone()].starts_with("> ")));
}

#[test]
fn docs_markdown_at_many_offsets() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/src");
    let mut pages: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    pages.sort();
    assert!(pages.len() > 10);
    for page in pages.iter().take(12) {
        let md = std::fs::read_to_string(page).unwrap();
        let valid = |r: &std::ops::Range<usize>| {
            r.start <= r.end && md.is_char_boundary(r.start) && md.is_char_boundary(r.end)
        };
        for offset in (0..md.len()).step_by(61) {
            for c in markdown::complete(&md, offset) {
                assert!(
                    valid(&c.replace) && c.replace.end <= offset,
                    "{page:?} {offset}"
                );
                // The replaced text is what was typed, so the item fits it.
                let typed = &md[c.replace.clone()];
                assert!(
                    c.label.to_lowercase().starts_with(&typed.to_lowercase()),
                    "{page:?} {offset} {c:?}"
                );
            }
            if let Some(h) = markdown::hover(&md, offset) {
                assert!(valid(&h.range), "{page:?} {offset}");
            }
            assert!(markdown::references(&md, offset).iter().all(valid));
        }
        assert!(markdown::symbols(&md).iter().all(|s| valid(&s.range)));
        let spans = markdown::highlight(&md);
        assert!(
            spans.windows(2).all(|w| w[0].0.end <= w[1].0.start),
            "{page:?}"
        );
        for d in markdown::diagnostics(&md) {
            assert!(valid(
                &(usize::from(d.range.start())..usize::from(d.range.end()))
            ));
        }
    }
}

/// A span over several code lines is split at each, past the quote markers, and a large block's
/// spans are its code's, moved by the opening fence.
#[test]
fn markdown_spans_by_line() {
    let md = "> ```dot\n> /* one\n> two */ a\n> ```\n";
    let got: Vec<(&str, Class)> = markdown::highlight(md)
        .into_iter()
        .map(|(r, c)| (&md[r], c))
        .collect();
    assert!(
        got.starts_with(&[("/* one", Class::Comment), ("two */", Class::Comment)]),
        "{got:?}"
    );

    let code: String = (0..3000).map(|i| format!("a{i}->b{i};\n")).collect();
    let md = format!("```dot\ndigraph{{\n{code}}}\n```\n");
    let shift = "```dot\n".len();
    let want: Vec<(Range<usize>, Class)> =
        highlight::highlight(&md[shift..md.len() - "```\n".len()], Some(Lang::Dot))
            .into_iter()
            .map(|(r, c)| (r.start + shift..r.end + shift, c))
            .collect();
    assert_eq!(markdown::highlight(&md), want);
}

/// Names are found in one pass over the words, and a name with other characters by search.
#[test]
#[allow(
    clippy::single_range_in_vec_init,
    reason = "lists of one byte range each"
)]
fn names_from_one_word_pass() {
    let words = word_runs("a_b c1 é a_b-x");
    assert_eq!(words["a_b"], [0..3, 10..13]);
    assert_eq!(words["é"], [7..9]);
    assert_eq!(words["x"], [14..15]);

    let src: String = std::iter::once("sequenceDiagram\n".to_owned())
        .chain((0..2000).map(|i| format!("  p{i}->>q{i}: hi p{i}\n")))
        .collect();
    let got = symbols(&src, None);
    assert_eq!(got.len(), 4000);
    assert!(got.iter().all(|s| src[s.range.clone()] == s.name));
    let at = src.find("p7->>").unwrap();
    assert_eq!(references(&src, at, None), [at..at + 2]);

    let (src, offset) =
        at_cursor("gitGraph\n  commit\n  branch feat-1\n  checkout |feat-1\n  commit\n");
    let refs = references(&src, offset, None);
    assert_eq!(refs.len(), 2, "{refs:?}");
    assert!(refs.iter().all(|r| &src[r.clone()] == "feat-1"), "{refs:?}");
}

/// `src` with its mentions of the name at the `|` in it marked `<...>`.
fn marked(src: &str) -> String {
    let (src, offset) = at_cursor(src);
    let mut out = String::new();
    let mut at = 0;
    for r in references(&src, offset, None) {
        out.push_str(&src[at..r.start]);
        out.push('<');
        out.push_str(&src[r.clone()]);
        out.push('>');
        at = r.end;
    }
    out + &src[at..]
}

/// Every statement that names a node, participant, or cluster is a mention; text is not.
#[test]
fn mentions_in_every_statement() {
    for (src, want) in [
        (
            "flowchart LR\n  |A[one A] --> B\n  style A fill:#f00\n  class A,B A\n  A:::big\n  click A \"A\"\n  classDef A fill:#fff\n",
            "flowchart LR\n  <A>[one A] --> B\n  style <A> fill:#f00\n  class <A>,B A\n  <A>:::big\n  click <A> \"A\"\n  classDef A fill:#fff\n",
        ),
        (
            "---\ntitle: x\n---\nclassDiagram\n  class |Foo {\n    +int x\n  }\n  Foo <|-- Bar\n  note for Foo \"Foo is\"\n  style Foo fill:#f00\n  cssClass \"Foo,Bar\" x\n",
            "---\ntitle: x\n---\nclassDiagram\n  class <Foo> {\n    +int x\n  }\n  <Foo> <|-- Bar\n  note for <Foo> \"Foo is\"\n  style <Foo> fill:#f00\n  cssClass \"<Foo>,Bar\" x\n",
        ),
        (
            "stateDiagram-v2\n  |s1 --> s2\n  note right of s1 : hi s1\n  class s1 big\n  click s1 \"s1\"\n",
            "stateDiagram-v2\n  <s1> --> s2\n  note right of <s1> : hi s1\n  class <s1> big\n  click <s1> \"s1\"\n",
        ),
        (
            "erDiagram\n  |CUST ||--o{ ORD : has\n  style CUST fill:#f00\n",
            "erDiagram\n  <CUST> ||--o{ ORD : has\n  style <CUST> fill:#f00\n",
        ),
        (
            "sequenceDiagram\n  title A is A\n  accDescr {\n    A here\n  }\n  |A->>B: hi A\n  alt A is up\n  activate A\n  else A down\n  end\n",
            "sequenceDiagram\n  title A is A\n  accDescr {\n    A here\n  }\n  <A>->>B: hi A\n  alt A is up\n  activate <A>\n  else A down\n  end\n",
        ),
        (
            "@startuml\ntitle A is A\nlegend\nA here\nend legend\nparticipant |A\nnote over A\nA in note\nend note\nnote over A : A\nA -> B : A\ngroup A\nend\n== A ==\n@enduml\n",
            "@startuml\ntitle A is A\nlegend\nA here\nend legend\nparticipant <A>\nnote over <A>\nA in note\nend note\nnote over <A> : A\n<A> -> B : A\ngroup A\nend\n== A ==\n@enduml\n",
        ),
        (
            "@startuml\nclass |Foo {\n x\n}\nFoo <|-- Bar\nnote left of Foo : hi\nhide Foo members\n@enduml\n",
            "@startuml\nclass <Foo> {\n x\n}\n<Foo> <|-- Bar\nnote left of <Foo> : hi\nhide <Foo> members\n@enduml\n",
        ),
        (
            "@startuml\nparticipant |A\nnote over \"B C\", A\nA in note\nend note\nlegend top left\nA here\nendlegend\nlegend A here\nalso A\nref over \"B C\"\nA in ref\nend ref\nA -> B\n@enduml\n",
            "@startuml\nparticipant <A>\nnote over \"B C\", <A>\nA in note\nend note\nlegend top left\nA here\nendlegend\nlegend A here\nalso A\nref over \"B C\"\nA in ref\nend ref\n<A> -> B\n@enduml\n",
        ),
        (
            "@startuml\nclass |Foo\nnote left of Foo {\nFoo in note\n}\nFoo --> Bar\n@enduml\n",
            "@startuml\nclass <Foo>\nnote left of <Foo> {\nFoo in note\n}\n<Foo> --> Bar\n@enduml\n",
        ),
        (
            "@startuml\nclass |Foo\nFoo --> Bar [[https://a.b/Foo]]\nurl of Foo is [[https://a.b/Foo]]\n@enduml\n",
            "@startuml\nclass <Foo>\n<Foo> --> Bar [[https://a.b/Foo]]\nurl of <Foo> is [[https://a.b/Foo]]\n@enduml\n",
        ),
        (
            "@startuml\nparticipant |Foo\nFoo -> Bar [[https://a.b/Foo]]\nurl of Foo is [[https://a.b/Foo]]\n@enduml\n",
            "@startuml\nparticipant <Foo>\n<Foo> -> Bar [[https://a.b/Foo]]\nurl of <Foo> is [[https://a.b/Foo]]\n@enduml\n",
        ),
        (
            "@startuml\n[First thing] as |F\n[Second thing]\nF --> [Second thing] : F\n@enduml\n",
            "@startuml\n[First thing] as <F>\n[Second thing]\n<F> --> [Second thing] : F\n@enduml\n",
        ),
        (
            "digraph a { |a -> b; a [label=\"a\"]; c:a -> a:n }\n",
            "digraph a { <a> -> b; <a> [label=\"a\"]; c:a -> <a>:n }\n",
        ),
    ] {
        assert_eq!(marked(src), want);
    }
}

#[test]
fn renames() {
    let renamed = |src: &str, to: &str| -> Result<String, String> {
        let (src, offset) = at_cursor(src);
        let mut out = src.clone();
        let ranges = rename(&src, offset, to, None).map_err(|e| e.to_string())?;
        for r in ranges.into_iter().rev() {
            out.replace_range(r, to);
        }
        Ok(out)
    };
    assert_eq!(
        renamed(
            "flowchart LR\n  |A[one A] --> B\n  style A fill:#f00\n  B --> A\n",
            "start"
        )
        .unwrap(),
        "flowchart LR\n  start[one A] --> B\n  style start fill:#f00\n  B --> start\n"
    );
    assert_eq!(
        renamed(
            "digraph { |\"my node\" -> b; b -> \"my node\" }",
            "your node"
        )
        .unwrap(),
        "digraph { \"your node\" -> b; b -> \"your node\" }"
    );
    let src = "flowchart LR\n  |A --> B\n";
    assert_eq!(renamed(src, "A").unwrap(), "flowchart LR\n  A --> B\n");
    assert_eq!(
        renamed(src, "B").unwrap_err(),
        "the diagram already has a `B`"
    );
    for bad in ["", "a b", "x[y]", "end", "a --> c", "C;D", "%% x"] {
        assert_eq!(
            renamed(src, bad).unwrap_err(),
            format!("`{bad}` cannot be written as a name here"),
        );
    }
    assert_eq!(
        renamed("|flowchart LR\n  A\n", "x").unwrap_err(),
        "there is no name here to rename"
    );

    // Not inside a longer name, nor over itself.
    assert_eq!(
        renamed(
            "flowchart LR\n  |a --> a-b\n  style a-b fill:#f00\n  a-b --> a\n",
            "x"
        )
        .unwrap(),
        "flowchart LR\n  x --> a-b\n  style a-b fill:#f00\n  a-b --> x\n"
    );
    assert_eq!(
        renamed(
            "flowchart LR\n  |a-a --> a-a-a\n  style a-a-a fill:#f00\n",
            "x"
        )
        .unwrap(),
        "flowchart LR\n  x --> a-a-a\n  style a-a-a fill:#f00\n"
    );

    // In a document with preprocessor lines, under a legend.
    assert_eq!(
        renamed(
            "@startuml\n!$who = \"the long name of the team\"\nlegend\nabout $who\nend legend\n\
             [|api] #pink\napi --> [db] : $who\n@enduml\n",
            "web"
        )
        .unwrap(),
        "@startuml\n!$who = \"the long name of the team\"\nlegend\nabout $who\nend legend\n\
         [web] #pink\nweb --> [db] : $who\n@enduml\n"
    );

    let (src, offset) = at_cursor("flowchart LR\n  |A[one A] --> B\n");
    assert_eq!(renamable(&src, offset, None), Some(offset..offset + 1));
    assert_eq!(renamable(&src, 3, None), None);

    let md = "```mermaid\nflowchart LR\n  A --> B\n```\n\n> ```dot\n> digraph { A -> b; b -> A }\n> ```\n";
    let at = md.rfind("A }").unwrap();
    let first = md.find("A ->").unwrap();
    assert_eq!(
        markdown::rename(md, at, "C").unwrap(),
        [first..first + 1, at..at + 1]
    );
    assert_eq!(markdown::renamable(md, at), Some(at..at + 1));
    assert!(markdown::rename(md, md.len(), "C").is_err());
}

/// The names written in the valid fixtures can be renamed.
#[test]
fn fixtures_rename_every_name() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut refused = Vec::new();
    let mut renamed = 0;
    let mut dirs = vec![dir];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let Some(lang) = Lang::of_path(&path).filter(|_| dir.ends_with("valid")) else {
                continue;
            };
            let src = std::fs::read_to_string(&path).unwrap();
            for s in symbols(&src, Some(lang)) {
                match rename(&src, s.range.start, "renamed1", Some(lang)) {
                    Ok(_) => renamed += 1,
                    // An activity's step, a state's `[*]`, and the like.
                    Err(e) if e.to_string().ends_with("is not written as a name") => {}
                    Err(_) => {
                        let file = path.file_name().unwrap().to_string_lossy();
                        refused.push(format!("{file} {}", s.name));
                    }
                }
            }
        }
    }
    refused.sort();
    refused.dedup();
    // The branch a git graph starts on, a DOT cluster's prefix, and names in
    // brackets in Chen diagrams and WBSs.
    assert_eq!(
        refused,
        [
            "basic.mmd main",
            "chen.puml GUEST",
            "chen.puml MEMBER",
            "clusters.dot cluster_0",
            "clusters.dot cluster_1",
            "features.mmd main",
            "upward.mmd main",
            "vertical.mmd main",
            "wbs.puml P",
            "wbs.puml T",
        ]
    );
    assert!(renamed > 500, "{renamed}");
}
