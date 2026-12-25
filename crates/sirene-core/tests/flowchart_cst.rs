//! Snapshot tests of the flowchart syntax tree over fixture files.
//!
//! Every fixture must round-trip byte for byte (FLOWCH-1). Fixtures under `valid/` must parse
//! without diagnostics; fixtures under `errors/` must produce at least one.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use sirene_core::flowchart;

fn render(src: &str) -> (String, usize) {
    let parse = flowchart::parse(src);
    assert_eq!(
        parse.syntax().to_string(),
        src,
        "tree text differs from source"
    );
    let mut out = parse.debug_tree();
    out.push_str("--- diagnostics ---\n");
    for d in parse.diagnostics() {
        writeln!(out, "{:?}: {}", d.range, d.message).unwrap();
    }
    (out, parse.diagnostics().len())
}

fn fixtures(dir: &str) -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/flowchart")
        .join(dir);
    let mut out: Vec<_> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
        .map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            (name, fs::read_to_string(&path).unwrap())
        })
        .collect();
    out.sort();
    assert!(!out.is_empty(), "no fixtures in {}", dir.display());
    out
}

#[test]
fn valid_fixtures() {
    for (name, src) in fixtures("valid") {
        let (out, errors) = render(&src);
        assert_eq!(errors, 0, "{name} has diagnostics:\n{out}");
        insta::assert_snapshot!(format!("valid__{name}"), out);
    }
}

#[test]
fn error_fixtures() {
    for (name, src) in fixtures("errors") {
        let (out, errors) = render(&src);
        assert!(errors > 0, "{name} has no diagnostics");
        insta::assert_snapshot!(format!("errors__{name}"), out);
    }
}

#[test]
fn empty_input() {
    let (out, errors) = render("");
    assert_eq!(errors, 1);
    assert!(out.contains("there is no diagram"));
}

#[test]
fn crlf_line_endings() {
    let src = "flowchart LR\r\n    A --> B\r\n    %% comment\r\n    B --> C\r\n";
    let parse = flowchart::parse(src);
    assert_eq!(parse.syntax().to_string(), src);
    assert!(parse.diagnostics().is_empty(), "{:?}", parse.diagnostics());
}

#[test]
fn no_trailing_newline() {
    let parse = flowchart::parse("flowchart LR\n    A --> B[label]");
    assert!(parse.diagnostics().is_empty(), "{:?}", parse.diagnostics());
}

#[test]
fn comment_after_semicolon_is_not_a_comment() {
    let parse = flowchart::parse("flowchart LR\n    A;%% not a comment\n");
    assert_eq!(parse.diagnostics().len(), 1);
}

/// The messages for common mistakes say what to write (FLOWCH-4, FLOWCH-6, FLOWCH-8).
#[test]
fn unclosed_blocks_are_one_error_on_the_opener() {
    for (src, opener) in [
        ("flowchart LR\n  subgraph S\n    A\n", "subgraph"),
        ("classDiagram\n  class A {\n    +b\n", "{"),
        ("classDiagram\n  namespace N {\n    class A {\n", "{"),
        (
            "stateDiagram-v2\n  state A {\n    state B {\n      C\n",
            "{",
        ),
        ("erDiagram\n  A {\n    int id\n", "{"),
        ("requirementDiagram\n  requirement r {\n    id: 1\n", "{"),
        (
            "C4Context\n  System_Boundary(b, \"B\") {\n    System(s, \"S\")\n",
            "{",
        ),
        ("zenuml\n  if(x) {\n    A.b()\n", "{"),
        ("block-beta\n  block\n    a\n", "block"),
        (
            "wardley-beta\n  component A [0.5, 0.5]\n  pipeline A {\n    component B [0.6]\n",
            "{",
        ),
        (
            "usecase-beta\n  systemBoundary S\n    a\n",
            "systemBoundary",
        ),
        ("digraph {\n  a -> b [color=red\n  ", "["),
        ("digraph {\n  subgraph x {\n    a -> b\n", "{"),
        (
            "@startuml\nA -> B\nnote left of A\n  x\n@enduml\n",
            "note left of A",
        ),
    ] {
        let found = sirene_core::diagram::lower(src).diagnostics;
        let unclosed: Vec<_> = found
            .iter()
            .filter(|d| d.message.starts_with("unclosed"))
            .collect();
        assert_eq!(unclosed.len(), 1, "{src}: {found:?}");
        assert_eq!(&src[unclosed[0].range], opener, "{src}");
        assert_eq!(found.len(), 1, "{src}: {found:?}");
    }
}

#[test]
fn common_mistakes() {
    let messages = |src: &str| -> Vec<String> {
        let lowered = sirene_core::diagram::lower(src);
        let text = |d: &sirene_core::Diagnostic| d.message.clone();
        lowered.diagnostics.iter().map(text).collect()
    };
    let one = |src: &str, message: &str| assert_eq!(messages(src), [message], "{src}");
    let header = |word: &str, header: &str| {
        let message = format!("unknown diagram type `{word}`; did you mean `{header}`?");
        one(&format!("{word}\n  A->>B: x\n"), &message);
    };
    header("sequencediagram", "sequenceDiagram");
    header("sequence", "sequenceDiagram");
    header("statediagram-v2", "stateDiagram-v2");
    header("ganttt", "gantt");
    header("digrpah", "digraph");
    let dot = "a DOT graph starts with `digraph {` or `digraph name {`";
    one("digraph\n  a -> b\n", dot);
    one("digraph my graph {\n  a -> b\n}\n", dot);
    header("pieChart", "pie");
    header("usecaseDiagram", "usecase-beta");
    header("clasDiagram", "classDiagram");
    // A flowchart's other statements are still read.
    one(
        "flowchat LR\n  A --> B\n",
        "unknown diagram type `flowchat`; did you mean `flowchart`?",
    );
    let first = "expected a diagram type first, such as `flowchart LR` or `sequenceDiagram`";
    one("A --> B\n", first);
    one("Info --> B\n", first);
    let none = "there is no diagram; one starts with its type, such as `flowchart LR`";
    one("", none);
    one("%% only a comment\n", none);
    one(
        "```mermaid\nflowchart LR\n  A --> B\n```\n",
        "a diagram has no Markdown fence; leave this line and the closing one out",
    );
    one(
        "A -> B: hi\n@enduml\n",
        "a PlantUML diagram starts with `@startuml` or another `@start` line",
    );

    let flow = |line: &str, message: &str| one(&format!("flowchart LR\n  {line}\n"), message);
    flow("A -> B", "`->` is not an edge; write `-->`");
    flow("A => B", "`=>` is not an edge; write `==>`");
    flow("A - B", "`-` is not an edge; write `---` or `-->`");
    flow(
        "A <- B",
        "an edge has no head only at its start; swap its ends",
    );
    flow(
        "my node --> B",
        "expected an edge such as `-->`, `&`, a new line, or `;`",
    );
    let quotes = |c: char, around: &str| format!("text with `{c}` in it needs quotes: `{around}`");
    flow("A[f(x)] --> B", &quotes('(', "[\"...\"]"));
    flow("A(f(x)) --> B", &quotes('(', "(\"...\")"));
    flow("A{a[1]?} --> B", &quotes('[', "{\"...\"}"));
    flow(
        "A[say \"hi\"] --> B",
        &(quotes('"', "[\"...\"]") + ", and `#quot;` for the `\"`"),
    );
    flow("A -->|f(x)| B", &quotes('(', "|\"...\"|"));
    // The text is read whole, and what follows it.
    let lowered = sirene_core::diagram::lower("flowchart LR\n  A[O(n) time] --> B\n");
    let graph = lowered.diagram.graph().unwrap();
    assert_eq!(graph.nodes[0].label.text, "O(n) time");
    assert_eq!(graph.edges.len(), 1);

    one(
        "stateDiagram-v2\n  a -> b\n",
        "expected `-->` and a state, `:` and a description, or a new line",
    );
    one(
        "classDiagram\n  A <|- B\n",
        "expected a relation such as `<|--`, `:` and a member, or a new line",
    );
    one(
        "erDiagram\n  A has B\n",
        "expected a relationship such as `||--o{`, `{`, or a new line",
    );
}
