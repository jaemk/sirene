//! Titles and labels of several lines, in the scene and as text (PCOM-1, PSEQ-4, PCLS-3), and
//! `title` in the PlantUML kinds whose own language has none.

use sirene_core::ascii::{Charset, Options};
use sirene_core::diagram;
use sirene_core::scene::{Approx, Primitive, Scene, Segment, TextMetrics, Theme, svg};

fn scene(src: &str) -> Scene {
    diagram::lower(src)
        .diagram
        .scene(&Approx, &Theme::LIGHT)
        .unwrap()
}

fn text(src: &str) -> String {
    diagram::lower(src)
        .diagram
        .ascii(&Options::new(Charset::Unicode))
        .unwrap()
}

/// The text runs of a scene with their centers.
fn runs(scene: &Scene) -> Vec<(&str, f32, f32)> {
    (scene.elements.iter())
        .filter_map(|e| match &e.primitive {
            Primitive::Text { text, center, .. } => Some((text.as_str(), center.x, center.y)),
            _ => None,
        })
        .collect()
}

/// Where `text` is drawn, in the brackets of a frame's label or not.
fn at(scene: &Scene, text: &str) -> (f32, f32) {
    let found: Vec<_> = (runs(scene).into_iter())
        .filter(|r| r.0.trim_matches(['[', ']']) == text)
        .map(|r| (r.1, r.2))
        .collect();
    assert_eq!(found.len(), 1, "{text:?} in {:?}", runs(scene));
    found[0]
}

/// Checks that `second` is drawn right under `first`, each centered on the same line.
fn stacked(scene: &Scene, first: &str, second: &str, line: f32) {
    let ((x, y), (x2, y2)) = (at(scene, first), at(scene, second));
    assert!((x - x2).abs() < 1.0, "{first} at {x}, {second} at {x2}");
    assert!(
        (y2 - y - line).abs() < 0.5,
        "{first} at {y}, {second} at {y2}"
    );
}

/// A document of each PlantUML kind that reads `title`, as its first line, body, and last line.
const KINDS: &[[&str; 3]] = &[
    ["@startuml", "A -> B : hi", "@enduml"],
    ["@startuml", "start\n:a;\nstop", "@enduml"],
    ["@startuml", "class A\nA --> B", "@enduml"],
    ["@startuml", "[*] --> A", "@enduml"],
    ["@startuml", "[a] --> [b]", "@enduml"],
    [
        "@startuml",
        "robust \"A\" as A\n@0\nA is x\n@5\nA is y",
        "@enduml",
    ],
    ["@startmindmap", "* a\n** b", "@endmindmap"],
    ["@startwbs", "* a\n** b", "@endwbs"],
    ["@startgantt", "[a] lasts 3 days", "@endgantt"],
    [
        "@startchronology",
        "[a] happens on 2024-01-01",
        "@endchronology",
    ],
    ["@startchen", "entity A {\nB\n}", "@endchen"],
    [
        "@startnwdiag",
        "nwdiag {\nnetwork a {\nx\n}\n}",
        "@endnwdiag",
    ],
    ["@startjson", "{\"a\": 1}", "@endjson"],
    ["@startyaml", "a: 1", "@endyaml"],
    ["@startebnf", "a = \"b\";", "@endebnf"],
    ["@startregex", "a|b", "@endregex"],
    ["@startfiles", "/a/b.txt", "@endfiles"],
    ["@startsalt", "{\n[ok]\n}", "@endsalt"],
    ["@startboard", "Todo\n+ Write", "@endboard"],
    ["@startwire", "* a [40x40]", "@endwire"],
];

#[test]
fn each_line_of_a_title_is_centered() {
    for [start, body, end] in KINDS {
        let src = format!("{start}\ntitle One\\nTwo\n{body}\n{end}\n");
        let lowered = diagram::lower(&src);
        assert!(
            lowered.diagnostics.is_empty(),
            "{src}{:?}",
            lowered.diagnostics
        );
        let s = scene(&src);
        stacked(&s, "One", "Two", Theme::LIGHT.line_height * 1.2);
        let (x, y) = at(&s, "One");
        assert!((x - s.width / 2.0).abs() < 1.0, "{x} of {}\n{src}", s.width);
        let above = runs(&s).into_iter().filter(|r| r.2 < y).count();
        assert_eq!(above, 0, "{src}");

        let rows = text(&src);
        let mut lines = rows.lines().map(str::trim);
        assert_eq!(lines.next(), Some("One"), "{rows}");
        assert_eq!(lines.next(), Some("Two"), "{rows}");
        assert_eq!(lines.next(), Some(""), "{rows}");
    }
}

#[test]
fn a_title_block_is_drawn_as_its_lines() {
    for [start, body, end] in KINDS {
        let line = format!("{start}\ntitle One\\nTwo\n{body}\n{end}\n");
        let block = format!("{start}\ntitle\n  One\n  Two\nend title\n{body}\n{end}\n");
        let [line, block] = [line, block].map(|src| (svg::write(&scene(&src)), text(&src)));
        assert_eq!(line, block, "{start} {body}");
    }
}

/// Without a title, nothing is drawn above the diagram.
#[test]
fn a_blank_title_takes_no_room() {
    for [start, body, end] in KINDS {
        if *start == "@startregex" {
            continue;
        }
        let without = format!("{start}\n{body}\n{end}\n");
        let blank = format!("{start}\ntitle\n  \nend title\n{body}\n{end}\n");
        assert_eq!(text(&without), text(&blank), "{start} {body}");
    }
}

/// Everything is inside the drawing of a diagram that is narrower than its title.
#[test]
fn a_drawing_is_as_wide_as_its_title() {
    let title = "A title that is a good deal wider than the diagram under it";
    for [start, body, end] in KINDS {
        let src = format!("{start}\ntitle {title}\n{body}\n{end}\n");
        let scene = scene(&src);
        let mut span = (f32::MAX, f32::MIN);
        let mut add = |left: f32, right: f32| span = (span.0.min(left), span.1.max(right));
        for e in &scene.elements {
            match &e.primitive {
                Primitive::Text {
                    text, center, size, ..
                } => {
                    let half = Approx.width(text, *size) / 2.0;
                    add(center.x - half, center.x + half);
                }
                Primitive::Path { clip: Some(r), .. } => add(r.x, r.x + r.w),
                Primitive::Path { segments, .. } => {
                    for s in segments {
                        if let Segment::Move(p)
                        | Segment::Line(p)
                        | Segment::Arc { to: p, .. }
                        | Segment::Cubic { to: p, .. } = s
                        {
                            add(p.x, p.x);
                        }
                    }
                }
                _ => {}
            }
        }
        assert!(
            span.0 >= 0.0 && span.1 <= scene.width,
            "{span:?} of {}\n{src}",
            scene.width
        );
    }
}

#[test]
fn cluster_titles_have_lines() {
    for src in [
        "flowchart TD\n  subgraph s[\"One<br/>Two\"]\n    a --> b\n  end\n",
        "stateDiagram-v2\n  state \"One<br/>Two\" as s {\n    a --> b\n  }\n",
        "block-beta\n  block:g[\"One<br/>Two\"]\n    a b\n  end\n",
        "@startuml\npackage \"One\\nTwo\" {\n  class A\n}\n@enduml\n",
        "@startuml\nframe \"One\\nTwo\" {\n  [a]\n}\n@enduml\n",
        "digraph {\n  subgraph cluster_s {\n    label=\"One\\nTwo\";\n    a -> b\n  }\n}\n",
    ] {
        stacked(&scene(src), "One", "Two", Theme::LIGHT.line_height);
        let rows = text(src);
        let first = rows.lines().position(|l| l.contains(" One ")).unwrap();
        assert!(
            rows.lines().nth(first + 1).unwrap().contains("Two"),
            "{rows}"
        );
    }
}

#[test]
fn sequence_labels_have_lines() {
    let puml = |body: &str| format!("@startuml\n{body}\n@enduml\n");
    let mermaid = |body: &str| format!("sequenceDiagram\n{body}\n");
    for src in [
        puml("box \"one\\ntwo\"\nparticipant A\nend box\nA -> B : hi"),
        puml("alt one\\ntwo\nA -> B : hi\nend"),
        puml("alt x\nA -> B : hi\nelse one\\ntwo\nB -> A : no\nend"),
        puml("group one\\ntwo\nA -> B : hi\nend"),
        puml("A -> B : hi\n== one\\ntwo ==\nA -> B : hi"),
        puml("A -> B : hi\n... one\\ntwo ...\nA -> B : hi"),
        mermaid("box one<br/>two\nparticipant A\nend\nA->>B: hi"),
        mermaid("loop one<br/>two\nA->>B: hi\nend"),
        mermaid("alt x\nA->>B: hi\nelse one<br>two\nB->>A: no\nend"),
        mermaid("par x\nA->>B: hi\nand one<br />two\nB->>A: no\nend"),
    ] {
        stacked(&scene(&src), "one", "two", Theme::LIGHT.line_height);
        let rows = text(&src);
        let row = |word: &str| rows.lines().position(|l| l.contains(word));
        assert_eq!(row("two"), row("one").map(|r| r + 1), "{rows}");
    }
}

#[test]
fn rows_of_a_class_have_lines() {
    let s =
        scene("@startuml\nclass A {\n  +one\\ntwo\n  .. three\\nfour ..\n  +five()\n}\n@enduml\n");
    let rows: Vec<&str> = runs(&s).iter().map(|r| r.0).collect();
    assert_eq!(rows, ["A", "+one", "two", "three", "four", "+five()"]);

    let rows = text("@startuml\nmap M {\n  a => one\\ntwo\n  b\\nc *-> T\n}\nclass T\n@enduml\n");
    let map: Vec<&str> = (rows.lines())
        .map(|l| l.trim_matches([' ', '│']))
        .filter(|l| l.contains(['a', 'b', 'c', 't']))
        .collect();
    assert!(map[0].contains('a') && map[0].contains("one"), "{rows}");
    assert_eq!(map[1], "two", "{rows}");
}

#[test]
fn gantt_and_timing_names_have_lines() {
    let line = Theme::LIGHT.line_height;
    let s = scene("@startgantt\n-- one\\ntwo --\n[three\\nfour] lasts 9 days\n@endgantt\n");
    stacked(&s, "one", "two", line);
    stacked(&s, "three", "four", line);
    let s = scene("@startuml\nconcise \"C\" as C\n@0\nC is \"one\\ntwo\"\n@90\nC is x\n@enduml\n");
    stacked(&s, "one", "two", line);
}

/// A line that is the body's own syntax is not a title.
#[test]
fn a_row_of_cells_and_a_node_are_not_titles() {
    let rows = text("@startsalt\n{\ntitle One | \"two\"\n}\n@endsalt\n");
    assert!(!rows.starts_with("One"), "{rows}");
    assert!(rows.contains("title One"), "{rows}");
    let rows = text("@startdot\ndigraph {\n  title -> a\n  title\n}\n@enddot\n");
    assert!(rows.contains("( title )"), "{rows}");
}

#[test]
fn a_frontmatter_title_may_have_several_lines() {
    for title in [
        "First Second",
        "|\n  First\n  Second",
        ">-\n  First\n  Second",
        "First\n  Second",
        "\"First\n  Second\"",
    ] {
        let rows = text(&format!(
            "---\ntitle: {title}\nconfig:\n  theme: dark\n---\nflowchart TD\n  a --> b\n"
        ));
        assert!(rows.starts_with("First Second\n"), "{title:?}\n{rows}");
    }
}
