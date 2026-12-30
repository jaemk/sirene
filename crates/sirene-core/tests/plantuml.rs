//! PlantUML sequence diagrams (PSEQ-*): the fixture corpus with its diagnostics and drawings
//! (LANGS-6), and the sequence model each statement builds.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use sirene_core::Severity;
use sirene_core::ascii::{self, Charset, Options};
use sirene_core::diagram::{self, Diagram, Kind, Lang, Lowered};
use sirene_core::flowchart::{Arrow, Flowchart, Shape, Stroke, Style};
use sirene_core::plantuml;
use sirene_core::scene::{Approx, Color, Element, Owner, Primitive, Pt, Scene, Segment, Theme};
use sirene_core::sequence::{BlockKind, Event, Head, LineStyle, ParticipantKind, Sequence};

fn fixtures(dir: &str) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plantuml");
    let mut out: Vec<(String, String)> = fs::read_dir(root.join(dir))
        .expect("fixture dir exists")
        .map(|e| e.expect("readable entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "puml"))
        .map(|p| {
            let name = p
                .file_stem()
                .expect("file name")
                .to_string_lossy()
                .into_owned();
            (name, fs::read_to_string(&p).expect("readable fixture"))
        })
        .collect();
    out.sort();
    out
}

fn diagnostics(src: &str, lowered: &Lowered) -> String {
    let mut out = String::new();
    for d in &lowered.diagnostics {
        let (line, col) = d.line_col(src);
        let severity = d.severity;
        writeln!(out, "{line}:{col}: {severity}: {}", d.message).unwrap();
    }
    out
}

/// Whether the fixture has a formula, whose drawing and diagnostics are those of a build with
/// the `math` feature (`tests/plantuml_math.rs` holds the other build's).
fn needs_math(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    !cfg!(feature = "math")
        && ["latex>", "math>", "@startlatex", "@startmath"]
            .iter()
            .any(|t| lower.contains(t))
}

/// Each fixture's diagnostics and drawing; the tree always holds the source exactly.
#[test]
fn snapshots() {
    for dir in ["valid", "errors"] {
        for (name, src) in fixtures(dir) {
            assert_eq!(plantuml::parse(&src).syntax().to_string(), src, "{name}");
            if needs_math(&src) {
                continue;
            }
            assert_eq!(Kind::of(&src), Kind::PlantUml, "{name}");
            let lowered = diagram::lower(&src);
            if dir == "valid" {
                assert!(
                    lowered.diagnostics.is_empty(),
                    "{name}: {:?}",
                    lowered.diagnostics
                );
            } else {
                assert!(!lowered.diagnostics.is_empty(), "{name}");
            }
            let mut out = diagnostics(&src, &lowered);
            out.push('\n');
            out.push_str(
                &lowered
                    .diagram
                    .ascii(&Options::new(Charset::Unicode))
                    .unwrap(),
            );
            insta::assert_snapshot!(format!("{dir}__{name}"), out, &src);
            for theme in [Theme::LIGHT, Theme::DARK] {
                let s = lowered.diagram.scene(&Approx, &theme).unwrap();
                assert!(!s.elements.is_empty(), "{name}");
            }
        }
    }
}

#[test]
fn ascii_charset_snapshots() {
    for (name, src) in fixtures("valid") {
        if needs_math(&src) {
            continue;
        }
        let out = diagram::lower(&src)
            .diagram
            .ascii(&Options::new(Charset::Ascii))
            .unwrap();
        insta::assert_snapshot!(format!("ascii__{name}"), out, &src);
    }
}

fn diags(src: &str) -> Vec<(Severity, String)> {
    diagram::lower(src)
        .diagnostics
        .iter()
        .map(|d| (d.severity, d.message.clone()))
        .collect()
}

fn lowered(src: &str) -> (Sequence, Vec<(Severity, String)>) {
    let lowered = diagram::lower(src);
    let d = lowered
        .diagnostics
        .iter()
        .map(|d| (d.severity, d.message.clone()))
        .collect();
    match lowered.diagram {
        Diagram::Sequence(s) => (s, d),
        other => panic!("not a sequence diagram: {other:?}"),
    }
}

/// A compact view of the events: messages as `from>to:text` with `~` for a dotted line and
/// `*` for an activation, and the other events by name.
fn events(s: &Sequence) -> Vec<String> {
    let id = |p: usize| s.participants[p].id.clone();
    s.events
        .iter()
        .map(|e| match e {
            Event::Message(m) => {
                format!(
                    "{}{}{}:{}",
                    id(m.from),
                    if m.arrow.line == LineStyle::Dotted {
                        "~>"
                    } else {
                        ">"
                    },
                    id(m.to),
                    m.text.join(" ")
                ) + if m.activate { " *" } else { "" }
                    + if m.deactivate { " -" } else { "" }
            }
            Event::Activate(p, _) => format!("activate {}", id(*p)),
            Event::Deactivate(p) => format!("deactivate {}", id(*p)),
            Event::Create(p) => format!("create {}", id(*p)),
            Event::Destroy(p) => format!("destroy {}", id(*p)),
            Event::Start(b) => format!("{} {}", b.kind.keyword(), b.label),
            Event::Divider(d) => format!("divider {}", d.label),
            Event::End => "end".to_owned(),
            Event::Separator(t) => format!("separator {t}"),
            Event::Delay(t) => format!("delay {}", t.as_deref().unwrap_or("")),
            Event::Space(n) => format!("space {n:?}"),
            other => format!("{other:?}"),
        })
        .collect()
}

fn ids(s: &Sequence) -> Vec<&str> {
    s.participants.iter().map(|p| p.id.as_str()).collect()
}

/// PSEQ-1: text before `@startuml` and a second document are ignored; a missing `@enduml` is a
/// warning; other `@start` kinds and other diagram kinds are errors.
#[test]
fn documents() {
    let (s, d) = lowered("preamble\n@startuml name\nA -> B\n@enduml\n@startuml\nC -> D\n@enduml\n");
    assert_eq!(ids(&s), ["A", "B"]);
    assert_eq!(
        d,
        [(
            Severity::Warning,
            "only the first diagram in a file is drawn".to_owned()
        )]
    );
    let (s, d) = lowered("@startuml\nA -> B\n");
    assert_eq!(s.messages().count(), 1);
    assert_eq!(
        d,
        [(
            Severity::Warning,
            "missing `@enduml`; the diagram runs to the end of the file".to_owned()
        )]
    );
    let d = diags("@startsdl\n@endsdl\n");
    assert_eq!(d[0].0, Severity::Error);
    assert!(d[0].1.contains("`@startsdl`"), "{d:?}");
    // Every kind detected inside `@startuml` is drawn, timing diagrams among them.
    assert!(diags("@startuml\nrobust W\n@enduml\n").is_empty());
    // Keywords match in any case; comments are skipped.
    let (s, d) = lowered("@startuml\n' c\nACTOR A\n/' x\ny '/\nA -> A : self\n@enduml\n");
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(s.participants[0].kind, ParticipantKind::Actor);
}

/// PSEQ-2: kinds, aliases in both orders, implicit participants, and `order`.
#[test]
fn participants() {
    let (s, d) = lowered(
        "@startuml\nqueue Q order 20\nparticipant \"Long name\" as L\nparticipant M as \"Other\"\n\
         collections C order 10\nL -> N\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    // Unordered participants follow the ordered one declared before them.
    assert_eq!(ids(&s), ["C", "N", "Q", "L", "M"]);
    assert_eq!(s.participants[0].kind, ParticipantKind::Collections);
    assert_eq!(s.participants[1].kind, ParticipantKind::Participant);
    assert_eq!(s.participants[2].kind, ParticipantKind::Queue);
    assert_eq!(s.participants[3].label, ["Long name"]);
    assert_eq!(s.participants[4].label, ["Other"]);
}

/// PSEQ-3: arrow lines and heads, reversed and two-headed arrows, and the edges.
#[test]
fn messages() {
    let (s, d) = lowered(
        "@startuml\nA -> B : a\nA --> B : b\nA ->> B : c\nA ->x B : d\nA <- B : e\n\
         A <-> B : f\n[-> A : g\nA ->] : h\n?-> B : i\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(ids(&s), ["[", "A", "B", "]"]);
    assert_eq!(s.participants[0].kind, ParticipantKind::Hidden);
    assert_eq!(s.participants[3].kind, ParticipantKind::Hidden);
    assert_eq!(
        events(&s),
        [
            "A>B:a", "A~>B:b", "A>B:c", "A>B:d", "B>A:e", "A>B:f", "[>A:g", "A>]:h", "[>B:i",
        ]
    );
    let arrows: Vec<(Head, bool)> = s.messages().map(|m| (m.arrow.head, m.arrow.both)).collect();
    assert_eq!(arrows[0], (Head::Filled, false));
    assert_eq!(arrows[2], (Head::Open, false));
    assert_eq!(arrows[3], (Head::Cross, false));
    assert_eq!(arrows[5], (Head::Filled, true));
}

/// PSEQ-3: activation modifiers, `return`, explicit activations, creation and destruction.
#[test]
fn activations() {
    let (s, d) = lowered(
        "@startuml\nA -> B ++ : call\nB -> C ++ : inner\nreturn r1\nreturn r2\n\
         create D\nA -> D : new\nA -> D !! : bye\nA -> E ** : make\nactivate E\ndeactivate E\n\
         destroy E\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(
        events(&s),
        [
            "A>B:call *",
            "B>C:inner *",
            "C~>B:r1 -",
            "B~>A:r2 -",
            "create D",
            "A>D:new",
            "destroy D",
            "A>D:bye",
            "create E",
            "A>E:make",
            "activate E",
            "deactivate E",
            "destroy E",
        ]
    );
}

/// PSEQ-3: `autonumber` with a start and step, stopped and resumed.
#[test]
fn autonumber() {
    let (s, d) = lowered(
        "@startuml\nautonumber 10 5\nA -> B\nA -> B\nautonumber stop\nA -> B\n\
         autonumber resume\nA -> B\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    let numbers: Vec<Option<u32>> = s
        .messages()
        .map(|m| m.number.map(|n| (n.0 / 100) as u32))
        .collect();
    assert_eq!(numbers, [Some(10), Some(15), None, Some(20)]);
}

/// PSEQ-4: frames, `group` labels, separators, delays, spaces, and refs.
#[test]
fn frames() {
    let (s, d) = lowered(
        "@startuml\nA -> B\nalt one\nA -> B\nelse two\nend\ngroup retry [3 times]\nend\n\
         == sep ==\n...\n... later ...\n|||\n||45||\nref over A, B : r\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(
        events(&s),
        [
            "A>B:",
            "alt one",
            "A>B:",
            "divider two",
            "end",
            "group retry [3 times]",
            "end",
            "separator sep",
            "delay ",
            "delay later",
            "space None",
            "space Some(45)",
            "Ref { participants: [0, 1], text: [\"r\"] }",
        ]
    );
    assert_eq!(
        BlockKind::Group.tab("retry [3 times]"),
        ("retry".to_owned(), "[3 times]".to_owned())
    );
}

/// PSEQ-4: note placements, including beside the previous message and across.
#[test]
fn notes() {
    let (s, d) = lowered(
        "@startuml\nA -> B : m\nnote left : l\nnote right : r\nnote over A, B\n  x\n  y\n\
         end note\nnote across : all\nhide footbox\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    assert!(s.hide_footbox);
    let notes: Vec<String> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Note(n) => Some(format!(
                "{:?} {:?} {}",
                n.side,
                n.participants,
                n.text.join("|")
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        notes,
        [
            "Left [0] l",
            "Right [1] r",
            "Over [0, 1] x|y",
            "Over [0, 1] all"
        ]
    );
}

/// PSEQ-6: what is not drawn is a warning, files from elsewhere and unknown lines are errors.
#[test]
fn errors() {
    let (s, d) = lowered(
        "@startuml\n!include x.puml\n!include_many y.puml\n!include_once z.puml\n!define X\n\
         !$a = 1\n!theme plain\nskinparam a b\nparticipant A #nope\n\
         A -[#blue,wavy]> B\nA ->o B\nreturn x\nnewpage\nhello there\n@enduml\n",
    );
    let messages: Vec<&str> = d.iter().map(|(_, m)| m.as_str()).collect();
    assert_eq!(
        messages,
        [
            "`!include` reads a file, and this diagram is in no directory to read it from",
            "`!include_many` reads a file, and this diagram is in no directory to read it from",
            "`!include_once` reads a file, and this diagram is in no directory to read it from",
            "`a` is not drawn; ignoring it",
            "unknown color `#nope`; drawing the default",
            "the arrow style `wavy` is not drawn; ignoring it",
            "`return` needs a participant activated by a message",
            "`newpage` is not drawn yet; ignoring it",
            "expected a message such as `A -> B : text`, or a statement such as `participant`, \
             `note`, or `alt`",
        ],
        "{d:?}"
    );
    assert_eq!(s.messages().count(), 2);
}

/// PSEQ-2 to PSEQ-4: colors of participants, arrows, bars, notes, and frames, and stereotypes.
#[test]
fn sequence_colors() {
    let src = "@startuml\nparticipant A <<svc>> #red\nactor B\nA -[#blue,bold]> B ++ #green : x\n\
        note right #yellow : n\nalt#gold #aqua yes\nA -[#lime,dashed]> B\nelse #pink no\n\
        activate A #navy\nend\ndeactivate A\nreturn\n@enduml\n";
    let (s, d) = lowered(src);
    assert_eq!(d, []);
    assert_eq!(s.participants[0].label, ["«svc»", "A"]);
    let rgb = |c: u32| Some(Color::rgb(c));
    assert_eq!(s.participants[0].color, rgb(0xff0000));
    let m: Vec<_> = s.messages().collect();
    assert_eq!((m[0].color, m[0].bold), (rgb(0x0000ff), true));
    assert_eq!(
        (m[1].color, m[1].arrow.line),
        (rgb(0x00ff00), LineStyle::Dotted)
    );
    let mut found = vec![m[0].bar];
    for e in &s.events {
        match e {
            Event::Note(n) => found.push(n.color),
            Event::Start(b) => found.extend([b.tab, b.fill]),
            Event::Divider(d) => found.push(d.fill),
            Event::Activate(_, c) => found.push(*c),
            _ => {}
        }
    }
    let want = [0x008000, 0xffff00, 0xffd700, 0x00ffff, 0xffc0cb, 0x000080];
    assert_eq!(found, want.map(rgb));
    // A label over a fill is drawn in a color that reads there.
    let scene = diagram::lower("@startuml\nparticipant A #ffffcc\nA -> A\n@enduml\n")
        .diagram
        .scene(&Approx, &Theme::DARK)
        .unwrap();
    let color = scene.elements.iter().find_map(|e| match &e.primitive {
        Primitive::Text { text, color, .. } if text == "A" => Some(*color),
        _ => None,
    });
    assert_eq!(color, Some(Theme::LIGHT.text));
}

/// PSEQ-3: `&` puts a message or note beside the one before it.
#[test]
fn parallel_messages() {
    let (s, d) = lowered(
        "@startuml\nA -> B : one\n& C -> D : two\n& note right of D : n\nA -> D : three\n@enduml\n",
    );
    assert_eq!(d, []);
    assert_eq!(
        s.messages().map(|m| m.parallel).collect::<Vec<_>>(),
        [false, true, false]
    );
    let out = ascii::sequence(&s, &Options::UNICODE);
    let line = out.lines().find(|l| l.contains("one")).unwrap();
    assert!(line.contains("two"), "{out}");
    let (_, d) = lowered("@startuml\nA -> B\n& loop x\nC -> D\nend\n@enduml\n");
    assert_eq!(d, []);
}

/// PSALT-1, PSALT-2: a Salt document is a wireframe, drawn as a scene and as text.
#[test]
fn salt_wireframes() {
    let src = "@startsalt\n{#\nLogin | \"user\"\n[X] Keep | [ OK ]\n}\n@endsalt\n";
    let lowered = diagram::lower(src);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    assert!(matches!(lowered.diagram, Diagram::Wireframe(_)));
    let text = lowered.ascii(&Options::new(Charset::Ascii)).unwrap();
    assert!(text.contains("| Login    | |user    | |"), "{text}");
    assert!(text.contains("[ OK ]"), "{text}");
    lowered.scene(&Approx, &Theme::LIGHT).unwrap();
    let d = diags("@startsalt\n{T\n+ a\n}\n@endsalt\n");
    assert!(d.is_empty(), "{d:?}");
    let d = diags("@startsalt\n{T\n+ a\n@endsalt\n");
    assert_eq!(d.len(), 1, "{d:?}");
    let tree = diagram::lower("@startsalt\n{T\n+ a\n++ b\n}\n@endsalt\n");
    let text = tree.ascii(&Options::ASCII).unwrap();
    assert_eq!(text, "+- a\n   +- b\n");
}

/// PSALT-1: comments and preprocessor lines are not cells, a stray `}` warns, and a missing end
/// names the document's own `@end` word.
#[test]
fn salt_body_lines_and_ends() {
    let src = "@startsalt\n' a comment\n!define X 1\n{#\nA | B\n}\n@endsalt\n";
    let lowered = diagram::lower(src);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let text = lowered.ascii(&Options::ASCII).unwrap();
    assert!(
        !text.contains("comment") && !text.contains("define"),
        "{text}"
    );
    let d = diags("@startsalt\nA | B\n}\n@endsalt\n");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].0, Severity::Warning);
    let d = diags("@startsalt\n{\nA\n}\n");
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].1.contains("@endsalt"), "{d:?}");
}

/// PWIRE-1: a board is columns of cards; a card nests under the latest card of a smaller depth,
/// and a later sibling opens a new sub-column.
#[test]
fn board_columns_and_cards() {
    let src = "@startboard\nTodo\n+ a\n++ b\n+ c\nDone\n+ d\n@endboard\n";
    let lowered = diagram::lower(src);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let Diagram::Wireframe(w) = &lowered.diagram else {
        panic!("expected a wireframe");
    };
    let rows: Vec<Vec<String>> = w
        .root
        .rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| match c {
                    sirene_core::salt::Widget::Text(t) => t.clone(),
                    _ => String::new(),
                })
                .collect()
        })
        .collect();
    assert_eq!(
        rows,
        [["Todo", "", "Done"], ["a", "c", "d"], ["b", "", ""],]
    );
    lowered.scene(&Approx, &Theme::LIGHT).unwrap();
    let d = diags("@startboard\n+ a\n@endboard\n");
    assert_eq!(d.len(), 1, "{d:?}");
    let deep = format!("@startboard\nT\n{} x\n@endboard\n", "+".repeat(33));
    assert_eq!(diags(&deep).len(), 1);
    assert_eq!(d[0].0, Severity::Error);
}

/// PWIRE-2: components are placed by the cursor, and spots and links resolve against them.
#[test]
fn wire_components_and_links() {
    let src = "@startwire\n* A\n* B [50x40] #red\n * C\n-\n* D\ngoto(300, 20)\nprint(\"hi\")\nspot A(50%, 10)\nA -> D : go\nA -- B\n@endwire\n";
    let lowered = diagram::lower(src);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let Diagram::Wire(w) = &lowered.diagram else {
        panic!("expected a wire diagram");
    };
    let at = |n: &str| {
        let b = w.boxes.iter().find(|b| b.name == n).unwrap();
        (b.x, b.y, b.w, b.h)
    };
    assert_eq!(at("A"), (10.0, 20.0, 100.0, 100.0));
    assert_eq!(at("B"), (10.0, 140.0, 50.0, 40.0));
    // C sits inside B, from B's own cursor.
    assert_eq!(at("C"), (20.0, 160.0, 100.0, 100.0));
    assert_eq!(w.spots.len(), 1);
    assert_eq!((w.spots[0].x, w.spots[0].y), (60.0, 30.0));
    assert_eq!(w.links.len(), 2);
    assert!(!w.links[0].vertical && w.links[0].arrows == (false, true));
    assert!(w.links[1].vertical);
    assert_eq!(w.texts[0].text, "hi");
    lowered.scene(&Approx, &Theme::LIGHT).unwrap();
    let text = lowered.ascii(&Options::ASCII).unwrap();
    assert!(text.contains("|A "), "{text}");
    let d = diags("@startwire\n* A\n* A\n  * X\nB -> A\ngoto(-1, 0)\n* N [NaNx5]\n@endwire\n");
    assert_eq!(d.len(), 5, "{d:?}");
    // A link to a component left of or above its source is a warning and not drawn.
    let d = diags("@startwire\n* A\n-\n* B\nB -> A\nA -- A\n@endwire\n");
    assert_eq!(d.len(), 2, "{d:?}");
    assert!(d.iter().all(|(s, _)| *s == Severity::Warning), "{d:?}");
    // Offsets that add up through nested components stay within the drawing's extent.
    let deep: String = (0..30)
        .map(|level| {
            let indent = "\t".repeat(level);
            format!("{indent}goto(20000, 20000)\n{indent}* c{level}\n{indent}print(\"x\")\n")
        })
        .collect();
    let lowered = diagram::lower(&format!("@startwire\n{deep}@endwire\n"));
    let Diagram::Wire(w) = &lowered.diagram else {
        panic!("expected a wire diagram");
    };
    assert!(w.width <= 30_000.0 && w.height <= 30_000.0);
    assert!(
        w.boxes
            .iter()
            .all(|b| b.x + b.w <= 30_000.0 && b.y + b.h <= 30_000.0)
    );
    assert!(w.texts.iter().all(|t| t.x <= 30_000.0 && t.y <= 30_000.0));
    assert!(lowered.ascii(&Options::ASCII).unwrap().len() < 4_000_000);
}

/// PCREO-1: a creole document is its text, drawn as a block of Creole lines.
#[test]
fn creole_documents() {
    let src = "@startcreole\n\n= Title\nSome **bold** and //italic// text.\n\n* one\n** two\n----\n|= a |= b |\n| 1 | 2 |\n\n@endcreole\n";
    let lowered = diagram::lower(src);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let Diagram::Decorated(d) = &lowered.diagram else {
        panic!("{:?}", lowered.diagram)
    };
    let header = d.decor.header.as_ref().unwrap();
    assert_eq!(header.lines.first().map(String::as_str), Some("= Title"));
    assert_eq!(header.lines.last().map(String::as_str), Some("| 1 | 2 |"));
    let text = lowered.ascii(&Options::UNICODE).unwrap();
    assert!(text.contains("Some bold and italic text."), "{text}");
    assert!(text.starts_with("Title\n"), "{text}");
    assert!(text.contains("one"), "{text}");
    let scene = lowered.scene(&Approx, &Theme::LIGHT).unwrap();
    assert!(scene.width > 50.0 && scene.height > 50.0);
    // An empty document draws nothing and reports nothing.
    assert!(diags("@startcreole\n@endcreole\n").is_empty());
}

/// PDITAA-1, PDITAA-3: a ditaa document is a drawing, drawn as a scene and as text.
#[test]
fn ditaa_drawings() {
    let src = "@startditaa scale=1.5\n+------+    +----+\n| Hi   |--->| Yo |\n+------+    +----+\n@endditaa\n";
    let lowered = diagram::lower(src);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let Diagram::Ditaa(d) = &lowered.diagram else {
        panic!("{:?}", lowered.diagram)
    };
    assert_eq!(d.boxes.len(), 2);
    assert_eq!(d.scale, 1.5);
    let text = lowered.ascii(&Options::UNICODE).unwrap();
    assert!(text.contains("| Hi   |--->| Yo |"), "{text}");
    lowered.scene(&Approx, &Theme::LIGHT).unwrap();
    let d = diags("@startditaa --bogus\n+--+\n|  |\n+--+\n@endditaa\n");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].0, Severity::Warning);
}

/// PSEQ-7: the `@start` line, extensions, Markdown names, and `--lang` choose PlantUML.
#[test]
fn choosing() {
    assert!(plantuml::is_plantuml("\u{feff}\n  @startuml\n"));
    assert!(!plantuml::is_plantuml("sequenceDiagram\n"));
    assert_eq!(Kind::of("@startuml\nA -> B\n@enduml\n"), Kind::PlantUml);
    for ext in ["a.puml", "a.plantuml", "a.pu", "a.iuml"] {
        assert_eq!(Lang::of_path(Path::new(ext)), Some(Lang::PlantUml), "{ext}");
    }
    assert_eq!(Lang::of_info("plantuml"), Some(Lang::PlantUml));
    assert_eq!(Lang::of_info("puml"), Some(Lang::PlantUml));
    let lowered = diagram::lower_as("A -> B\n", Some(Lang::PlantUml));
    assert!(matches!(lowered.diagram, Diagram::Sequence(_)));
}

fn graph(src: &str) -> (Flowchart, Vec<(Severity, String)>) {
    let lowered = diagram::lower(src);
    let d = diags(src);
    match lowered.diagram {
        Diagram::Graph(g) => (g, d),
        other => panic!("not a graph: {other:?}"),
    }
}

/// Edges as `from>to:label` with node labels for ids.
fn flow(g: &Flowchart) -> Vec<String> {
    let name = |id: &str| g.node(id).map_or(id.to_owned(), |n| n.label.text.clone());
    g.edges
        .iter()
        .map(|e| {
            let label = e
                .label
                .as_ref()
                .map_or(String::new(), |l| format!(":{}", l.text));
            format!("{}>{}{label}", name(&e.from), name(&e.to))
        })
        .collect()
}

/// PACT-2..6: actions, decisions, loops, and arrows lower to a flowchart.
#[test]
fn activities() {
    let (g, d) = graph(
        "@startuml\nstart\n:a;\nif (c?) then (yes)\n:b;\nelse (no)\n:x;\nendif\n\
         while (w?) is (more)\n:l;\nendwhile (done)\n-[#red,dashed]-> go;\n:z>\nstop\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(
        flow(&g),
        [
            ">a",
            "a>c?",
            "c?>b:yes",
            "c?>x:no",
            "b>w?",
            "x>w?",
            "w?>l:more",
            "l>w?",
            "w?>z:done\ngo",
            "z>",
        ]
    );
    let shape = |label: &str| {
        g.nodes
            .iter()
            .find(|n| n.label.text == label)
            .map(|n| n.shape)
    };
    assert_eq!(shape("a"), Some(Shape::Rounded));
    assert_eq!(shape("c?"), Some(Shape::Diamond));
    assert_eq!(shape("z"), Some(Shape::LeanRight));
    let last = g
        .edges
        .iter()
        .find(|e| g.node(&e.to).is_some_and(|n| n.label.text == "z"));
    assert_eq!(last.map(|e| e.stroke), Some(Stroke::Dotted));
}

/// PACT-7, PACT-9: lanes and partitions become subgraphs; misuse is reported.
#[test]
fn activity_lanes_and_errors() {
    let (g, d) = graph("@startuml\n|A|\nstart\n|B|\npartition P {\n:x;\n}\nstop\n@enduml\n");
    assert!(d.is_empty(), "{d:?}");
    assert!(g.lanes);
    let titles: Vec<&str> = g.subgraphs.iter().map(|s| s.title.text.as_str()).collect();
    assert!(
        titles.contains(&"A") && titles.contains(&"B") && titles.contains(&"P"),
        "{titles:?}"
    );
    let (_, d) = graph("@startuml\nstart\nendif\nwhile (x)\n:a;\n@enduml\n");
    assert_eq!(d.len(), 2, "{d:?}");
    assert!(d.iter().all(|(s, _)| *s == Severity::Error), "{d:?}");
}

/// PSEQ-3: a sender named like a participant keyword is a message, not a declaration.
#[test]
fn keyword_named_senders() {
    let (s, d) =
        lowered("@startuml\nDatabase --> Server : rows\nQueue -> Server : event\n@enduml\n");
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(ids(&s), ["Database", "Server", "Queue"]);
    assert_eq!(events(&s), ["Database~>Server:rows", "Queue>Server:event"]);
    for name in ["Note", "hnote", "RNOTE"] {
        let (s, d) = lowered(&format!(
            "@startuml\n{name} -> B : one\n{name} --> B\n& {name}->B : two\n{name} <- B : three\n\
             note left : a -> b\nnote over {name}\nx -> y\nend note\n@enduml\n"
        ));
        assert!(d.is_empty(), "{name}: {d:?}");
        assert_eq!(ids(&s), [name, "B"]);
        let is_note = |e: &&Event| matches!(e, Event::Note(_));
        assert_eq!(s.events.iter().filter(is_note).count(), 2, "{name}");
        assert_eq!(s.events.len(), 6, "{name}");
    }
}

/// PUML-3: quoted text with parentheses in a message does not make a use case diagram.
#[test]
fn quoted_parentheses_stay_sequence() {
    let (s, d) = lowered("@startuml\n\"Web Browser (Chrome)\" -> Server : GET /\n@enduml\n");
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(s.participants[0].id, "Web Browser (Chrome)");
}

/// PSEQ-4: `hnote` and `rnote` blocks close with their own `end` words.
#[test]
fn note_kind_closers() {
    let (s, d) = lowered(
        "@startuml\nA -> B\nhnote over A\none\nend hnote\nrnote over B\ntwo\nendrnote\n\
         note over A\nthree\nend note\nhnote over B\nfour\nendhnote\nrnote over A\nfive\nend rnote\n\
         @enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    let notes = s
        .events
        .iter()
        .filter(|e| matches!(e, Event::Note(_)))
        .count();
    assert_eq!(notes, 5);
}

/// PSEQ-4: leading `#color` words on a frame or `else` label are a warning, not label text.
#[test]
fn frame_colors_are_not_labels() {
    let (s, d) = lowered(
        "@startuml\nalt#Gold #LightBlue Successful case\nA -> B\nelse #Pink Failure\nA -> C\nend\n@enduml\n",
    );
    assert_eq!(
        events(&s)[0..4],
        ["alt Successful case", "A>B:", "divider Failure", "A>C:"]
    );
    assert_eq!(d, []);
    // A `#` that is not a color stays text.
    let (s, d) = lowered("@startuml\nloop #1 attempt\nA -> B\nend\n@enduml\n");
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(events(&s)[0], "loop #1 attempt");
}

/// PSEQ-3: `autoactivate on` activates each message's target, and `return` closes it.
#[test]
fn autoactivate() {
    let (s, d) = lowered(
        "@startuml\nautoactivate on\nAlice -> Bob : hello\nBob -> Carol : ask\nreturn answer\nreturn ok\n\
         autoactivate off\nAlice -> Bob : plain\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(
        events(&s),
        [
            "Alice>Bob:hello *",
            "Bob>Carol:ask *",
            "Carol~>Bob:answer -",
            "Bob~>Alice:ok -",
            "Alice>Bob:plain",
        ]
    );
    let d = diags("@startuml\nautoactivate maybe\nA -> B\n@enduml\n");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].0, Severity::Error);
}

/// PDSC-4: a container with no name is a cluster with an empty title.
#[test]
fn unnamed_containers() {
    let (g, d) =
        graph("@startuml\ncloud {\n[A]\n}\nnode #red {\n[B]\npackage {\n[C]\n}\n}\n@enduml\n");
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(g.subgraphs.len(), 3);
    assert!(g.subgraphs.iter().all(|s| s.title.text.is_empty()));
    let ids: Vec<&str> = g.subgraphs.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids.len(), 3);
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
    assert_eq!(g.subgraphs[0].members, ["A"]);
    assert_eq!(g.subgraphs[1].members[0], "B");
    assert_eq!(g.subgraphs[1].members[1], g.subgraphs[2].id);
    assert_eq!(g.subgraphs[1].styles.len(), 1);
}

/// PDSC-5: a lollipop `()` end names no element and is a circle.
#[test]
fn lollipop_link_ends() {
    let (g, d) = graph("@startuml\nclass Bar\nBar --() IFace\nIFace2 ()-- Bar\n@enduml\n");
    assert!(
        g.nodes
            .iter()
            .all(|n| !n.id.contains(')') && !n.id.contains('(')),
        "{:?}",
        g.nodes.iter().map(|n| &n.id).collect::<Vec<_>>()
    );
    assert!(g.node("IFace").is_some() && g.node("IFace2").is_some());
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(g.edges[0].end, Some(Arrow::HollowCircle));
    assert_eq!(g.edges[1].start, Some(Arrow::HollowCircle));
}

/// PACT-4: the `is` label names the yes branch of `if` and `elseif`.
#[test]
fn if_is_labels() {
    let (g, d) = graph(
        "@startuml\nstart\nif (color?) is (red) then\n:a;\nelseif (more?) is (blue) then\n:b;\n\
         else (other)\n:c;\nendif\nstop\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    let f = flow(&g);
    assert!(f.contains(&"color?>a:red".to_owned()), "{f:?}");
    assert!(f.contains(&"more?>b:blue".to_owned()), "{f:?}");
    assert!(g.nodes.iter().any(|n| n.label.text == "color?"));
    let (g, _) = graph("@startuml\nstart\nif (c) is (red) then (yes)\n:a;\nendif\n@enduml\n");
    assert!(flow(&g).contains(&"c>a:yes".to_owned()));
}

/// PACT-7: nodes and groups before the first lane join it; groups stay boxes inside it.
#[test]
fn nodes_before_first_lane() {
    let (g, d) =
        graph("@startuml\nstart\npartition P {\n:p;\n}\n|Lane1|\n:x;\n|Lane2|\n:y;\n@enduml\n");
    assert!(d.is_empty(), "{d:?}");
    let lane = |t: &str| g.subgraphs.iter().find(|s| s.title.text == t).unwrap();
    let p = lane("P");
    let l1 = lane("Lane1");
    assert!(l1.members.contains(&p.id), "{:?}", l1.members);
    let start = g
        .nodes
        .iter()
        .find(|n| n.label.text.is_empty() || n.shape != Shape::Rounded);
    assert!(start.is_none_or(|n| g.subgraphs.iter().any(|s| s.members.contains(&n.id))));
    // Every node is in some subgraph.
    for n in &g.nodes {
        assert!(
            g.subgraphs.iter().any(|s| s.members.contains(&n.id)),
            "{} is in no lane",
            n.id
        );
    }
    // Only the lanes are top-level.
    let top: Vec<&str> = g
        .subgraphs
        .iter()
        .filter(|s| !g.subgraphs.iter().any(|o| o.members.contains(&s.id)))
        .map(|s| s.title.text.as_str())
        .collect();
    assert_eq!(top, ["Lane1", "Lane2"]);
}

/// PCLS-3: a body that opens with a separator has no empty first compartment.
#[test]
fn class_body_opening_with_separator() {
    let lowered =
        diagram::lower("@startuml\nclass A {\n.. getters ..\n+x()\n== more ==\n+y()\n}\n@enduml\n");
    let Diagram::Graph(g) = lowered.diagram else {
        panic!("not a graph");
    };
    let sections = &g.node("A").unwrap().sections;
    assert_eq!(sections.len(), 2, "{sections:?}");
    assert_eq!(sections[0][0].cells, ["getters"]);
    assert_eq!(sections[0].len(), 2);
}

fn equation(src: &str) -> (String, Vec<sirene_core::Diagnostic>) {
    let lowered = diagram::lower(src);
    assert_eq!(Kind::of(src), Kind::PlantUml);
    match lowered.diagram {
        Diagram::Equation(e) => (e.source, lowered.diagnostics),
        other => panic!("not an equation: {other:?}"),
    }
}

/// The extent of a scene's primitives: paths by their points, text by its center.
#[cfg(feature = "math")]
fn extent(scene: &sirene_core::scene::Scene) -> (f32, f32, f32, f32) {
    use sirene_core::scene::{Primitive, Segment};
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut add = |p: sirene_core::scene::Pt| {
        b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
    };
    for e in &scene.elements {
        match &e.primitive {
            // A clipped path (a radical's bar is far wider than its box) shows only its clip
            // rectangle.
            Primitive::Path { clip: Some(r), .. } => {
                add(sirene_core::scene::Pt::new(r.x, r.y));
                add(sirene_core::scene::Pt::new(r.x + r.w, r.y + r.h));
            }
            Primitive::Path { segments, .. } => {
                for s in segments {
                    match *s {
                        Segment::Move(a) | Segment::Line(a) => add(a),
                        Segment::Arc { to, .. } => add(to),
                        Segment::Cubic { c1, c2, to } => {
                            add(c1);
                            add(c2);
                            add(to);
                        }
                        _ => {}
                    }
                }
            }
            Primitive::Text { center, .. } => add(*center),
            _ => {}
        }
    }
    b
}

/// PCREO-3: `@startlatex` is one formula, drawn as paths inside the scene, and as rows of text.
#[cfg(feature = "math")]
#[test]
fn latex_formula() {
    for (name, src) in fixtures("valid")
        .into_iter()
        .filter(|(n, _)| n.starts_with("latex_") && !n.starts_with("latex_inline_"))
    {
        let (source, d) = equation(&src);
        assert!(d.is_empty(), "{name}: {d:?}");
        assert!(!source.is_empty(), "{name}");
        for theme in [Theme::LIGHT, Theme::DARK] {
            let scene = diagram::lower(&src).diagram.scene(&Approx, &theme).unwrap();
            assert!(!scene.elements.is_empty(), "{name}");
            assert!(
                scene
                    .elements
                    .iter()
                    .all(|e| matches!(e.primitive, sirene_core::scene::Primitive::Path { .. })),
                "{name}: a formula draws as paths"
            );
            let (x0, y0, x1, y1) = extent(&scene);
            assert!(
                x0 >= 0.0 && y0 >= 0.0 && x1 <= scene.width && y1 <= scene.height,
                "{name}: {:?} not in {}x{}",
                (x0, y0, x1, y1),
                scene.width,
                scene.height
            );
        }
        let ascii = diagram::lower(&src)
            .diagram
            .ascii(&Options::UNICODE)
            .unwrap();
        assert!(ascii.ends_with('\n') && ascii.trim().len() > 3, "{name}");
    }
    let (source, _) = equation("@startlatex\n\\sum_{i=0}^{n-1} (a_i + b_i^2)\n@endlatex\n");
    assert_eq!(source, "\\sum_{i=0}^{n-1} (a_i + b_i^2)");
    // Lines are trimmed and joined with a space; `'` starts no comment.
    let (source, d) = equation("@startlatex\n  a'\n\n   + b  \n@endlatex\n");
    assert_eq!(source, "a' + b");
    assert!(d.is_empty(), "{d:?}");
    // A fraction is three rows of text.
    let frac = equation("@startlatex\n\\frac{a}{b}\n@endlatex\n").0;
    let rows = diagram::lower(&format!("@startlatex\n{frac}\n@endlatex\n"))
        .diagram
        .ascii(&Options::UNICODE)
        .unwrap();
    assert_eq!(rows.lines().count(), 3, "{rows}");
}

/// LEMB-5: a formula that does not typeset is drawn as its source, with one error on the
/// offending command in the source.
#[cfg(feature = "math")]
#[test]
fn latex_error_span() {
    let src = "@startlatex\na +\n \\foo{x} + b\n@endlatex\n";
    let lowered = diagram::lower(src);
    assert_eq!(lowered.diagnostics.len(), 1, "{:?}", lowered.diagnostics);
    let d = &lowered.diagnostics[0];
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(
        &src[usize::from(d.range.start())..usize::from(d.range.end())],
        "\\foo"
    );
    assert_eq!(d.line_col(src), (3, 2));
    let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
    let [e] = &scene.elements[..] else {
        panic!("{:?}", scene.elements)
    };
    let sirene_core::scene::Primitive::Text { text, .. } = &e.primitive else {
        panic!("{e:?}")
    };
    assert_eq!(text, "a + \\foo{x} + b");
    let ascii = lowered.diagram.ascii(&Options::UNICODE).unwrap();
    assert_eq!(ascii, "a + \\foo{x} + b\n");
}

/// PCREO-3: a missing `@endlatex` is a warning that names it, and the formula still draws.
#[test]
fn latex_unclosed_and_empty() {
    let (source, d) = equation("@startlatex\nx^2\n");
    assert_eq!(source, "x^2");
    let missing: Vec<_> = d
        .iter()
        .filter(|d| d.message.starts_with("missing `@endlatex`"))
        .collect();
    assert_eq!(missing.len(), 1, "{d:?}");
    assert_eq!(missing[0].severity, Severity::Warning);
    // With math support the formula typesets, so that warning is the only one.
    #[cfg(feature = "math")]
    assert_eq!(d.len(), 1, "{d:?}");
    let (source, d) = equation("@startlatex\n@endlatex\n");
    assert_eq!(source, "");
    assert!(d.is_empty(), "{d:?}");
    let lowered = diagram::lower("@startlatex\n@endlatex\n");
    lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
    assert_eq!(lowered.diagram.ascii(&Options::UNICODE).unwrap(), "\n");
}

/// PCREO-2: `@startmath` is one AsciiMath formula, drawn as the formula its TeX translation
/// makes, in display style.
#[cfg(feature = "math")]
#[test]
fn math_formula() {
    use sirene_core::equation::Flavor;
    for (name, src) in fixtures("valid")
        .into_iter()
        .filter(|(n, _)| n.starts_with("math_") && !n.starts_with("math_inline_"))
    {
        let (source, d) = equation(&src);
        assert!(d.is_empty(), "{name}: {d:?}");
        assert!(!source.is_empty(), "{name}");
        let Diagram::Equation(e) = diagram::lower(&src).diagram else {
            panic!("{name}: not an equation");
        };
        assert_eq!(e.flavor, Flavor::AsciiMath, "{name}");
        for theme in [Theme::LIGHT, Theme::DARK] {
            let scene = diagram::lower(&src).diagram.scene(&Approx, &theme).unwrap();
            assert!(!scene.elements.is_empty(), "{name}");
            assert!(
                scene
                    .elements
                    .iter()
                    .all(|e| matches!(e.primitive, sirene_core::scene::Primitive::Path { .. })),
                "{name}: a formula draws as paths"
            );
            let (x0, y0, x1, y1) = extent(&scene);
            assert!(
                x0 >= 0.0 && y0 >= 0.0 && x1 <= scene.width && y1 <= scene.height,
                "{name}: {:?} not in {}x{}",
                (x0, y0, x1, y1),
                scene.width,
                scene.height
            );
        }
        let ascii = diagram::lower(&src)
            .diagram
            .ascii(&Options::UNICODE)
            .unwrap();
        assert!(ascii.ends_with('\n') && ascii.trim().len() > 3, "{name}");
    }
    // The body is joined as `@startlatex` is: lines trimmed, a space between.
    let (source, d) = equation("@startmath\n  x = (a+b)\n   /c  \n@endmath\n");
    assert_eq!(source, "x = (a+b) /c");
    assert!(d.is_empty(), "{d:?}");
    // The same formula in TeX and in AsciiMath has the same drawing.
    let tex = diagram::lower("@startlatex\n\\frac{a}{b}\n@endlatex\n")
        .diagram
        .scene(&Approx, &Theme::LIGHT)
        .unwrap();
    let am = diagram::lower("@startmath\na/b\n@endmath\n")
        .diagram
        .scene(&Approx, &Theme::LIGHT)
        .unwrap();
    assert_eq!(tex.elements.len(), am.elements.len());
    assert!(
        (tex.width - am.width).abs() < 20.0,
        "{} {}",
        tex.width,
        am.width
    );
    // A fraction is three rows of text.
    let rows = diagram::lower("@startmath\na/b\n@endmath\n")
        .diagram
        .ascii(&Options::UNICODE)
        .unwrap();
    assert_eq!(rows.lines().count(), 3, "{rows}");
}

/// LEMB-5: an AsciiMath formula whose TeX does not typeset is drawn as its source, with one
/// error on the AsciiMath that made it.
#[cfg(feature = "math")]
#[test]
fn math_error_span() {
    // `^` after a script is a second superscript on the same base, which TeX refuses.
    let src = "@startmath\na +\n x^1^2 + c\n@endmath\n";
    let lowered = diagram::lower(src);
    assert_eq!(lowered.diagnostics.len(), 1, "{:?}", lowered.diagnostics);
    let d = &lowered.diagnostics[0];
    assert_eq!(d.severity, Severity::Error);
    assert!(d.message.contains("Double superscript"), "{}", d.message);
    let at = &src[usize::from(d.range.start())..usize::from(d.range.end())];
    assert_eq!(at, "^", "{at:?}");
    assert_eq!(d.line_col(src), (3, 5));
    let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
    let [e] = &scene.elements[..] else {
        panic!("{:?}", scene.elements)
    };
    let sirene_core::scene::Primitive::Text { text, .. } = &e.primitive else {
        panic!("{e:?}")
    };
    assert_eq!(text, "a + x^1^2 + c");
    let ascii = lowered.diagram.ascii(&Options::UNICODE).unwrap();
    assert_eq!(ascii, "a + x^1^2 + c\n");
}

/// PCREO-2: a missing `@endmath` is a warning that names it, and the formula still draws.
#[test]
fn math_unclosed_and_empty() {
    let (source, d) = equation("@startmath\nx^2\n");
    assert_eq!(source, "x^2");
    let missing: Vec<_> = d
        .iter()
        .filter(|d| d.message.starts_with("missing `@endmath`"))
        .collect();
    assert_eq!(missing.len(), 1, "{d:?}");
    assert_eq!(missing[0].severity, Severity::Warning);
    #[cfg(feature = "math")]
    assert_eq!(d.len(), 1, "{d:?}");
    let (source, d) = equation("@startmath\n@endmath\n");
    assert_eq!(source, "");
    assert!(d.is_empty(), "{d:?}");
    let lowered = diagram::lower("@startmath\n@endmath\n");
    lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
    assert_eq!(lowered.diagram.ascii(&Options::UNICODE).unwrap(), "\n");
    // `@endlatex` does not end a `@startmath` document.
    let (source, _) = equation("@startmath\nx\n@endlatex\n");
    assert_eq!(source, "x");
}

/// With math support off an AsciiMath document draws its source as text, with one warning.
#[cfg(not(feature = "math"))]
#[test]
fn math_without_math_support() {
    let src = "@startmath\na/b\n@endmath\n";
    let (source, d) = equation(src);
    assert_eq!(source, "a/b");
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].message.contains("math support is off"), "{d:?}");
    let lowered = diagram::lower(src);
    let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
    assert_eq!(scene.elements.len(), 1);
    assert_eq!(lowered.diagram.ascii(&Options::UNICODE).unwrap(), "a/b\n");
}

/// Creole `**bold**`, `//italic//`, and the `<b>` and `<i>` tags in a graph label are styles,
/// and the markers of the styles a label cannot carry are dropped.
#[test]
fn creole_styles_in_graph_labels() {
    let (g, d) = graph(
        "@startuml\nrectangle \"a **b** //c// <b>d</b> <color:red>e</color> x://y\" as A\n\
         A --> B : **go**\n@enduml\n",
    );
    assert!(d.is_empty(), "{d:?}");
    let spans = g.node("A").unwrap().label.spans();
    let parts: Vec<_> = spans[0]
        .iter()
        .map(|s| (s.text.as_str(), s.bold, s.italic))
        .collect();
    assert_eq!(
        parts,
        [
            ("a ", false, false),
            ("b", true, false),
            (" ", false, false),
            ("c", false, true),
            (" ", false, false),
            ("d", true, false),
            (" ", false, false),
            ("e", false, false),
            (" x://y", false, false),
        ]
    );
    let edge = g.edges[0].label.as_ref().unwrap();
    assert_eq!(edge.lines(), ["go"]);
    assert!(edge.spans()[0][0].bold);
    let lowered = diagram::lower("@startuml\nrectangle \"**b**\" as A\n@enduml\n");
    let text = lowered.diagram.ascii(&Options::ASCII).unwrap();
    assert!(text.contains('b') && !text.contains("**"), "{text}");
}

/// PCREO-4: sequence text, class rows, and notes read Creole, a list keeps its lines aligned at
/// their left, and a marker with no closer is text.
#[test]
fn creole_in_every_label() {
    let text = |src: &str| {
        let lowered = diagram::lower(src);
        assert_eq!(lowered.diagnostics, [], "{src}");
        lowered.ascii(&Options::ASCII).unwrap()
    };
    let out = text(
        "@startuml\nparticipant \"**Bob**\" as B\nA -> B : <color:red>stop</color> 2 ** 3 // 4\n\
         note over A\n= Plan\n* one\n** //two//\n# first\n# second\n|= a | b |\nend note\n@enduml\n",
    );
    for want in [
        "| Bob |",
        "stop 2 ** 3 // 4",
        "| Plan      |",
        "| * one     |",
        "|   * two   |",
        "| 1. first  |",
        "| 2. second |",
        "| a | b     |",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    let out = text(
        "@startuml\nclass Foo {\n**name** : <b>String</b>\n# id\n}\nnote right of Foo\n* a\n* long\nend note\n@enduml\n",
    );
    for want in [
        "| name : String |",
        "| #id           |",
        "| * a    |",
        "| * long |",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    let lowered = diagram::lower("@startuml\nA -> B : a <color:red>b</color> **c**\n@enduml\n");
    let scene = lowered.scene(&Approx, &Theme::LIGHT).unwrap();
    let find = |t: &str| {
        scene.elements.iter().find_map(|e| match &e.primitive {
            Primitive::Text {
                text, color, style, ..
            } if text == t => Some((*color, style.bold)),
            _ => None,
        })
    };
    assert_eq!(find("b"), Some((Color::rgb(0xff0000), false)));
    assert_eq!(find("c"), Some((Theme::LIGHT.text, true)));
}

/// The center, size, and color of the run of text `t`.
fn run(scene: &Scene, t: &str) -> (Pt, f32, Color) {
    (scene.elements.iter())
        .find_map(|e| match &e.primitive {
            Primitive::Text {
                text,
                center,
                size,
                color,
                ..
            } if text == t => Some((*center, *size, *color)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no text `{t}`"))
}

/// The left, right, and y of each level line in `color`, one pixel wide.
fn level_lines(scene: &Scene, ink: Color) -> Vec<(f32, f32, f32)> {
    (scene.elements.iter())
        .filter_map(|e| match &e.primitive {
            Primitive::Path {
                segments,
                fill: None,
                stroke: Some(s),
                ..
            } if s.width == 1.0 && s.color == ink => match segments[..] {
                [Segment::Move(a), Segment::Line(b)] if a.y == b.y => Some((a.x, b.x, a.y)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// PCREO-4: an underline, a strike, a size, and a background are drawn in the labels of every
/// kind.
#[test]
fn creole_marks_in_every_label() {
    let marks = "__under__ --gone-- <size:28>Big</size> <back:yellow>lit</back>";
    let yellow = Color::rgb(0xffff00);
    for src in [
        format!("rectangle \"{marks}\" as A"),
        format!("rectangle A\nrectangle B\nA --> B : {marks}"),
        format!("rectangle A\nnote right of A\n{marks}\nend note"),
        format!("component B\npackage \"{marks}\" {{\ncomponent A\n}}"),
        format!("class \"{marks}\" as A {{\nint x\n}}"),
        format!("class A {{\n+x {marks}\n}}"),
        format!("state \"{marks}\" as A\n[*] --> A"),
        format!("start\n:{marks};\nstop"),
        format!("title {marks}\nrectangle A"),
        format!("A -> B : {marks}"),
        format!("participant \"{marks}\" as A\nA -> B : x"),
        format!("A -> B : x\nnote right : {marks}"),
        format!("title {marks}\nA -> B : x"),
    ] {
        let lowered = diagram::lower(&format!("@startuml\n{src}\n@enduml\n"));
        assert_eq!(lowered.diagnostics, [], "{src}");
        let theme = Theme::LIGHT;
        let scene = lowered.scene(&Approx, &theme).unwrap();
        let (under, size, ink) = run(&scene, "under");
        let (gone, ..) = run(&scene, "gone");
        let (big, big_size, _) = run(&scene, "Big");
        let (lit, _, on) = run(&scene, "lit");
        assert_eq!(big_size, 28.0, "{src}");
        // Text of several sizes is on one baseline.
        assert!(big.y < under.y, "{src}");
        let lines = level_lines(&scene, ink);
        let through = |c: Pt, y: f32| {
            (lines.iter()).any(|(a, b, at)| (*at - y).abs() < 0.1 && *a < c.x && c.x < *b)
        };
        assert!(through(under, under.y + size * 0.55), "{src}\n{lines:?}");
        assert!(through(gone, gone.y), "{src}\n{lines:?}");
        assert!(!through(lit, lit.y + size * 0.55), "{src}\n{lines:?}");
        // The background is behind its text, which is black on it.
        assert_eq!(on, Color::rgb(0x222222), "{src}");
        let behind = scene.elements.iter().any(|e| match &e.primitive {
            Primitive::Path {
                segments,
                fill: Some(f),
                ..
            } if *f == yellow => match segments[..] {
                [
                    Segment::Move(a),
                    Segment::Line(_),
                    Segment::Line(c),
                    Segment::Line(_),
                    Segment::Close,
                ] => a.x < lit.x && lit.x < c.x && a.y < lit.y && lit.y < c.y,
                _ => false,
            },
            _ => false,
        });
        assert!(behind, "{src}");
        // The text output has the words alone.
        let text = lowered.ascii(&Options::ASCII).unwrap();
        for word in ["under", "gone", "Big", "lit"] {
            assert!(text.contains(word), "{src}\n{text}");
        }
        for mark in ["__", "<size", "<back"] {
            assert!(!text.contains(mark), "{src}\n{text}");
        }
    }
}

/// PCREO-4: a label with text of its own size is as tall as the text, and an underline runs on
/// under the spaces of a wrapped line.
#[test]
fn creole_marks_measure_and_wrap() {
    let height = |label: &str| {
        let src = format!("@startuml\nrectangle \"{label}\" as A\n@enduml\n");
        let lowered = diagram::lower(&src);
        assert_eq!(lowered.diagnostics, [], "{src}");
        lowered.scene(&Approx, &Theme::LIGHT).unwrap().height
    };
    let plain = height("text");
    assert_eq!(height("__text__ --text-- <back:red>text</back>"), plain);
    let (large, small) = (
        height("<size:40>text</size>"),
        height("<size:8>text</size>"),
    );
    assert!(large > plain && plain > small, "{large} {plain} {small}");

    let words = "several words that go on for long enough to take more than one line of a box";
    let src = format!("@startuml\nrectangle \"__{words}__\" as A\n@enduml\n");
    let scene = diagram::lower(&src).scene(&Approx, &Theme::LIGHT).unwrap();
    let lines: Vec<String> = (scene.elements.iter())
        .filter_map(|e| match &e.primitive {
            Primitive::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(lines.len() > 1);
    assert_eq!(lines.join(" "), words);
    assert_eq!(level_lines(&scene, Theme::LIGHT.text).len(), lines.len());
}

/// PCREO-4: icons and sprites are left out with one warning; a code point is its character.
#[test]
fn icons_and_sprites_are_left_out() {
    let src = "@startuml\nsprite $dot [8x8/16] {\n00FFFF00\n0FFFFFF0\n}\nsprite star <svg viewBox=\"0 0 9 9\">\n\
               <path d=\"M0 0\"/>\n</svg>\nrectangle \"<$dot> Web <&key> app\" as W\nrectangle \"<$dot*2>\" as D\n\
               W --> D : <U+2713> <:1f600:> Vec<&str>\n@enduml\n";
    let icons = diagram::lower(src);
    let d = &icons.diagnostics;
    let Diagram::Graph(g) = &icons.diagram else {
        panic!("expected a graph");
    };
    let at = |d: &sirene_core::Diagnostic| {
        &src[usize::from(d.range.start())..usize::from(d.range.end())]
    };
    assert_eq!(d.len(), 2, "{d:?}");
    assert_eq!(
        (d[0].message.as_str(), at(&d[0])),
        ("sprites are not drawn", "sprite $dot [8x8/16] {")
    );
    assert_eq!(at(&d[1]), "<$dot>");
    assert!(d.iter().all(|d| d.severity == Severity::Warning));
    assert_eq!(g.node("W").unwrap().label.lines(), ["Web app"]);
    assert_eq!(g.node("D").unwrap().label.lines(), ["dot"]);
    let label = g.edges[0].label.as_ref().unwrap();
    assert_eq!(label.lines(), ["\u{2713} \u{1f600} Vec<&str>"]);
    // A participant or a message named `sprite` is not a definition.
    let (s, d) = lowered("@startuml\nsprite -> B : x\n@enduml\n");
    assert_eq!((s.participants.len(), d.len()), (2, 0));
}

/// The value of the last `fill` in `styles`.
fn fill(styles: &[sirene_core::flowchart::Style]) -> Option<&str> {
    let s = styles.iter().rfind(|s| s.property == "fill")?;
    Some(s.value.as_str())
}

/// The graph of a document with nothing to report.
fn clean_graph(src: &str) -> sirene_core::flowchart::Flowchart {
    let lowered = diagram::lower(src);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let g = lowered.diagram.graph().expect("expected a graph");
    g.clone()
}

#[test]
fn note_colors() {
    for (declare, id) in [
        ("class A", "class"),
        ("state A", "state"),
        ("rectangle A", "component"),
    ] {
        let g = clean_graph(&format!(
            "@startuml\nskinparam noteBackgroundColor yellow\n{declare}\nnote right of A #red : x\n\
             note left of A\ny\nend note\nnote \"z\" as N #blue\nnote as M #lime\nw\nend note\n@enduml\n"
        ));
        let fills: Vec<_> = g.notes.iter().map(|n| fill(&n.styles)).collect();
        assert_eq!(fills, [Some("#ff0000"), Some("yellow")], "{id}");
        assert_eq!(fill(&g.node("N").unwrap().styles), Some("#0000ff"), "{id}");
        assert_eq!(fill(&g.node("M").unwrap().styles), Some("#00ff00"), "{id}");
        let scene = Diagram::Graph(g).scene(&Approx, &Theme::LIGHT).unwrap();
        let svg = sirene_core::scene::svg::write(&scene);
        assert!(svg.contains("#ff0000") && svg.contains("#ffff00"), "{id}");
    }
    let d = diagram::lower("@startuml\nclass A\nnote right #nope : x\n@enduml\n").diagnostics;
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].message, "unknown color `#nope`; drawing the default");
}

#[test]
fn activity_colors() {
    let g = clean_graph(
        "@startuml\n|#lightblue|One|\nstart\n#red:if (a) then (y)\n:b;\n(n) #lime:elseif (c) then (y)\n:d;\nendif\n\
         #blue:while (e)\n:f;\nendwhile\n#pink:repeat\n#red:repeat the job;\n#yellow:repeat while (g)\n\
         partition #cyan \"P # 1\" {\n:h;\n}\ncard Q #orange <<s>> {\n:i;\n}\nnote right #red: x\nstop\n@enduml\n",
    );
    let of = |label: &str| {
        let n = g.nodes.iter().find(|n| n.label.text == label).expect(label);
        fill(&n.styles)
    };
    assert_eq!(of("a"), Some("#ff0000"));
    assert_eq!(of("b"), None);
    assert_eq!(of("c"), Some("#00ff00"));
    assert_eq!(of("e"), Some("#0000ff"));
    assert_eq!(of("repeat the job"), Some("#ff0000"));
    assert_eq!(of("g"), Some("#ffff00"));
    let clusters: Vec<_> = g
        .subgraphs
        .iter()
        .map(|s| (s.title.text.as_str(), fill(&s.styles)))
        .collect();
    assert_eq!(
        clusters,
        [
            ("One", Some("#add8e6")),
            ("P # 1", Some("#00ffff")),
            ("Q", Some("#ffa500"))
        ]
    );
    assert_eq!(fill(&g.notes[0].styles), Some("#ff0000"));
}

/// The settings of a stereotype are for the elements that have it, over those of the kind of
/// element and under the element's own color (PSKIN-1).
#[test]
fn stereotype_settings() {
    let every =
        "skinparam roundCorner 8\n<style>\n.ext {\n FontColor navy\n}\n</style>\n".to_owned();
    let package = "skinparam package<<ext>>BorderColor red\n";
    let style = |styles: &[Style], property: &str| {
        let last = styles.iter().rev().find(|s| s.property == property);
        last.map(|s| s.value.clone())
    };
    let kinds = [
        (
            "skinparam rectangle {\n BackgroundColor white\n BackgroundColor<<ext>> pink\n}\n",
            "rectangle A <<ext>>\nrectangle B\nrectangle C <<Ext>> #lime\npackage P <<ext>> {\ncard D\n}",
            "white",
        ),
        (
            "skinparam classBackgroundColor<<ext>> pink\n",
            "class A <<ext>>\nclass B\nclass C <<Ext>> #lime\npackage P <<ext>> {\nclass D\n}",
            "",
        ),
    ];
    for (own, body, plain) in kinds {
        let g = clean_graph(&format!(
            "@startuml\n{every}{package}{own}{body}\n@enduml\n"
        ));
        let of = |id: &str, property: &str| style(&g.node(id).unwrap().styles, property);
        assert_eq!(of("A", "fill").as_deref(), Some("pink"), "{body}");
        assert_eq!(of("A", "color").as_deref(), Some("navy"), "{body}");
        assert_eq!(of("B", "fill").as_deref().unwrap_or(""), plain, "{body}");
        assert_eq!(of("B", "color"), None, "{body}");
        assert_eq!(of("B", "border-radius").as_deref(), Some("8px"), "{body}");
        assert_eq!(of("C", "fill").as_deref(), Some("#00ff00"), "{body}");
        let package = &g.subgraphs[0].styles;
        assert_eq!(style(package, "stroke").as_deref(), Some("red"), "{body}");
    }
    let g = clean_graph(&format!(
        "@startuml\n{every}skinparam stateBackgroundColor<<ext>> pink\n\
         state A <<ext>>\nstate B <<ext>> {{\nstate C\n}}\n@enduml\n"
    ));
    let state = &g.node("A").unwrap().styles;
    assert_eq!(style(state, "fill").as_deref(), Some("pink"));
    assert_eq!(
        style(&g.subgraphs[0].styles, "fill").as_deref(),
        Some("pink")
    );
    let g = clean_graph(&format!(
        "@startuml\n{every}skinparam activityBackgroundColor<<ext>> pink\n\
         start\n:a; <<ext>>\n:b;\n@enduml\n"
    ));
    let fills: Vec<_> = (g.nodes.iter()).map(|n| style(&n.styles, "fill")).collect();
    assert_eq!(fills, [None, Some("pink".to_owned()), None]);
    // Without a setting it may be a mistyped shape.
    let d = diags("@startuml\nstate A <<choise>>\n@enduml\n");
    assert_eq!(d.len(), 1, "{d:?}");
}

/// `hide stereotype` is for every element, those before it too.
#[test]
fn hidden_stereotypes() {
    for (kind, name) in [("rectangle", "A"), ("class", "A")] {
        let body = format!("{kind} A <<ext>>\npackage P <<ext>> {{\n{kind} B <<ext>>\n}}\n");
        let drawn = |settings: &str| {
            let src = format!("@startuml\n{body}{settings}@enduml\n");
            let lowered = diagram::lower(&src);
            assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
            lowered.ascii(&Options::UNICODE).unwrap()
        };
        assert!(drawn("").contains("«ext»"), "{kind}");
        let hidden = drawn("hide stereotype\n");
        assert!(!hidden.contains("ext") && hidden.contains(name), "{hidden}");
        assert!(drawn("hide stereotypes\nshow stereotype\n").contains("«ext»"));
    }
}

/// A `header` has no vertical position, so `header top` is a header of one line, whose text says
/// nothing about the lines after it.
#[test]
fn a_header_of_a_position_word() {
    let g = clean_graph("@startuml\nheader top\nclass A\nclass B\n@enduml\n");
    assert_eq!(g.nodes.len(), 2);
}

/// Settings that ask for what is drawn anyway are not reported.
#[test]
fn settings_without_effect_are_quiet() {
    for body in ["class A", "A -> B", "start\n:a;"] {
        let src = format!(
            "@startuml\n!pragma layout smetana\n!log x\nskinparam shadowing false\n\
             <style>\nroot {{\n Shadowing 0.0\n}}\n</style>\n{body}\n@enduml\n"
        );
        let d = diagram::lower(&src).diagnostics;
        assert!(d.is_empty(), "{body}: {d:?}");
    }
    let src = "@startuml\nallowmixing\nset separator none\nhide footbox\nclass a.b\n@enduml\n";
    clean_graph(src);
    let src = "@startuml\nskin rose\nscale 1.5\nskinparam shadowing true\nclass A\n@enduml\n";
    clean_graph(src);
    let g = clean_graph(
        "@startuml\nnwdiag {\nnetwork n { // one\n web; // two\n // three\n}\n}\n@enduml\n",
    );
    assert_eq!(g.nodes.len(), 2);
}

/// The fill, border, and text color of the box or figure with the label `label`.
fn colors_of(src: &str, label: &str) -> [Color; 3] {
    let lowered = diagram::lower(src);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let scene = lowered.scene(&Approx, &Theme::LIGHT).unwrap();
    let is = |e: &&Element| matches!(&e.primitive, Primitive::Text { text, .. } if text == label);
    let named = scene.elements.iter().find(is).unwrap();
    let Primitive::Text { color, .. } = &named.primitive else {
        unreachable!()
    };
    let shape = scene.elements.iter().find_map(|e| match &e.primitive {
        Primitive::Path {
            fill: Some(fill),
            stroke: Some(stroke),
            ..
        } if e.owner == named.owner => Some((*fill, stroke.color)),
        _ => None,
    });
    let (fill, stroke) = shape.unwrap();
    [fill, stroke, *color]
}

/// PSKIN-2: a theme's colors, under those of the settings and of the elements.
#[test]
fn themes() {
    let rgb = Color::rgb;
    let sequence = "@startuml\n!theme vibrant\nactor Ann\ndatabase Db\nparticipant Web\n\
                    participant Own #navy\nAnn -> Web : hi\n@enduml\n";
    let ink = rgb(0x454645);
    assert_eq!(colors_of(sequence, "Db"), [rgb(0x00ffff), ink, ink]);
    assert_eq!(
        colors_of(sequence, "Web"),
        [rgb(0xff6347), ink, rgb(0x333333)]
    );
    // The name of an actor is on the page.
    assert_eq!(colors_of(sequence, "Ann"), [ink; 3]);
    let own = colors_of(sequence, "Own");
    assert_eq!((own[0], own[1]), (rgb(0x000080), ink));
    assert_eq!(own[2], Theme::DARK.text);

    let united = "@startuml\n!theme united\n";
    let boxed = [rgb(0xe95420), rgb(0xd24c1d), rgb(0xffffff)];
    for (body, label) in [
        ("class A", "A"),
        ("interface A", "A"),
        ("state A", "A"),
        ("start\n:A;", "A"),
        ("component A", "A"),
        ("A -> B", "A"),
    ] {
        let src = format!("{united}{body}\n@enduml\n");
        assert_eq!(colors_of(&src, label), boxed, "{body}");
    }
    let src = format!("{united}storage S\nnode N {{\ncard C\n}}\ncard D #white\n@enduml\n");
    let s = [rgb(0xefb73e), rgb(0xd7a538), rgb(0x333333)];
    assert_eq!(colors_of(&src, "S"), s);
    assert_eq!(colors_of(&src, "N")[..2], [rgb(0xaea79f), rgb(0xe9ecef)]);
    // The text of a theme goes with its fill.
    assert_eq!(colors_of(&src, "D")[0], rgb(0xffffff));
    assert_eq!(colors_of(&src, "D")[2], rgb(0x333333));

    // The ring of an end circle is on the page's color.
    let src = format!("{united}[*] --> [*]\n@enduml\n");
    let scene = diagram::lower(&src).scene(&Approx, &Theme::LIGHT).unwrap();
    let fills: Vec<Color> = (scene.elements.iter())
        .filter_map(|e| match &e.primitive {
            Primitive::Path { fill, .. } if e.owner == Owner::Node(1) => *fill,
            _ => None,
        })
        .collect();
    assert_eq!(fills, [rgb(0xffffff), boxed[0]]);

    let src = format!("{united}skinparam classBackgroundColor white\nenum E\n@enduml\n");
    let e = colors_of(&src, "E");
    assert_eq!((e[0], e[2]), (rgb(0xffffff), rgb(0x333333)));
}

/// PSKIN-1: the settings of a participant are for its kind, and leave the messages alone.
#[test]
fn sequence_settings() {
    let src = "@startuml\nskinparam participant {\n BackgroundColor navy\n FontColor white\n\
               BorderColor red\n}\nskinparam noteBackgroundColor black\n\
               participant A\ndatabase B\nA -> B : hi\nnote right : n\n@enduml\n";
    let rgb = Color::rgb;
    let white = rgb(0xffffff);
    assert_eq!(colors_of(src, "A"), [rgb(0x000080), rgb(0xff0000), white]);
    let light = Theme::LIGHT;
    assert_eq!(
        colors_of(src, "B"),
        [light.node_fill, light.node_stroke, light.text]
    );
    let scene = diagram::lower(src).scene(&Approx, &light).unwrap();
    let text = |label: &str| {
        scene.elements.iter().find_map(|e| match &e.primitive {
            Primitive::Text { text, color, .. } if text == label => Some(*color),
            _ => None,
        })
    };
    assert_eq!(text("hi"), Some(light.text));
    assert_eq!(text("n"), Some(Theme::DARK.text));
}

/// The kinds whose body another reader reads leave the settings out of it (PUML-4).
#[test]
fn settings_in_every_body() {
    let text = |src: &str| diagram::lower(src).ascii(&Options::UNICODE).unwrap();
    for (kind, body) in [
        ("json", "{\"a\": 1}"),
        ("yaml", "a: 1"),
        ("ebnf", "a = \"b\";"),
        ("regex", "a|b"),
        ("salt", "{\n[ok]\n}"),
        ("board", "Todo\n+ Write"),
        ("wire", "* a [40x40]"),
    ] {
        let document = |settings: &str| format!("@start{kind}\n{settings}{body}\n@end{kind}\n");
        let plain = text(&document(""));

        let src = document(
            "!pragma x\nskinparam backgroundColor #102030\nskinparam {\n  fontColor red\n}\n\
             <style>\nroot {\n  LineColor blue\n}\n</style>\n",
        );
        let lowered = diagram::lower(&src);
        assert!(
            lowered.diagnostics.is_empty(),
            "{src}{:?}",
            lowered.diagnostics
        );
        assert_eq!(text(&src), plain, "{src}");
        let scene = lowered.scene(&Approx, &Theme::LIGHT).unwrap();
        assert_eq!(scene.background, Color::rgb(0x102030), "{kind}");

        let src = document("!theme amiga\nscale 1.5\n");
        let lowered = diagram::lower(&src);
        assert!(lowered.diagnostics.is_empty(), "{src}");
        assert_eq!(text(&src), plain, "{src}");
        let scene = lowered.scene(&Approx, &Theme::LIGHT).unwrap();
        assert_eq!(scene.background, Color::rgb(0x0b58a8), "{kind}");
    }
    for kind in ["json", "yaml"] {
        let document = |settings: &str| format!("@start{kind}\n{settings}[1, 2]\n@end{kind}\n");
        let src = document("hide stereotype\nskin rose\n");
        let severities: Vec<Severity> = diags(&src).iter().map(|d| d.0).collect();
        assert_eq!(severities, [Severity::Warning], "{src}");
        assert_eq!(text(&src), text(&document("")), "{src}");
    }
    let d = diags("@startsalt\n!include x.puml\n{\n[ok]\n}\n@endsalt\n");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].0, Severity::Error);
}

/// Lines that only start like a setting or a decoration are the body's (PUML-4, PCOM-1).
#[test]
fn lines_like_settings_in_a_body() {
    for (src, words) in [
        (
            "@startboard\nScale up\n+ Hide it\nTitle-case\n+ Skin\nHeader\n@endboard\n",
            &["Scale up", "Hide it", "Title-case", "Skin", "Header"][..],
        ),
        (
            "@startsalt\n{\nskinparam x | scale 2\nTitle | header a\n}\n@endsalt\n",
            &["skinparam x", "scale 2", "Title", "header a"],
        ),
        (
            "@startebnf\nscale = \"a\";\ntitle ::= b;\nc =\n  title d\n  | scale\n  | header d ;\n\
             (* a comment;\ntitle e\n*)\n@endebnf\n",
            &["scale", "title", "c"],
        ),
        (
            "@startyaml\nskinparam x: 1\na:\n  scale 2\nb: |\n  <style>\n  x\n  </style>\n@endyaml\n",
            &["skinparam x", "scale 2", "<style> x </style>"],
        ),
        (
            "@startregex\nscale up\nhide\n<style>\nskinparam\n@endregex\n",
            &["scale up", "hide", "<style>", "skinparam"],
        ),
    ] {
        let lowered = diagram::lower(src);
        assert!(
            lowered.diagnostics.is_empty(),
            "{src}{:?}",
            lowered.diagnostics
        );
        let text = lowered.ascii(&Options::UNICODE).unwrap();
        for word in words {
            assert!(text.contains(word), "{word}\n{text}");
        }
    }
}

/// With math support off the document draws its source as text, with one warning.
#[cfg(not(feature = "math"))]
#[test]
fn latex_without_math_support() {
    let src = "@startlatex\n\\frac{a}{b}\n@endlatex\n";
    let (source, d) = equation(src);
    assert_eq!(source, "\\frac{a}{b}");
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].message.contains("math support is off"), "{d:?}");
    let lowered = diagram::lower(src);
    let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
    assert_eq!(scene.elements.len(), 1);
    assert_eq!(
        lowered.diagram.ascii(&Options::UNICODE).unwrap(),
        "\\frac{a}{b}\n"
    );
}

/// PCLS-2, PCLS-4: the `[[url]]` after a link's end and `url of A is [[url]]` add no element.
#[test]
fn urls_of_links_and_elements_are_left_out() {
    for first in ["class A", "[A]", "state A", ":A:"] {
        let src = format!(
            "@startuml\n{first}\nA --> B [[https://a.b/c]] : x\nurl of A is [[https://a.b/c]]\n\
             B --> A [[https://a.b/c the page]]\nurl for B is [[https://a.b/c{{a tip}}]]\n@enduml\n"
        );
        let lowered = diagram::lower_as(&src, Some(Lang::PlantUml));
        assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
        let diagram::Diagram::Graph(chart) = &lowered.diagram else {
            panic!("not a graph: {first}");
        };
        let ids: Vec<&str> = chart.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["A", "B"], "{first}");
        let links: Vec<_> = (chart.edges.iter())
            .map(|e| {
                let label = e.label.as_ref().map(|l| l.text.as_str());
                (e.from.as_str(), e.to.as_str(), label)
            })
            .collect();
        assert_eq!(links, [("A", "B", Some("x")), ("B", "A", None)], "{first}");
    }
}

/// PCLS-2, PDSC-3, PSTA-1: `json` objects are left out through their last bracket, and `()` and
/// `<>` are a circle and a diamond in a class diagram.
#[test]
fn json_objects_and_short_forms() {
    let json = "json \"The data\" as J {\n  \"a\": { \"b\": [1, \"}\"] },\n  \"c\": {\n    \"d\": 1\n  }\n}\n";
    for before in ["class A\n", "component A\n", "state A\n"] {
        let src = format!("@startuml\n{before}{json}A --> B\n@enduml\n");
        let lowered = diagram::lower_as(&src, Some(Lang::PlantUml));
        let messages: Vec<&str> = (lowered.diagnostics.iter())
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            messages,
            ["`json` objects are not drawn yet; ignoring it"],
            "{before}"
        );
        let diagram::Diagram::Graph(chart) = &lowered.diagram else {
            panic!("not a graph: {before}");
        };
        let ids: Vec<&str> = chart.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["A", "B"]);
    }
    let src = "@startuml\nclass A\n() \"A port\" as p\n<> d\nA -- p\nA -- d\n@enduml\n";
    let lowered = diagram::lower_as(src, Some(Lang::PlantUml));
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let diagram::Diagram::Graph(chart) = &lowered.diagram else {
        panic!("not a graph");
    };
    let shapes: Vec<_> = (chart.nodes.iter())
        .map(|n| (n.id.as_str(), n.shape))
        .collect();
    assert_eq!(shapes[1..], [("p", Shape::Circle), ("d", Shape::Diamond)]);
}
