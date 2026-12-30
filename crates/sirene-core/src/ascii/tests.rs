use super::*;
use crate::flowchart;

fn draw(src: &str) -> String {
    render(&flowchart::parse(src).lower().flowchart, &Options::UNICODE).unwrap()
}

fn draw_ascii(src: &str) -> String {
    render(
        &flowchart::parse(src).lower().flowchart,
        &Options {
            charset: Charset::Ascii,
        },
    )
    .unwrap()
}

/// Expected output from its rows.
fn rows(rows: &[&str]) -> String {
    let mut s = rows.join("\n");
    s.push('\n');
    s
}

#[test]
fn single_edge() {
    assert_eq!(
        draw("flowchart TD\nA --> B\n"),
        rows(&[
            "┌───┐", //
            "│ A │",
            "└─┬─┘",
            "  │",
            "  ▼",
            "┌───┐",
            "│ B │",
            "└───┘",
        ])
    );
}

#[test]
fn empty_diagram() {
    assert_eq!(draw("flowchart\n"), "");
    assert_eq!(draw("---\ntitle: Only\n---\nflowchart\n"), "Only\n\n");
}

/// A blank title prints no line, and a title's own padding is not printed (ASCIIR-1).
#[test]
fn blank_titles() {
    let plain = draw("flowchart LR\nA --> B\n");
    let mut c = flowchart::parse("flowchart LR\nA --> B\n")
        .lower()
        .flowchart;
    for blank in ["", " ", "\t \n"] {
        c.title = Some(blank.into());
        assert_eq!(render(&c, &Options::UNICODE).unwrap(), plain, "{blank:?}");
    }
    c.title = Some("  T  ".into());
    assert_eq!(
        render(&c, &Options::UNICODE).unwrap(),
        format!("      T\n\n{plain}")
    );
}

#[test]
fn title_is_centered() {
    assert_eq!(
        draw("---\ntitle: T\n---\nflowchart LR\nA --> B\n"),
        rows(&[
            "      T",
            "",
            "┌───┐    ┌───┐",
            "│ A ├───►│ B │",
            "└───┘    └───┘",
        ])
    );
}

#[test]
fn arrowheads_and_strokes() {
    let src = "flowchart TD\nA <--> B\nC x==x D\nE o-.-o F\nG --- H\n";
    assert_eq!(
        draw(src),
        rows(&[
            "┌───┐   ┌───┐   ┌───┐   ┌───┐",
            "│ A │   │ C │   │ E │   │ G │",
            "└───┘   └───┘   └───┘   └─┬─┘",
            "  ▲       x       o       │",
            "  ▼       x       o       │",
            "┌───┐   ┌───┐   ┌───┐   ┌─┴─┐",
            "│ B │   │ D │   │ F │   │ H │",
            "└───┘   └───┘   └───┘   └───┘",
        ])
    );
    assert_eq!(
        draw_ascii(src),
        rows(&[
            "+---+   +---+   +---+   +---+",
            "| A |   | C |   | E |   | G |",
            "+---+   +---+   +---+   +-+-+",
            "  ^       x       o       |",
            "  v       x       o       |",
            "+---+   +---+   +---+   +-+-+",
            "| B |   | D |   | F |   | H |",
            "+---+   +---+   +---+   +---+",
        ])
    );
}

#[test]
fn directions() {
    assert_eq!(
        draw("flowchart BT\nA --> B\n"),
        rows(&[
            "┌───┐", //
            "│ B │",
            "└───┘",
            "  ▲",
            "  │",
            "┌─┴─┐",
            "│ A │",
            "└───┘",
        ])
    );
    assert_eq!(
        draw("flowchart RL\nA --> B\n"),
        rows(&[
            "┌───┐    ┌───┐", //
            "│ B │◄───┤ A │",
            "└───┘    └───┘",
        ])
    );
}

#[test]
fn invisible_edges_are_not_drawn() {
    assert_eq!(
        draw("flowchart LR\nA ~~~|hidden| B\n"),
        rows(&[
            "┌───┐          ┌───┐", //
            "│ A │          │ B │",
            "└───┘          └───┘",
        ])
    );
}

#[test]
fn edge_labels() {
    assert_eq!(
        draw("flowchart TD\nA -->|two<br>lines| B\n"),
        rows(&[
            "┌───┐", //
            "│ A │",
            "└─┬─┘",
            "  │",
            " two",
            "lines",
            "  ▼",
            "┌───┐",
            "│ B │",
            "└───┘",
        ])
    );
    assert_eq!(
        draw("flowchart LR\nA -- yes --> B\n"),
        rows(&[
            "┌───┐       ┌───┐", //
            "│ A ├──yes─►│ B │",
            "└───┘       └───┘",
        ])
    );
}

#[test]
fn self_loops() {
    assert_eq!(
        draw("flowchart TD\nA --> A\n"),
        rows(&[
            "┌───┬─┐", //
            "│ A │ │",
            "└───┘◄┘",
        ])
    );
    assert_eq!(
        draw("flowchart LR\nA -->|again| A\n"),
        rows(&[
            "┌───┐", //
            "│ A │",
            "├───┘",
            "│   ▲",
            "└───┘",
            "",
            "again",
        ])
    );
}

/// The loops of one item are drawn one after another, each with its label (LAYOUT-9).
#[test]
fn several_self_loops() {
    assert_eq!(
        draw("flowchart TD\nA -->|tick| A\nA -->|tock| A\n"),
        rows(&[
            "┌───┬─┐",
            "│   │ │ tick",
            "│   │◄┘",
            "│ A │",
            "│   ├─┐",
            "│   │ │ tock",
            "└───┘◄┘",
        ])
    );
    assert_eq!(
        draw("flowchart LR\nA -->|tick| A\nA -->|tock| A\n"),
        rows(&[
            "┌────────┐",
            "│   A    │",
            "├─────┬──┘",
            "│ ▲   │ ▲",
            "└─┘   └─┘",
            "",
            "tick  tock",
        ])
    );
    // A subgraph grows for them, also when its own direction differs from the chart's.
    assert_eq!(
        draw("flowchart TD\nsubgraph g\nx\nend\ng -->|one| g\ng -->|two| g\n"),
        rows(&[
            "┌── g ──┬─┐",
            "│       │ │ one",
            "│ ┌───┐ │◄┘",
            "│ │ x │ │",
            "│ └───┘ ├─┐",
            "│       │ │ two",
            "└───────┘◄┘",
        ])
    );
    assert_eq!(
        draw("flowchart LR\nsubgraph g\ndirection TB\nx\nend\ng -->|first| g\ng -->|second| g\n"),
        rows(&[
            "┌──── g ────┐",
            "│           │",
            "│   ┌───┐   │",
            "│   │ x │   │",
            "│   └───┘   │",
            "│           │",
            "└┬──────┬───┘",
            " │ ▲    │ ▲",
            " └─┘    └─┘",
            "",
            "first  second",
        ])
    );
}

/// The labels at a loop's ends are inside it (LAYOUT-9).
#[test]
fn self_loop_end_labels() {
    let text = |src: &str| {
        crate::diagram::lower(src)
            .ascii(&Options::UNICODE)
            .expect("drawing")
    };
    assert_eq!(
        text("classDiagram\nNode \"1\" --> \"0..1\" Node : next\n"),
        rows(&[
            "┌──────┬────┐",
            "│      │1   │",
            "│ Node │    │ next",
            "│      │0..1│",
            "└──────┘◄───┘",
        ])
    );
    assert_eq!(
        text("classDiagram\ndirection LR\nNode \"1\" --> \"0..*\" Node : next\n"),
        rows(&[
            "┌──────┐",
            "│ Node │",
            "├──────┘",
            "│1 0..*▲",
            "└──────┘",
            "",
            "  next",
        ])
    );
}

#[test]
fn shapes_top_down() {
    assert_eq!(
        draw("flowchart TD\nA[[sub]] --> B[(db)] --> C@{ shape: text, label: plain }\n"),
        rows(&[
            "┌┬─────┬┐",
            "││ sub ││",
            "└┴──┬──┴┘",
            "    │",
            "    ▼",
            " ╭────╮",
            " ├────┤",
            " │ db │",
            " ╰──┬─╯",
            "    │",
            "    ▼",
            "  plain",
        ])
    );
    assert_eq!(
        draw_ascii("flowchart TD\nA(((dbl))) --> B([pill]) --> C{{hex}}\n"),
        rows(&[
            " +=====+",
            " | dbl |",
            " +==+==+",
            "    |",
            "    v",
            ".------.",
            "( pill )",
            "'---+--'",
            "    |",
            "    v",
            " /-----\\",
            " < hex >",
            " \\-----/",
        ])
    );
}

#[test]
fn markdown_and_wide_labels() {
    assert_eq!(
        draw("flowchart TD\nA[\"`**bold** *it*`\"] --> B[日本]\n"),
        rows(&[
            "┌─────────┐",
            "│ bold it │",
            "└────┬────┘",
            "     │",
            "     ▼",
            " ┌──────┐",
            " │ 日本 │",
            " └──────┘",
        ])
    );
}

/// A chain through titled subgraphs runs straight down: the titles give way to the border
/// ports, so the subgraphs do not drift sideways one after another.
#[test]
fn subgraph_chain_stays_straight() {
    let mut src = String::from("flowchart TD\n");
    for i in 0..20 {
        src.push_str(&format!(
            "subgraph s{i}\na{i} --> b{i}\nend\nb{i} --> a{}\n",
            i + 1
        ));
    }
    let out = draw(&src);
    let widest = out.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    assert!(widest <= 16, "{out}");
    // No jogs: every edge is a straight run down.
    assert!(!out.contains("└┐") && !out.contains("┌┘"), "{out}");
}

#[test]
fn clusters_and_crossing_edges() {
    // The title keeps clear of the edge crossing the top border.
    assert_eq!(
        draw("flowchart TD\nA --> B\nsubgraph S [Group]\nB --> C\nend\nC --> D\nA --> S\n"),
        rows(&[
            "  ┌───┐",
            "  │ A │",
            "  └┬─┬┘",
            "   │ │",
            "   └┐│",
            "    ││",
            "    │▼",
            "┌───┼──── Group ─┐",
            "│   ▼            │",
            "│ ┌───┐          │",
            "│ │ B │          │",
            "│ └─┬─┘          │",
            "│   │            │",
            "│   ▼            │",
            "│ ┌───┐          │",
            "│ │ C │          │",
            "│ └─┬─┘          │",
            "│   │            │",
            "└───┼────────────┘",
            "    │",
            "    ▼",
            "  ┌───┐",
            "  │ D │",
            "  └───┘",
        ])
    );
}

#[test]
fn clusters_with_edges_inherit_direction() {
    // Edges to the subgraph itself keep its `direction LR` (LAYOUT-3).
    assert_eq!(
        draw("flowchart TD\nsubgraph S\ndirection LR\nA --> B\nend\nX --> S\nS --> Y\n"),
        rows(&[
            "        ┌───┐",
            "        │ X │",
            "        └─┬─┘",
            "          │",
            "          ▼",
            "┌─ S ──────────────┐",
            "│  ┌───┐    ┌───┐  │",
            "│  │ A ├───►│ B │  │",
            "│  └───┘    └───┘  │",
            "└─────────┬────────┘",
            "          │",
            "          ▼",
            "        ┌───┐",
            "        │ Y │",
            "        └───┘",
        ])
    );
    // `direction LR` is ignored because an edge reaches a node inside the subgraph from outside.
    let out = draw("flowchart TD\nsubgraph S\ndirection LR\nA --> B\nend\nX --> A\nB --> Y\n");
    assert!(!out.contains("│ A ├"), "{out}");
}

#[test]
fn isolated_clusters_keep_their_direction() {
    assert_eq!(
        draw("flowchart TD\nsubgraph S\ndirection LR\nA --> B\nend\n"),
        rows(&[
            "┌─ S ──────────────┐",
            "│  ┌───┐    ┌───┐  │",
            "│  │ A ├───►│ B │  │",
            "│  └───┘    └───┘  │",
            "└──────────────────┘",
        ])
    );
}

#[test]
fn edge_to_own_cluster_is_not_drawn() {
    assert_eq!(
        draw("flowchart TD\nsubgraph S\nA\nend\nA --> S\n"),
        rows(&[
            "┌── S ──┐",
            "│       │",
            "│ ┌───┐ │",
            "│ │ A │ │",
            "│ └───┘ │",
            "│       │",
            "└───────┘",
        ])
    );
}

#[test]
fn edge_paths_outside_the_layout_contract() {
    let chart = flowchart::parse("flowchart\nA --> B\n").lower().flowchart;
    let e = &chart.edges[0];
    let far = Rect::new(9, 9, 1, 1);
    let line = [Point::new(0, 0), Point::new(5, 0)];
    let mut canvas = Canvas::new(6, 1);
    // Entirely inside the source, entirely inside the target, or source and target overlapping.
    let (box_, far) = (|r| (r, false), (far, false));
    draw_edge(
        &mut canvas,
        e,
        &line,
        box_(Rect::new(0, 0, 6, 1)),
        far,
        None,
    );
    draw_edge(
        &mut canvas,
        e,
        &line,
        far,
        box_(Rect::new(0, 0, 6, 1)),
        None,
    );
    draw_edge(
        &mut canvas,
        e,
        &line,
        box_(Rect::new(0, 0, 4, 1)),
        box_(Rect::new(2, 0, 4, 1)),
        None,
    );
    assert_eq!(canvas.render(Charset::Unicode), "\n");
    // Ends outside both endpoints: drawn, without an arrowhead.
    draw_edge(&mut canvas, e, &line, far, far, None);
    assert_eq!(canvas.render(Charset::Unicode), "──────\n");
}

#[test]
fn paths_off_the_canvas_keep_only_corners() {
    let p = Point::new;
    // On the canvas, every cell.
    assert_eq!(
        cells(&[p(0, 0), p(2, 0), p(2, 1)], 4, 4),
        [p(0, 0), p(1, 0), p(2, 0), p(2, 1)]
    );
    // A long run across a small canvas: the cells within one of it, and its end.
    let run = cells(&[p(-1_000_000, 1), p(1_000_000, 1)], 3, 3);
    assert_eq!(run.len(), 1 + 5 + 1);
    assert_eq!(&run[1..6], [p(-1, 1), p(0, 1), p(1, 1), p(2, 1), p(3, 1)]);
    assert_eq!(run[6], p(1_000_000, 1));
    // A run that never comes near: its ends only; a run back toward it.
    assert_eq!(cells(&[p(0, 50), p(9, 50)], 3, 3), [p(0, 50), p(9, 50)]);
    assert_eq!(
        cells(&[p(0, 9), p(0, 2)], 3, 3),
        [p(0, 9), p(0, 3), p(0, 2)]
    );
    // Extreme coordinates do not overflow.
    let far = cells(&[p(i32::MIN, 0), p(i32::MAX, 0)], 2, 2);
    assert_eq!(far.len(), 1 + 4 + 1);
    // Drawn through the canvas, a far path shows only its visible part.
    let chart = flowchart::parse("flowchart\nA --- B\n").lower().flowchart;
    let away = (Rect::new(-1_000_000, 0, 1, 1), false);
    let mut canvas = Canvas::new(4, 1);
    let line = [p(-1_000_000, 0), p(1_000_000, 0)];
    draw_edge(
        &mut canvas,
        &chart.edges[0],
        &line,
        away,
        (Rect::new(1_000_000, 0, 1, 1), false),
        None,
    );
    assert_eq!(canvas.render(Charset::Unicode), "────\n");
}

#[test]
fn control_characters_become_spaces() {
    let mut chart = flowchart::parse("flowchart\nA\n").lower().flowchart;
    chart.nodes[0].label = Label::plain("a\tb");
    assert_eq!(
        render(&chart, &Options::UNICODE).unwrap(),
        "┌─────┐\n│ a b │\n└─────┘\n"
    );
}

/// Control characters in labels of every kind leave the drawing as spaces, one column each, so
/// a label cannot send terminal escape sequences and tabs keep columns lined up (ASCIIR-2).
#[test]
fn control_characters_never_reach_the_output() {
    for src in [
        "pie\n  \"\u{1b}]0;pwned\u{7}\u{1b}[31mred\" : 1\n  \"b\" : 2\n",
        "mindmap\n  root\n    \u{1b}[31mred\u{9b}x\n",
        "journey\n  section S\n    a\u{7f}b: 5: Me\n",
    ] {
        let lowered = crate::diagram::lower(src);
        for options in [Options::ASCII, Options::UNICODE] {
            let out = lowered.ascii(&options).unwrap();
            assert!(!out.chars().any(|c| c != '\n' && c.is_control()), "{out:?}");
        }
    }
    // A tab is one column, as measured, so the bars stay lined up.
    let out = crate::diagram::lower("pie\n  \"a\tb\" : 1\n  \"abc\" : 1\n")
        .ascii(&Options::ASCII)
        .unwrap();
    let bars: Vec<_> = out.lines().map(|l| l.find('#')).collect();
    assert_eq!(bars.len(), 2, "{out}");
    assert_eq!(bars[0], bars[1], "{out}");
    assert!(out.contains("a b"), "{out}");
}

#[test]
fn sanitize_keeps_line_breaks_and_marks() {
    assert_eq!(
        sanitize("a\tb\n\u{1b}[1m\u{85}\u{7f}e\u{301}\n".into()),
        "a b\n [1m  e\u{301}\n"
    );
    let plain = "┌─┐\nok\n".to_owned();
    assert_eq!(sanitize(plain.clone()), plain);
    assert_eq!(cell_width('\t'), 1);
    assert_eq!(cell_width('\n'), 0);
    assert_eq!(cell_width('\u{301}'), 0);
    assert_eq!(width("a\tb"), 3);
}

/// Combining marks in a node label stay on their characters (ASCIIR-2).
#[test]
fn combining_marks_are_kept_in_labels() {
    let marked = "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}";
    let out = draw_ascii(&format!("flowchart LR\n  A[{marked}] --> B[Cafe\u{301}]\n"));
    assert!(out.contains(marked), "{out}");
    assert!(out.contains("Cafe\u{301}"), "{out}");
    // The marks take no columns: without them, the drawing is the one of the bare label.
    let bare = draw_ascii("flowchart LR\n  A[\u{928}\u{92e}\u{938}\u{924}] --> B[Cafe]\n");
    let stripped: String = out
        .chars()
        .filter(|c| !matches!(c, '\u{301}' | '\u{94d}' | '\u{947}'))
        .collect();
    assert_eq!(stripped, bare);
}

/// `rows` gives every line's middle at once, as `row` gives them one by one: titled and
/// untitled tables, several sections, and rows holding formulas.
#[test]
fn rows_match_row_one_by_one() {
    let sources = [
        "@startjson\n{\"a\": 1, \"b\": [2, 3], \"c\": {\"d\": true}}\n@endjson\n",
        "@startyaml\nk:\n  - a\n  - b: 0\nm: n\n@endyaml\n",
        "classDiagram\n  class A {\n    +int x\n    +f() int\n  }\n  class B\n  A --> B\n",
        "classDiagram\n  class A {\n    +$$x^2$$ y\n    +z\n    +g() $$\\frac{a}{b}$$\n  }\n",
    ];
    for src in sources {
        let lowered = crate::diagram::lower(src);
        let chart = lowered.diagram.graph().expect("a graph model");
        assert!(chart.nodes.iter().any(|n| !n.sections.is_empty()), "{src}");
        for charset in [Charset::Ascii, Charset::Unicode] {
            let cells = Rows::new(charset);
            let measure = CellsIn(&cells);
            for node in &chart.nodes {
                let all = measure.rows(node).expect("rows");
                let one: Vec<i32> = (0..all.len() + 2)
                    .map_while(|k| measure.row(node, k))
                    .collect();
                assert_eq!(all, one, "{src} {}", node.id);
            }
        }
    }
}

/// The default options draw printable ASCII, as `sirene ascii` does; `UNICODE` draws box-drawing
/// characters, as `sirene text` does.
#[test]
fn default_options_are_ascii() {
    assert_eq!(Options::default(), Options::ASCII);
    assert_eq!(Charset::default(), Charset::Ascii);
    let lowered = crate::diagram::lower("flowchart LR\n  A --> B\n");
    let plain = lowered.ascii(&Options::default()).unwrap();
    assert!(plain.is_ascii(), "{plain}");
    let boxed = lowered.ascii(&Options::UNICODE).unwrap();
    assert!(boxed.contains('\u{250c}'), "{boxed}");
}
