//! Property tests for PlantUML sequence diagrams: the tree holds any source exactly (PSEQ-1),
//! and any source lowers to a well-formed sequence model that draws.

use proptest::prelude::*;
use sirene_core::ascii::{Charset, Options};
use sirene_core::diagram::Diagram;
use sirene_core::scene::{Approx, Theme};
use sirene_core::sequence::{Event, Sequence};
use sirene_core::{TextSize, plantuml};

/// A sequence diagram's participant indices are in range, a graph's edges join its nodes, and
/// the diagram draws in both renderers.
fn check(d: &Diagram) -> Result<(), TestCaseError> {
    match d {
        Diagram::Sequence(s) => check_sequence(s)?,
        Diagram::Graph(g) => {
            for e in &g.edges {
                let known =
                    |id: &str| g.node(id).is_some() || g.subgraphs.iter().any(|s| s.id == id);
                prop_assert!(known(&e.from) && known(&e.to), "{e:?}");
            }
        }
        _ => {}
    }
    for charset in [Charset::Unicode, Charset::Ascii] {
        d.ascii(&Options::new(charset)).unwrap();
    }
    d.scene(&Approx, &Theme::LIGHT).unwrap();
    Ok(())
}

fn check_sequence(s: &Sequence) -> Result<(), TestCaseError> {
    let n = s.participants.len();
    for e in &s.events {
        let indices: Vec<usize> = match e {
            Event::Message(m) => vec![m.from, m.to],
            Event::Note(note) => note.participants.clone(),
            Event::Ref { participants, .. } => participants.clone(),
            Event::Activate(p, _) | Event::Deactivate(p) | Event::Create(p) | Event::Destroy(p) => {
                vec![*p]
            }
            _ => vec![],
        };
        for p in indices {
            prop_assert!(p < n, "{p} >= {n}: {e:?}");
        }
    }
    Ok(())
}

/// Pieces biased toward PlantUML syntax, so the parser's and the lowering's branches get
/// exercised.
fn puml_ish() -> impl Strategy<Value = String> {
    #[rustfmt::skip]
    let pieces = prop::sample::select(vec![
        "@startuml", "@enduml", "@startmindmap", "\n", "\r\n", " ", " ", "\t", "'", "/'", "'/",
        "participant ", "actor ", "database ", "queue ", "as ", "order ", "1", "-5", "\"", "\"x\"",
        "A", "B", "C", "[", "]", "?", "->", "-->", "<-", "<->", "->>", "->x", "x->", "o->", "->o",
        "-[#red]>", "-[bold,dotted]>", "& ", "#pink ", "<<s>>", "-\\", "//", "++", "--", "**", "!!", ":", " : text", "note ", "hnote ",
        "left ", "right ", "over ", "of ", "across", "end note", "ref ", "end ref", "alt",
        "else", "opt", "loop", "group ", "[x]", "end", "box ", "end box", "==", "...", "|||",
        "||40||", "||99999999999||", "return", "activate ", "deactivate ", "create ",
        "destroy ", "autonumber", " stop", " resume", "hide footbox", "title", "end title",
        "legend", "endlegend", "skinparam", "{", "}", "!include", "!define", "#red", "<<s>>",
        "class", "é", "🐟", "\\n", "start", "stop", ":", ";", ":act;", "if (", ") then (",
        "elseif", "endif", "while", "endwhile", "repeat", "repeat while", "backward",
        "fork", "fork again", "end fork", "split", "end split", "switch", "case", "endswitch",
        "partition P {", "|Lane|", "-> lbl;", "#red:", "detach", "kill", "break", "(A)",
        "!$a = ", "$a", "$a + 1", "!if ", "!ifdef ", "!else", "!endif", "!while ", "!endwhile",
        "%strlen(", "%substr(", "%newline()", ")", ",", "(", "!function $f(", "!return ",
        "!endfunction", "!procedure $p(", "!endprocedure", "!definelong ", "!enddefinelong",
        "!define X(a) ", "X(", "@startdef x", "@enddef", "!includedef x", "$f(", "$p(1)",
        "@startsalt", "@endsalt", "{#", "{^\"t\"", "|", "[ OK ]", "(X)", "^d^", "<style>",
        "</style>", "/* ", " */", "@startditaa", "@endditaa", "+--+", "| c1AB |", "--->",
    ]);
    prop::collection::vec(pieces, 0..64).prop_map(|v| v.concat())
}

fn name() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec!["A", "B", "C", "\"Long name\"", "é", "x1"])
}

fn arrow() -> impl Strategy<Value = &'static str> {
    #[rustfmt::skip]
    let arrows = prop::sample::select(vec![
        "->", "-->", "->>", "-->>", "-\\", "-//", "->x", "x->", "<-", "<--", "<->", "<-->",
        "-x",
    ]);
    arrows
}

fn statement() -> impl Strategy<Value = String> {
    let kinds = prop::sample::select(vec!["participant", "actor", "boundary", "queue"]);
    let modifier = prop::sample::select(vec!["", " ++", " **", " !!", " ++--"]);
    let side = prop::sample::select(vec!["left", "right"]);
    let simple = prop_oneof![
        (kinds, name()).prop_map(|(k, n)| format!("{k} {n}")),
        (name(), arrow(), name(), modifier)
            .prop_map(|(a, arrow, b, m)| format!("{a} {arrow} {b}{m} : msg")),
        (arrow(), name()).prop_map(|(arrow, b)| format!("[{arrow} {b} : in")),
        (name(), side).prop_map(|(n, s)| format!("note {s} of {n} : n")),
        (name(), name()).prop_map(|(a, b)| format!("note over {a}, {b}\n  x\nend note")),
        name().prop_map(|n| format!("ref over {n} : r")),
        Just("== sep ==".to_owned()),
        Just("... wait ...".to_owned()),
        Just("||30||".to_owned()),
        Just("autonumber".to_owned()),
        Just("hide footbox".to_owned()),
    ];
    simple.prop_recursive(3, 24, 4, |inner| {
        (
            prop::sample::select(vec!["alt a", "opt", "loop 2", "group g [x]", "critical"]),
            prop::collection::vec(inner.clone(), 0..3),
            prop::collection::vec(inner, 0..3),
        )
            .prop_map(|(head, a, b)| {
                format!("{head}\n{}\nelse\n{}\nend", a.join("\n"), b.join("\n"))
            })
    })
}

/// A well-formed diagram.
fn document() -> impl Strategy<Value = String> {
    prop::collection::vec(statement(), 0..10)
        .prop_map(|stmts| format!("@startuml\n{}\n@enduml\n", stmts.join("\n")))
}

/// A well-formed activity statement, with nested blocks (PACT-*).
fn activity_statement() -> impl Strategy<Value = String> {
    let simple = prop_oneof![
        prop::sample::select(vec![
            ":a;",
            ":two\nlines;",
            "#pink:colored|",
            ":send>",
            "-> label;",
            "-[#red,dashed]->",
            "detach",
            "stop",
            "end",
            "kill",
            "(C)",
            "note right: n",
            "note left\nx\nend note",
            "|L1|",
            "|L2|",
        ])
        .prop_map(str::to_owned),
    ];
    simple.prop_recursive(3, 24, 4, |inner| {
        let body = || prop::collection::vec(inner.clone(), 0..3).prop_map(|v| v.join("\n"));
        prop_oneof![
            (body(), body()).prop_map(|(a, b)| format!(
                "if (c) then (yes)\n{a}\nelseif (d) then\n{b}\nelse (no)\n{a}\nendif"
            )),
            body().prop_map(|a| format!("while (w) is (y)\n{a}\nbreak\nendwhile (n)")),
            body().prop_map(|a| format!(
                "repeat\n{a}\nbackward :b;\nrepeat while (r) is (y) not (n)"
            )),
            (body(), body()).prop_map(|(a, b)| format!("fork\n{a}\nfork again\n{b}\nend fork")),
            (body(), body()).prop_map(|(a, b)| format!("split\n{a}\nsplit again\n{b}\nend split")),
            (body(), body())
                .prop_map(|(a, b)| format!("switch (s)\ncase (1)\n{a}\ncase (2)\n{b}\nendswitch")),
            body().prop_map(|a| format!("partition P {{\n{a}\n}}")),
            body().prop_map(|a| format!("group G\n{a}\nend group")),
        ]
    })
}

fn activity() -> impl Strategy<Value = String> {
    prop::collection::vec(activity_statement(), 0..8)
        .prop_map(|stmts| format!("@startuml\nstart\n{}\n@enduml\n", stmts.join("\n")))
}

/// A well-formed class diagram statement (PCLS-*).
fn class_statement() -> impl Strategy<Value = String> {
    let names = || prop::sample::select(vec!["A", "B", "C", "\"Long name\"", "x.y.Z", "Box<T>"]);
    let kinds = prop::sample::select(vec![
        "class",
        "abstract class",
        "interface",
        "enum",
        "object",
        "entity",
        "struct",
        "circle",
        "diamond",
    ]);
    let arrows = prop::sample::select(vec![
        "<|--",
        "*--",
        "o--",
        "-->",
        "..>",
        "..|>",
        "--",
        "..",
        "-up->",
        "-left-",
        "-[#red]->",
        "-[hidden]-",
        "}o--||",
        "---",
        "->",
    ]);
    let members = prop::sample::select(vec![
        "",
        " {\n  -id : int\n  +run()\n}",
        " {\n  a\n  --\n  b()\n  .. t ..\n}",
        " {}",
        " <<S>> #pink",
        " extends B",
        " implements B, C",
    ]);
    let simple = prop_oneof![
        (kinds, names(), members).prop_map(|(k, n, m)| format!("{k} {n}{m}")),
        (names(), arrows, names()).prop_map(|(a, arrow, b)| format!("{a} {arrow} {b}")),
        (names(), names()).prop_map(|(a, b)| format!("{a} \"1\" *-- \"n\" {b} : has >")),
        names().prop_map(|n| format!("{n} : +field : int")),
        names().prop_map(|n| format!("note right of {n} : n")),
        Just("note \"free\" as N".to_owned()),
        Just("hide empty members".to_owned()),
        Just("left to right direction".to_owned()),
    ];
    simple.prop_recursive(2, 16, 4, |inner| {
        (
            prop::sample::select(vec!["package P", "namespace N", "together"]),
            prop::collection::vec(inner, 0..4),
        )
            .prop_map(|(head, body)| format!("{head} {{\n{}\n}}", body.join("\n")))
    })
}

/// A well-formed state diagram statement (PSTA-*).
fn state_statement() -> impl Strategy<Value = String> {
    let names = || prop::sample::select(vec!["A", "B", "C", "[*]", "[H]", "\"Long\""]);
    let arrows = prop::sample::select(vec![
        "-->",
        "->",
        "-up->",
        "-left->",
        "-[#red,dotted]->",
        "--->",
    ]);
    let decls = prop::sample::select(vec![
        "state S",
        "state \"Long name\" as L",
        "state S : does x",
        "state c <<choice>>",
        "state f <<fork>>",
        "state j <<join>>",
        "state h <<history>>",
        "state S #pink",
        "S : more",
        "note right of S : n",
        "note \"free\" as N",
        "hide empty description",
    ]);
    let simple = prop_oneof![
        decls.prop_map(str::to_owned),
        (names(), arrows, names()).prop_map(|(a, arrow, b)| format!("{a} {arrow} {b} : ev")),
    ];
    simple.prop_recursive(3, 24, 4, |inner| {
        (
            prop::sample::select(vec!["Outer", "Inner", "\"Long comp\" as LC"]),
            prop::collection::vec(inner.clone(), 0..3),
            prop::collection::vec(inner, 0..3),
            any::<bool>(),
        )
            .prop_map(|(name, a, b, split)| {
                let sep = if split { "\n--\n" } else { "\n" };
                format!("state {name} {{\n{}{sep}{}\n}}", a.join("\n"), b.join("\n"))
            })
    })
}

/// Use case, component, and deployment statements, with containers holding more of them.
fn description_statement() -> impl Strategy<Value = String> {
    let ends = || {
        prop::sample::select(vec![
            "A",
            "Card",
            ":Actor:",
            "(Use)",
            "(Use two)",
            "[Comp]",
            "[Comp-1]",
            "() I",
            "\"Long\"",
            "Box",
        ])
    };
    let arrows = prop::sample::select(vec![
        "-->",
        "->",
        "..>",
        ".>",
        "--",
        "-up->",
        "-left->",
        "<--",
        "-[#red,dashed]->",
        "--->",
    ]);
    let decls = prop::sample::select(vec![
        "actor A",
        "actor :Long actor: as LA <<Human>>",
        "usecase (Use one) as U1",
        "(Use)",
        "(Use) #pink",
        "[Comp]",
        "[Comp] as C2 <<service>>",
        "() I",
        "component C3 [\n  multi\n  line\n]",
        "node N #lightblue",
        "database Db",
        "cloud Net",
        "queue Q",
        "artifact \"app.jar\" as Jar",
        "label \"text\"",
        "note right of A : n",
        "note left of (Use) : n",
        "note \"free\" as NF",
        "skinparam actorStyle hollow",
    ]);
    let simple = prop_oneof![
        decls.prop_map(str::to_owned),
        (ends(), arrows, ends()).prop_map(|(a, arrow, b)| format!("{a} {arrow} {b} : x")),
    ];
    simple.prop_recursive(3, 24, 4, |inner| {
        (
            prop::sample::select(vec!["package P", "node \"App\" as App", "rectangle R"]),
            prop::collection::vec(inner, 0..4),
        )
            .prop_map(|(name, body)| format!("{name} {{\n{}\n}}", body.join("\n")))
    })
}

/// A mindmap or WBS node line under the root, at depth 2 to 5.
fn tree_line() -> impl Strategy<Value = String> {
    (
        2..6usize,
        prop::sample::select(vec!["*", "+", "-"]),
        prop::sample::select(vec!["", "_", "[#pink]", "[#pink]_"]),
        prop::sample::select(vec!["a", "long text", ":multi\nline;", "x <<style>>"]),
    )
        .prop_map(|(depth, c, decor, text)| format!("{}{decor} {text}", c.repeat(depth)))
}

/// Gantt statements naming tasks `A` to `D`.
fn gantt_statement() -> impl Strategy<Value = String> {
    let task = || prop::sample::select(vec!["A", "B", "C", "D"]);
    let clause = prop::sample::select(vec![
        "lasts 3 days",
        "lasts 1 week",
        "requires 0 days",
        "starts 2026-01-07",
        "ends 2026-01-20",
        "starts D+2",
        "is 50% complete",
        "is 100% completed",
    ]);
    prop_oneof![
        (task(), clause.clone()).prop_map(|(t, c)| format!("[{t}] {c}")),
        (task(), clause).prop_map(|(t, c)| format!("then [{t}] {c}")),
        (task(), task()).prop_map(|(a, b)| format!("[{b}] starts at [{a}]'s end")),
        (task(), task()).prop_map(|(a, b)| format!("[{b}] happens 1 day after [{a}]'s start")),
        Just("-- Section --".to_owned()),
        Just("saturday are closed".to_owned()),
        Just("2026-01-08 to 2026-01-09 are closed".to_owned()),
        Just("printscale weekly".to_owned()),
    ]
}

/// A JSON or YAML value: a scalar, an object, or an array.
#[derive(Debug, Clone)]
enum Tree {
    Scalar(String),
    Object(Vec<(String, Tree)>),
    Array(Vec<Tree>),
}

fn data_tree() -> impl Strategy<Value = Tree> {
    let scalar = prop::sample::select(vec!["1", "-2.5", "true", "null", "text", "a b", "x:y"])
        .prop_map(|s| Tree::Scalar(s.to_owned()));
    scalar.prop_recursive(4, 24, 4, |inner| {
        prop_oneof![
            prop::collection::vec(("[a-z]{1,4}", inner.clone()), 0..4).prop_map(Tree::Object),
            prop::collection::vec(inner, 0..4).prop_map(Tree::Array),
        ]
    })
}

impl Tree {
    fn json(&self) -> String {
        match self {
            Tree::Scalar(s) if matches!(s.as_str(), "1" | "-2.5" | "true" | "null") => s.clone(),
            Tree::Scalar(s) => format!("{s:?}"),
            Tree::Object(p) => {
                let p: Vec<_> = p
                    .iter()
                    .map(|(k, v)| format!("{k:?}: {}", v.json()))
                    .collect();
                format!("{{{}}}", p.join(", "))
            }
            Tree::Array(a) => {
                let a: Vec<_> = a.iter().map(Tree::json).collect();
                format!("[{}]", a.join(",\n"))
            }
        }
    }

    /// Block YAML at `indent`; empty collections as `{}` and `[]`.
    fn yaml(&self, indent: usize, out: &mut String) {
        let pad = " ".repeat(indent);
        let scalar = |s: &str| {
            if s.contains(':') {
                format!("{s:?}")
            } else {
                s.to_owned()
            }
        };
        match self {
            Tree::Scalar(s) => out.push_str(&format!("{pad}{}\n", scalar(s))),
            Tree::Object(p) if p.is_empty() => out.push_str(&format!("{pad}{{}}\n")),
            Tree::Array(a) if a.is_empty() => out.push_str(&format!("{pad}[]\n")),
            Tree::Object(p) => {
                for (k, v) in p {
                    match v {
                        Tree::Scalar(s) => out.push_str(&format!("{pad}{k}: {}\n", scalar(s))),
                        Tree::Object(c) if c.is_empty() => {
                            out.push_str(&format!("{pad}{k}: {{}}\n"))
                        }
                        Tree::Array(c) if c.is_empty() => out.push_str(&format!("{pad}{k}: []\n")),
                        _ => {
                            out.push_str(&format!("{pad}{k}:\n"));
                            v.yaml(indent + 2, out);
                        }
                    }
                }
            }
            Tree::Array(a) => {
                for v in a {
                    out.push_str(&format!("{pad}-\n"));
                    v.yaml(indent + 2, out);
                }
            }
        }
    }

    /// The tables it draws as: one per non-empty collection, or one for the whole value.
    fn tables(&self) -> usize {
        fn nested(t: &Tree) -> usize {
            match t {
                Tree::Object(p) if !p.is_empty() => {
                    1 + p.iter().map(|(_, v)| nested(v)).sum::<usize>()
                }
                Tree::Array(a) if !a.is_empty() => 1 + a.iter().map(nested).sum::<usize>(),
                _ => 0,
            }
        }
        nested(self).max(1)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn generated_data_lowers_and_draws(tree in data_tree(), yaml in any::<bool>()) {
        let src = if yaml {
            let mut body = String::new();
            tree.yaml(0, &mut body);
            format!("@startyaml\n{body}@endyaml\n")
        } else {
            format!("@startjson\n{}\n@endjson\n", tree.json())
        };
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        let (diagram, diagnostics) = parse.lower();
        prop_assert!(diagnostics.is_empty(), "{:?}\n{}", diagnostics, src);
        let Diagram::Graph(g) = &diagram else {
            return Err(TestCaseError::fail("not a graph"));
        };
        prop_assert_eq!(g.nodes.len(), tree.tables(), "{}", src);
        check(&diagram)?;
    }

    #[test]
    fn generated_gantts_lower_and_draw(
        dated in any::<bool>(),
        stmts in prop::collection::vec(gantt_statement(), 0..10),
    ) {
        let start = if dated { "Project starts 2026-01-05\n" } else { "" };
        let tasks = "[A] lasts 1 day\n[B] lasts 2 days\n[C] lasts 1 day\n[D] lasts 1 day";
        let src = format!("@startgantt\n{start}{tasks}\n{}\n@endgantt\n", stmts.join("\n"));
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        let (diagram, diagnostics) = parse.lower();
        // Tasks may refer to each other in a cycle, or end before they start, which are
        // reported; nothing else is.
        let others: Vec<_> = diagnostics
            .iter()
            .filter(|d| {
                !d.message.contains("depends on itself") && !d.message.contains("ends before")
            })
            .collect();
        prop_assert!(others.is_empty(), "{:?}\n{}", others, src);
        check(&diagram)?;
    }

    #[test]
    fn generated_trees_lower_and_draw(
        wbs in any::<bool>(),
        // Each line is at most one deeper than the one before, so every line has a parent.
        lines in prop::collection::vec(tree_line(), 0..10),
    ) {
        let mut depth = 1;
        let mut body = vec!["* root".to_owned()];
        for line in lines {
            let stars = line.chars().take_while(|c| matches!(c, '*' | '+' | '-')).count();
            let cut = stars.min(depth + 1);
            depth = cut;
            let c = &line[..1];
            body.push(format!("{}{}", c.repeat(cut), &line[stars..]));
        }
        let word = if wbs { "wbs" } else { "mindmap" };
        let src = format!("@start{word}\n{}\n@end{word}\n", body.join("\n"));
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        let (diagram, diagnostics) = parse.lower();
        // Mindmaps warn that colors are not drawn; nothing else is reported.
        let others: Vec<_> = diagnostics
            .iter()
            .filter(|d| !d.message.starts_with("node colors are not drawn"))
            .collect();
        prop_assert!(others.is_empty(), "{:?}\n{}", others, src);
        check(&diagram)?;
    }

    #[test]
    fn generated_diagrams_lower_and_draw(src in document()) {
        // The statements are well formed; how they combine (an activation never closed, a
        // creation after a message) may still be a lowering error.
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        prop_assert!(parse.diagnostics().is_empty(), "{:?}\n{}", parse.diagnostics(), src);
        check(&parse.lower().0)?;
    }

    #[test]
    fn generated_activities_lower_and_draw(src in activity()) {
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.kind(), plantuml::Kind::Activity);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        let (diagram, diagnostics) = parse.lower();
        prop_assert!(diagnostics.is_empty(), "{:?}\n{}", diagnostics, src);
        check(&diagram)?;
    }

    #[test]
    fn generated_classes_lower_and_draw(
        stmts in prop::collection::vec(class_statement(), 0..8),
    ) {
        let src = format!("@startuml\nclass Anchor\n{}\n@enduml\n", stmts.join("\n"));
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.kind(), plantuml::Kind::Class);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        let (diagram, diagnostics) = parse.lower();
        prop_assert!(diagnostics.is_empty(), "{:?}\n{}", diagnostics, src);
        check(&diagram)?;
    }

    #[test]
    fn generated_states_lower_and_draw(
        stmts in prop::collection::vec(state_statement(), 0..8),
    ) {
        let src = format!("@startuml\nstate Anchor\n{}\n@enduml\n", stmts.join("\n"));
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.kind(), plantuml::Kind::State);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        let (diagram, diagnostics) = parse.lower();
        // Transitions may cross concurrent regions, which is a warning; nothing else is.
        let others: Vec<_> = diagnostics
            .iter()
            .filter(|d| !d.message.starts_with("transitions between concurrent regions"))
            .collect();
        prop_assert!(others.is_empty(), "{:?}\n{}", others, src);
        check(&diagram)?;
    }

    #[test]
    fn generated_descriptions_lower_and_draw(
        stmts in prop::collection::vec(description_statement(), 0..8),
    ) {
        let src = format!("@startuml\n[Anchor]\n{}\n@enduml\n", stmts.join("\n"));
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.kind(), plantuml::Kind::Description);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        let (diagram, diagnostics) = parse.lower();
        prop_assert!(diagnostics.is_empty(), "{:?}\n{}", diagnostics, src);
        check(&diagram)?;
    }

    #[test]
    fn round_trips_arbitrary_text(src in any::<String>()) {
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        let (diagram, diagnostics) = parse.lower();
        for d in &diagnostics {
            prop_assert!(d.range.end() <= TextSize::of(src.as_str()));
        }
        check(&diagram)?;
    }

    #[test]
    fn round_trips_puml_like_text(src in puml_ish()) {
        let parse = plantuml::parse(&src);
        prop_assert_eq!(parse.syntax().to_string(), src.clone());
        let (seq, diagnostics) = parse.lower();
        for d in &diagnostics {
            prop_assert!(d.range.end() <= TextSize::of(src.as_str()));
        }
        check(&seq)?;
    }
}
