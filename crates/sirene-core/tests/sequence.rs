//! Mermaid sequence diagrams (MSEQ-*): the fixture corpus with its diagnostics and drawings
//! (LANGS-6), and the model each statement builds.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use sirene_core::Severity;
use sirene_core::ascii::{Charset, Options};
use sirene_core::diagram::{self, Diagram, Kind, Lowered};
use sirene_core::scene::{Approx, Owner, Primitive, Pt, Scene, Theme};
use sirene_core::sequence::{
    self, Block, BlockKind, Divider, Event, Head, LineStyle, NoteSide, ParticipantKind, Sequence,
};

fn fixtures(dir: &str) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sequence");
    let mut out: Vec<(String, String)> = fs::read_dir(root.join(dir))
        .expect("fixture dir exists")
        .map(|e| e.expect("readable entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "mmd"))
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

/// Each fixture's diagnostics and drawing; the tree always holds the source exactly.
#[test]
fn snapshots() {
    for dir in ["valid", "errors"] {
        for (name, src) in fixtures(dir) {
            assert_eq!(sequence::parse(&src).syntax().to_string(), src, "{name}");
            assert_eq!(Kind::of(&src), Kind::Sequence, "{name}");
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
                // Participants are owned as nodes and messages as edges (WYSIWY-21).
                let Diagram::Sequence(seq) = &lowered.diagram else {
                    unreachable!()
                };
                assert!(s.elements.iter().all(|e| match e.owner {
                    Owner::Node(i) => i < seq.participants.len(),
                    Owner::Edge(n) => n < seq.messages().count(),
                    Owner::Diagram => true,
                    _ => false,
                }));
                assert!(s.width > 0.0 && s.height > 0.0);
            }
        }
    }
}

#[test]
fn ascii_charset_snapshots() {
    for (name, src) in fixtures("valid") {
        let out = diagram::lower(&src)
            .diagram
            .ascii(&Options::new(Charset::Ascii))
            .unwrap();
        insta::assert_snapshot!(format!("ascii__{name}"), out, &src);
    }
}

fn sequence(src: &str) -> Sequence {
    let lowered = diagram::lower(src);
    assert!(
        lowered.diagnostics.is_empty(),
        "{:?}\n{src}",
        lowered.diagnostics
    );
    match lowered.diagram {
        Diagram::Sequence(s) => s,
        other => panic!("not a sequence diagram: {other:?}"),
    }
}

fn errors(src: &str) -> Vec<(Severity, String)> {
    diagram::lower(src)
        .diagnostics
        .into_iter()
        .map(|d| (d.severity, d.message))
        .collect()
}

/// Non-ASCII where a keyword may follow is an error or a name, not a panic; `autonumber OFF`
/// ignores case.
#[test]
fn non_ascii_and_keyword_case() {
    for src in [
        "sequenceDiagram\nnote left 日本: x\n",
        "sequenceDiagram\nparticipant A@{\"type\":\"actor\"} 日本\n",
        "sequenceDiagram\nbox é日\nparticipant A\nend\n",
    ] {
        diagram::lower(src);
    }
    sequence("sequenceDiagram\nautonumber\nA->>B: x\nautonumber OFF\nA->>B: y\n");
}

/// MSEQ-1, MSEQ-2: participants in order of declaration or first mention, with aliases and
/// kinds.
#[test]
fn participants() {
    let s = sequence(
        "sequenceDiagram\n  participant B as Bob\n  actor A\n  participant D@{ \"type\": \"database\" }\n  \
         participant E@{ \"type\": \"entity\", \"alias\": \"Things\" }\n  C->>B: hi\n  A->>C: x<br>y\n",
    );
    let ids: Vec<&str> = s.participants.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["B", "A", "D", "E", "C"]);
    assert_eq!(s.participants[0].label, ["Bob"]);
    assert_eq!(s.participants[1].kind, ParticipantKind::Actor);
    assert_eq!(s.participants[2].kind, ParticipantKind::Database);
    assert_eq!(s.participants[3].kind, ParticipantKind::Entity);
    assert_eq!(s.participants[3].label, ["Things"]);
    assert_eq!(s.participants[4].kind, ParticipantKind::Participant);
    let m: Vec<_> = s.messages().collect();
    assert_eq!((m[0].from, m[0].to), (4, 0));
    assert_eq!(m[1].text, ["x", "y"]);
    // Ids may hold spaces and dashes.
    let s = sequence("sequenceDiagram\n  Web Server->>my-db: q\n");
    let ids: Vec<&str> = s.participants.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["Web Server", "my-db"]);
}

#[test]
fn quoted_participant_metadata_delimiters() {
    let src = r#"sequenceDiagram
participant A@{alias: "Queue \"a};b\"", type: database}
participant B@{alias: 'Queue } B', type: entity}
A->>B: hi
"#;
    let parsed = sirene_core::sequence::parse(src);
    assert_eq!(parsed.syntax().to_string(), src);
    let s = sequence(src);
    assert_eq!(s.participants[0].label, ["Queue \"a};b\""]);
    assert_eq!(s.participants[0].kind, ParticipantKind::Database);
    assert_eq!(s.participants[1].label, ["Queue } B"]);
    assert_eq!(s.participants[1].kind, ParticipantKind::Entity);
}

/// MSEQ-1: each arrow's line and head.
#[test]
fn arrows() {
    let s = sequence("sequenceDiagram\n  A-->>B: a\n  A-xB: b\n  A<<->>B: c\n  A--)B: d\n");
    let arrows: Vec<_> = s
        .messages()
        .map(|m| (m.arrow.line, m.arrow.head, m.arrow.both))
        .collect();
    assert_eq!(
        arrows,
        [
            (LineStyle::Dotted, Head::Filled, false),
            (LineStyle::Solid, Head::Cross, false),
            (LineStyle::Solid, Head::Filled, true),
            (LineStyle::Dotted, Head::Open, false),
        ]
    );
}

/// MSEQ-2: activations by `+`/`-` and by statement; unbalanced ones are diagnostics.
#[test]
fn activations() {
    let s = sequence("sequenceDiagram\n  A->>+B: a\n  B-->>-A: b\n  activate A\n  deactivate A\n");
    let m: Vec<_> = s.messages().collect();
    assert!(m[0].activate && !m[0].deactivate);
    assert!(m[1].deactivate && !m[1].activate);
    assert!(s.events.contains(&Event::Activate(0, None)));
    assert!(s.events.contains(&Event::Deactivate(0)));
    assert_eq!(
        errors("sequenceDiagram\n  B-->>-A: b\n  deactivate A\n  activate C\n"),
        [
            (Severity::Error, "`B` is not active".to_owned()),
            (Severity::Error, "`A` is not active".to_owned()),
            (
                Severity::Warning,
                "`C` is still active at the end".to_owned()
            ),
        ]
    );
}

/// MSEQ-1: `;` ends a statement, as a newline does; the entity `#59;` is a literal `;`.
#[test]
fn semicolons_end_statements() {
    let s = sequence("sequenceDiagram\n  participant A; participant B\n  A->>B: hi; B->>A: yo\n");
    let ids: Vec<&str> = s.participants.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["A", "B"]);
    let m: Vec<_> = s.messages().collect();
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].text, ["hi"]);
    assert_eq!((m[1].from, m[1].to), (1, 0));
    assert_eq!(m[1].text, ["yo"]);
    let s = sequence("sequenceDiagram\n  A->>B: a#59;b\n  note over A: n; B->>A: c\n");
    let m: Vec<_> = s.messages().collect();
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].text, ["a;b"]);
}

/// MSEQ-2: whitespace may separate an arrow from its `+`/`-` activation.
#[test]
fn activation_after_space() {
    let s = sequence("sequenceDiagram\n  A->> +B: a\n  B-->> -A: b\n");
    let ids: Vec<&str> = s.participants.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["A", "B"]);
    let m: Vec<_> = s.messages().collect();
    assert!(m[0].activate && m[1].deactivate);
}

/// MSEQ-1, MSEQ-2: blocks nest, dividers belong to their block, and every block is closed.
#[test]
fn blocks() {
    let s = sequence(
        "sequenceDiagram\n  alt yes\n  A->>B: 1\n  else no\n  loop\n  B->>A: 2\n  end\n  end\n",
    );
    assert_eq!(
        s.events
            .iter()
            .filter(|e| !matches!(e, Event::Message(_)))
            .collect::<Vec<_>>(),
        [
            &Event::Start(Block::new(BlockKind::Alt, "yes")),
            &Event::Divider(Divider::new("no")),
            &Event::Start(Block::new(BlockKind::Loop, "")),
            &Event::End,
            &Event::End,
        ]
    );
    assert_eq!(
        errors("sequenceDiagram\n  loop x\n  and y\n  end\n  end\n  opt z\n"),
        [
            (
                Severity::Error,
                "`and` belongs in an `par` block".to_owned()
            ),
            (
                Severity::Error,
                "`end` without a block or `box` to close".to_owned()
            ),
            (Severity::Error, "unclosed `opt`: expected `end`".to_owned()),
        ]
    );
    let d = diagram::lower("sequenceDiagram\n  opt z\n");
    let Diagram::Sequence(s) = d.diagram else {
        panic!()
    };
    assert_eq!(s.events.last(), Some(&Event::End));
}

/// A `box` holds only declarations, and a participant stays in its first `box`.
#[test]
fn box_contents() {
    let only = "a `box` holds only `participant` and `actor` declarations".to_owned();
    assert_eq!(
        errors("sequenceDiagram\n  box X\n  participant A\n  A->>B: hi\n  loop l\n  end\n  end\n"),
        [(Severity::Error, only.clone()), (Severity::Error, only)]
    );
    assert_eq!(
        errors(
            "sequenceDiagram\n  box X\n  participant A\n  end\n  box Y\n  participant A\n  end\n"
        ),
        [(
            Severity::Error,
            "`A` is already in another `box`".to_owned()
        )]
    );
    let s =
        sequence("sequenceDiagram\n  box X\n  participant A\n  end\n  participant A as Alice\n");
    assert_eq!(s.participants[0].group, Some(0));
    assert_eq!(s.participants[0].label, ["Alice"]);
}

/// Each message's number, whole ones only.
fn numbers(s: &Sequence) -> Vec<Option<u64>> {
    (s.messages())
        .map(|m| m.number.map(|n| n.0 / 100))
        .collect()
}

/// `autonumber` takes up to two decimals, as Mermaid does.
#[test]
fn autonumber_decimals() {
    let shown = |src: &str| -> Vec<String> {
        (sequence(src).messages())
            .filter_map(|m| m.number.map(|n| n.to_string()))
            .collect()
    };
    assert_eq!(
        shown("sequenceDiagram\nautonumber 10.1 .01\nA->>B: a\nA->>B: b\n"),
        ["10.1", "10.11"]
    );
    assert_eq!(
        shown("sequenceDiagram\nautonumber 1.5\nA->>B: a\nA->>B: b\n"),
        ["1.5", "2.5"]
    );
    assert_eq!(
        errors("sequenceDiagram\nautonumber 10.001\nA->>B: a\n"),
        [(
            Severity::Error,
            "expected `off`, or a start number and a step of at most two decimals".to_owned()
        )]
    );
}

/// MSEQ-1: half arrows, reversed ones, and central connections. Top is above the line and
/// bottom below it whichever way the message runs.
#[test]
fn half_arrows_and_central_connections() {
    let s = sequence(
        "sequenceDiagram\n  A-|\\B: a\n  A--//B: b\n  B/|-A: c\n  A()->>()B: d\n  A-)()B: e\n",
    );
    let m: Vec<_> = (s.messages())
        .map(|m| (m.arrow.head, m.arrow.reversed, m.circles))
        .collect();
    assert_eq!(
        m,
        [
            (Head::HalfTop, false, [false, false]),
            (Head::StickBottom, false, [false, false]),
            (Head::HalfTop, true, [false, false]),
            (Head::Filled, false, [true, true]),
            (Head::Open, false, [false, true]),
        ]
    );
    let ids: Vec<&str> = s.participants.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["A", "B"]);
    // The half heads: three corners on or above the line for a top one, at the tip's end.
    let lowered = diagram::lower("sequenceDiagram\n  A-|\\B: a\n  B-|\\A: b\n  A/|-B: c\n");
    let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
    for n in 0..3 {
        let tri = (scene.elements.iter())
            .filter(|e| e.owner == Owner::Edge(n))
            .find_map(|e| match &e.primitive {
                Primitive::Path {
                    segments,
                    fill: Some(_),
                    ..
                } => Some(
                    segments
                        .iter()
                        .filter_map(|s| match s {
                            sirene_core::scene::Segment::Move(p)
                            | sirene_core::scene::Segment::Line(p) => Some(*p),
                            _ => None,
                        })
                        .collect::<Vec<Pt>>(),
                ),
                _ => None,
            })
            .expect("a half head");
        let line = tri.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert_eq!(
            tri.iter().filter(|p| p.y == line).count(),
            2,
            "{n}: {tri:?}"
        );
    }
}

/// Mermaid counts messages while numbering is off, and a bare `autonumber` keeps the current
/// number and step; a start or step of 0 is ignored.
#[test]
fn autonumber_counts_while_off() {
    let numbers = |src: &str| numbers(&sequence(src));
    assert_eq!(
        numbers("sequenceDiagram\nA->>B: x\nautonumber\nA->>B: y\n"),
        [None, Some(2)]
    );
    assert_eq!(
        numbers(
            "sequenceDiagram\nautonumber 10 5\nA->>B: a\nautonumber off\nA->>B: b\nautonumber\nA->>B: c\n"
        ),
        [Some(10), None, Some(20)]
    );
    assert_eq!(
        numbers(
            "sequenceDiagram\nautonumber 7 3\nA->>B: a\nautonumber 0\nA->>B: b\nautonumber 0 0\nA->>B: c\n"
        ),
        [Some(7), Some(10), Some(11)]
    );
}

/// MSEQ-1: notes, `autonumber`, `box`, `create`, `destroy`, and the title.
#[test]
fn statements() {
    let s = sequence(
        "sequenceDiagram\n  title: T\n  box Purple Team\n  participant A\n  end\n  autonumber 5 2\n  \
         note over A,B: n\n  note right of A: r\n  A->>B: one\n  A->>B: two\n  autonumber off\n  A->>B: three\n  \
         create actor C\n  A->>C: new\n  destroy C\n  C-xA: gone\n",
    );
    assert_eq!(s.title.as_deref(), Some("T"));
    assert_eq!(s.groups.len(), 1);
    assert_eq!(s.groups[0].color.as_deref(), Some("Purple"));
    assert_eq!(s.groups[0].title.as_deref(), Some("Team"));
    assert_eq!(s.participants[0].group, Some(0));
    assert_eq!(s.participants[1].group, None);
    assert_eq!(numbers(&s), [Some(5), Some(7), None, None, None]);
    let notes: Vec<(NoteSide, Vec<usize>)> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Note(n) => Some((n.side, n.participants.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        notes,
        [(NoteSide::Over, vec![0, 1]), (NoteSide::Right, vec![0])]
    );
    assert!(s.events.contains(&Event::Create(2)));
    assert!(s.events.contains(&Event::Destroy(2)));
    assert_eq!(s.participants[2].kind, ParticipantKind::Actor);
    assert_eq!(
        errors("sequenceDiagram\n  A->>B: x\n  create participant B\n"),
        [(
            Severity::Error,
            "`B` already exists; `create` comes before its first mention".to_owned()
        )]
    );
    assert_eq!(
        errors("sequenceDiagram\n  participant X@{ \"type\": \"cloud\" }\n  details A: x\n"),
        [
            (
                Severity::Warning,
                "unknown participant type `cloud`; drawing a box".to_owned()
            ),
            (
                Severity::Warning,
                "`details` is not supported in sequence diagrams; ignoring it".to_owned()
            ),
        ]
    );
}

fn center(s: &Scene, want: &str) -> Pt {
    s.elements
        .iter()
        .find_map(|e| match &e.primitive {
            Primitive::Text { text, center, .. } if text == want => Some(*center),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {want}"))
}

/// MSEQ-3: participants are columns, messages go down in order, and headers repeat at the
/// bottom.
#[test]
fn drawing() {
    let src = "sequenceDiagram\n  Alice->>Bob: first\n  Bob-->>Alice: second\n";
    let s = diagram::lower(src)
        .diagram
        .scene(&Approx, &Theme::LIGHT)
        .unwrap();
    let (alice, bob) = (center(&s, "Alice"), center(&s, "Bob"));
    let (first, second) = (center(&s, "first"), center(&s, "second"));
    assert!(alice.x < bob.x && (alice.y - bob.y).abs() < 0.1);
    assert!(first.y < second.y && first.y > alice.y);
    assert!(first.x > alice.x && first.x < bob.x);
    let names = s
        .elements
        .iter()
        .filter(|e| matches!(&e.primitive, Primitive::Text { text, .. } if text == "Alice"))
        .count();
    assert_eq!(names, 2);
    // A long label pushes the columns apart.
    let wide = diagram::lower("sequenceDiagram\n  Alice->>Bob: a much longer label than before\n")
        .diagram
        .scene(&Approx, &Theme::LIGHT)
        .unwrap();
    assert!(center(&wide, "Bob").x - center(&wide, "Alice").x > bob.x - alice.x);
}

/// MSEQ-4: the number of a message that destroys its sender is beside the cross, not under it.
#[test]
fn a_badge_is_beside_the_cross() {
    let s = diagram::lower(
        "sequenceDiagram\n  autonumber 41\n  A->>B: one\n  destroy B\n  B-->>A: two\n",
    )
    .diagram
    .scene(&Approx, &Theme::LIGHT)
    .unwrap();
    let lifeline = |name: &str| center(&s, name).x;
    assert!((center(&s, "41").x - lifeline("A")).abs() < 0.1);
    // The message runs left, so its number is right of the lifeline, past the cross's arms.
    assert!(center(&s, "42").x > lifeline("B") + 12.0);
}

/// A Mermaid sequence with the PlantUML-only events (PSEQ-5) added after its first message.
fn with_plantuml_events() -> Sequence {
    let mut s = sequence("sequenceDiagram\n  A->>B: hi\n  B->>C: on\n");
    let rest = s.events.split_off(1);
    s.events.extend([
        Event::Separator("Phase two".to_owned()),
        Event::Delay(Some("later".to_owned())),
        Event::Delay(None),
        Event::Space(None),
        Event::Space(Some(45)),
        Event::Start(Block::new(BlockKind::Group, "retry [3 times]")),
        Event::Ref {
            participants: vec![0, 1],
            text: vec!["init".to_owned()],
        },
        Event::End,
        Event::Ref {
            participants: vec![2],
            text: vec!["a longer ref".to_owned(), "two".to_owned()],
        },
    ]);
    s.events.extend(rest);
    s.hide_footbox = true;
    s
}

/// PSEQ-5: separators, delays, spaces, `ref` frames, `group` tabs, and a hidden footbox.
#[test]
fn plantuml_events() {
    assert_eq!(
        BlockKind::Group.tab("retry [3 times]"),
        ("retry".to_owned(), "[3 times]".to_owned())
    );
    assert_eq!(
        BlockKind::Group.tab(""),
        ("group".to_owned(), String::new())
    );
    assert_eq!(
        BlockKind::Group.tab("[x]"),
        ("[x]".to_owned(), String::new())
    );
    assert_eq!(
        BlockKind::Alt.tab("ok"),
        ("alt".to_owned(), "[ok]".to_owned())
    );
    let d = Diagram::Sequence(with_plantuml_events());
    for charset in [Charset::Unicode, Charset::Ascii] {
        insta::assert_snapshot!(
            format!("plantuml_events_{charset:?}"),
            d.ascii(&Options::new(charset)).unwrap()
        );
    }
    let s = d.scene(&Approx, &Theme::LIGHT).unwrap();
    // Bands come in order, between the first and the second message.
    let ys: Vec<f32> = [
        "hi",
        "Phase two",
        "later",
        "retry",
        "[3 times]",
        "ref",
        "on",
    ]
    .iter()
    .map(|t| center(&s, t).y)
    .collect();
    assert!(ys.windows(2).all(|w| w[0] <= w[1]), "{ys:?}");
    // No footers: each name is drawn once.
    let names = s
        .elements
        .iter()
        .filter(|e| matches!(&e.primitive, Primitive::Text { text, .. } if text == "A"))
        .count();
    assert_eq!(names, 1);
    // The separator's rule spans the diagram.
    let spans = s.elements.iter().any(|e| match &e.primitive {
        Primitive::Path { segments, .. } => {
            let xs: Vec<f32> = segments
                .iter()
                .filter_map(|g| match g {
                    sirene_core::scene::Segment::Move(p) | sirene_core::scene::Segment::Line(p) => {
                        Some(p.x)
                    }
                    _ => None,
                })
                .collect();
            xs.len() == 2 && (xs[1] - xs[0]).abs() >= s.width - 2.0 * 16.0 - 0.5
        }
        _ => false,
    });
    assert!(spans);
    // A wide separator label widens the diagram.
    let mut wide = with_plantuml_events();
    wide.events[1] = Event::Separator("a separator label much wider than the columns".to_owned());
    let w = Diagram::Sequence(wide)
        .scene(&Approx, &Theme::LIGHT)
        .unwrap();
    assert!(w.width > s.width);
}

#[test]
fn ascii_drawing() {
    let out = diagram::lower("sequenceDiagram\n  A->>B: hi\n  B-->>A: yo\n")
        .diagram
        .ascii(&Options::new(Charset::Unicode))
        .unwrap();
    assert_eq!(
        out,
        "┌───┐   ┌───┐\n\
         │ A │   │ B │\n\
         └─┬─┘   └─┬─┘\n\
         \x20 │       │\n\
         \x20 │  hi   │\n\
         \x20 ├──────►│\n\
         \x20 │       │\n\
         \x20 │  yo   │\n\
         \x20 │◄┄┄┄┄┄┄┤\n\
         \x20 │       │\n\
         ┌─┴─┐   ┌─┴─┐\n\
         │ A │   │ B │\n\
         └───┘   └───┘\n"
    );
}
