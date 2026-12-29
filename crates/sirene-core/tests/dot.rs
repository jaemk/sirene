//! Graphviz DOT (DOT-*): the fixture corpus with its diagnostics and drawings (LANGS-6), and
//! the graph model each construct lowers to.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use sirene_core::ascii::{self, Charset, Options};
use sirene_core::diagram::{self, Kind, Lowered};
use sirene_core::flowchart::{
    Align, Arrow, Compass, Direction, EdgeOrder, Flowchart, RankEnd, Row, Shape, Stroke,
};
use sirene_core::scene::{Approx, Color, Owner, Primitive, Scene, Segment, Theme};
use sirene_core::{Severity, dot};

fn fixtures(dir: &str) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dot");
    let mut out: Vec<(String, String)> = fs::read_dir(root.join(dir))
        .expect("fixture dir exists")
        .map(|e| e.expect("readable entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "dot"))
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
            assert_eq!(dot::parse(&src).syntax().to_string(), src, "{name}");
            assert_eq!(Kind::of(&src), Kind::Dot, "{name}");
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
        let chart = diagram::lower(&src).diagram.into_graph();
        let out = ascii::render(&chart, &Options::new(Charset::Ascii)).unwrap();
        insta::assert_snapshot!(format!("ascii__{name}"), out, &src);
    }
}

fn lowered(src: &str) -> (Flowchart, Vec<(Severity, String)>) {
    let lowered = diagram::lower(src);
    let d = lowered
        .diagnostics
        .iter()
        .map(|d| (d.severity, d.message.clone()))
        .collect();
    (lowered.diagram.into_graph(), d)
}

fn chart(src: &str) -> Flowchart {
    let (c, d) = lowered(src);
    assert!(d.is_empty(), "{d:?}\n{src}");
    c
}

fn style<'a>(styles: &'a [sirene_core::flowchart::Style], property: &str) -> Option<&'a str> {
    styles
        .iter()
        .rev()
        .find(|s| s.property == property)
        .map(|s| s.value.as_str())
}

/// LANGS-1: a DOT header is DOT, whatever the case; Mermaid's `graph TD` is not.
#[test]
fn detection() {
    assert_eq!(Kind::of("digraph { a }"), Kind::Dot);
    assert_eq!(Kind::of("/* c */\nSTRICT DiGraph \"g\" {}"), Kind::Dot);
    assert_eq!(Kind::of("graph TD\n  A --> B\n"), Kind::Flowchart);
    assert_eq!(Kind::of("graph\n"), Kind::Flowchart);
}

/// DOT-2: nodes in first-mention order, labeled by their ID or `label` with its escapes; edge
/// chains; arrows in a digraph and none in a graph.
#[test]
fn nodes_and_edges() {
    let c = chart(
        "digraph G {\n  a -> b -> c\n  b [label=\"\\N of \\G\\nline\"]\n  \"x y\" -> a [label=\"\\E\"]\n}\n",
    );
    let ids: Vec<&str> = c.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c", "x y"]);
    assert_eq!(c.nodes[1].label.text, "b of G\nline");
    assert_eq!(c.nodes[0].shape, Shape::Ellipse);
    let ends: Vec<_> = c
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str(), e.start, e.end))
        .collect();
    assert_eq!(
        ends,
        [
            ("a", "b", None, Some(Arrow::Point)),
            ("b", "c", None, Some(Arrow::Point)),
            ("x y", "a", None, Some(Arrow::Point)),
        ]
    );
    assert_eq!(c.edges[2].label.as_ref().unwrap().text, "x y->a");

    let c = chart("graph { a -- b }");
    assert_eq!((c.edges[0].start, c.edges[0].end), (None, None));
}

/// DOT-2: `node` and `edge` defaults apply to later statements in their scope only.
#[test]
fn defaults() {
    let c = chart(
        "digraph {\n  a\n  node [shape=box]\n  b\n  { node [shape=circle]; c; edge [style=dashed]; c -> d }\n  e\n  a -> e\n}\n",
    );
    let shapes: Vec<Shape> = c.nodes.iter().map(|n| n.shape).collect();
    assert_eq!(
        shapes,
        [
            Shape::Ellipse,
            Shape::Rect,
            Shape::Circle,
            Shape::Circle,
            Shape::Rect
        ]
    );
    let strokes: Vec<Stroke> = c.edges.iter().map(|e| e.stroke).collect();
    assert_eq!(strokes, [Stroke::Dotted, Stroke::Normal]);
}

/// DOT-2: an edge to a subgraph joins every node in it; `strict` merges repeated edges.
#[test]
fn subgraph_operands_and_strict() {
    let c = chart("digraph { a -> {b c} -> d }");
    let pairs: Vec<_> = c
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str()))
        .collect();
    assert_eq!(pairs, [("a", "b"), ("a", "c"), ("b", "d"), ("c", "d")]);

    let c = chart("strict graph { a -- b; b -- a [color=red]; a -- c }");
    assert_eq!(c.edges.len(), 2);
    assert_eq!(style(&c.edges[0].styles, "stroke"), Some("#ff0000"));
    let c = chart("strict digraph { a -> b; b -> a }");
    assert_eq!(c.edges.len(), 2);
}

/// DOT-2, DOT-3: `cluster` subgraphs are titled clusters with their colors, nested as in the
/// source; other subgraphs draw nothing.
#[test]
fn clusters() {
    let c = chart(
        "digraph {\n  subgraph cluster_a {\n    label=\"A\"; style=filled; fillcolor=lightblue; pencolor=red\n    x\n    subgraph cluster_b { y }\n  }\n  subgraph plain { z }\n  x -> z\n}\n",
    );
    let subs: Vec<_> = c
        .subgraphs
        .iter()
        .map(|s| (s.id.as_str(), s.title.text.as_str(), s.members.clone()))
        .collect();
    assert_eq!(
        subs,
        [
            (
                "cluster_a",
                "A",
                vec!["x".to_owned(), "cluster_b".to_owned()]
            ),
            // Set in `cluster_a` before `cluster_b`, so inherited as in Graphviz.
            ("cluster_b", "A", vec!["y".to_owned()]),
        ]
    );
    assert_eq!(style(&c.subgraphs[0].styles, "fill"), Some("#add8e6"));
    assert_eq!(style(&c.subgraphs[0].styles, "stroke"), Some("#ff0000"));
}

/// DOT-2: a cluster starts with the graph attributes set around it before it, by `a=b` or
/// `graph [...]`, in clusters and plain subgraphs alike; later ones and its own override them.
#[test]
fn cluster_inherits_graph_attributes() {
    let c = chart(
        "digraph {\n  subgraph cluster_before { a }\n  label=\"T\"; graph [pencolor=red]\n  subgraph cluster_after { b }\n  subgraph cluster_own { label=\"own\"; c }\n  subgraph { pencolor=blue; subgraph cluster_inner { d } }\n  pencolor=green\n}\n",
    );
    let got: Vec<_> = c
        .subgraphs
        .iter()
        .map(|s| {
            (
                s.id.as_str(),
                s.title.text.as_str(),
                style(&s.styles, "stroke"),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("cluster_before", "", None),
            ("cluster_after", "T", Some("#ff0000")),
            ("cluster_own", "own", Some("#ff0000")),
            ("cluster_inner", "T", Some("#0000ff")),
        ]
    );
    assert_eq!(c.title.as_deref(), Some("T"));
}

/// DOT-2: a node is a member of the innermost cluster that mentions it, wherever it is
/// mentioned first or last.
#[test]
fn cluster_membership() {
    let c = chart(
        "digraph {\n  x; y\n  subgraph cluster_a {\n    x; z\n    subgraph cluster_b { x; y }\n    y\n  }\n  subgraph cluster_c { z; w }\n  x -> y\n}\n",
    );
    let members: Vec<_> = c
        .subgraphs
        .iter()
        .map(|s| (s.id.as_str(), s.members.join(" ")))
        .collect();
    assert_eq!(
        members,
        [
            ("cluster_a", "z cluster_b".to_owned()),
            ("cluster_b", "x y".to_owned()),
            ("cluster_c", "w".to_owned()),
        ]
    );
}

/// DOT-2: Graphviz names nodes and subgraphs apart; a cluster named as a node is renamed.
#[test]
fn cluster_named_as_a_node() {
    let c = chart("digraph { subgraph cluster_a { cluster_a -> cluster_a_ } }");
    let ids: Vec<&str> = c.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["cluster_a", "cluster_a_"]);
    assert_eq!(c.subgraphs[0].id, "cluster_a__");
    assert_eq!(c.subgraphs[0].members, ["cluster_a", "cluster_a_"]);
}

/// DOT-3: a cluster's `bgcolor` fills it; `style=filled` fills with `fillcolor`, then `color`,
/// then `bgcolor`. A node has neither `bgcolor` nor `pencolor`.
#[test]
fn cluster_fills() {
    let c = chart(
        "digraph {\n  subgraph cluster_a { bgcolor=yellow; a }\n  subgraph cluster_b { style=filled; bgcolor=yellow; color=red; b }\n  subgraph cluster_c { style=filled; bgcolor=yellow; c }\n  subgraph cluster_d { style=filled; d }\n}\n",
    );
    let fills: Vec<_> = c
        .subgraphs
        .iter()
        .map(|s| (style(&s.styles, "fill"), style(&s.styles, "stroke")))
        .collect();
    assert_eq!(
        fills,
        [
            (Some("#ffff00"), None),
            (Some("#ff0000"), Some("#ff0000")),
            (Some("#ffff00"), None),
            (Some("#d3d3d3"), None),
        ]
    );
    let (c, d) = lowered("digraph { a [bgcolor=red, pencolor=blue] }");
    assert!(c.nodes[0].styles.is_empty(), "{:?}", c.nodes[0].styles);
    assert_eq!(d.len(), 2, "{d:?}");
}

/// DOT-2: the escapes in a name are read where the name is a label.
#[test]
fn names_in_labels() {
    let c = chart(
        "digraph \"G\\nH\" {\n  \"a\\nb\" -> c [label=\"\\T to \\H\"]\n  d [label=\"\\\\N is \\N\"]\n  label=\"\\G\"\n}\n",
    );
    assert_eq!(c.nodes[0].id, "a\\nb");
    assert_eq!(c.nodes[0].label.text, "a\nb");
    assert_eq!(c.edges[0].label.as_ref().unwrap().text, "a\nb to c");
    assert_eq!(c.nodes[2].label.text, "\\N is d");
    assert_eq!(c.title.as_deref(), Some("G\nH"));
}

/// Every text of a scene, with its size, color, and whether it is bold.
fn texts(scene: &Scene) -> Vec<(String, f32, Color, bool)> {
    (scene.elements.iter())
        .filter_map(|e| match &e.primitive {
            Primitive::Text {
                text,
                size,
                color,
                style,
                ..
            } => Some((text.clone(), *size, *color, style.bold)),
            _ => None,
        })
        .collect()
}

/// DOT-3: the styles in an HTML label are drawn, in the label of a node, an edge, and a cluster,
/// and in a table's cells.
#[test]
fn html_label_styles() {
    let html = "<<b>Bold</b> <font color=\"red\" point-size=\"24\">big</font><br/><u>under</u>>";
    let red = Color::rgb(0xff0000);
    for src in [
        format!("digraph {{ a [label={html}] }}"),
        format!("digraph {{ a [xlabel={html}] }}"),
        format!("digraph {{ a -> b [label={html}] }}"),
        format!("digraph {{ a -> b [headlabel={html}] }}"),
        format!("digraph {{ subgraph cluster_c {{ label={html}; a }} }}"),
        format!("digraph {{ a [label=<<table><tr><td>{}</td></tr></table>>] }}", &html[1..html.len() - 1]),
        "digraph { a [label=<<table><tr><td>t</td></tr><tr><td><b>Bold</b></td><td><u>under</u> <font point-size=\"24\" color=\"red\">big</font></td></tr></table>>] }".to_owned(),
    ] {
        let lowered = diagram::lower(&src);
        assert_eq!(lowered.diagnostics, [], "{src}");
        let scene = lowered.scene(&Approx, &Theme::LIGHT).unwrap();
        let texts = texts(&scene);
        let find = |t: &str| texts.iter().find(|r| r.0 == t).unwrap_or_else(|| panic!("{src}\n{texts:?}"));
        assert!(find("Bold").3, "{src}");
        assert_eq!((find("big").1, find("big").2), (24.0, red), "{src}");
        assert!(!find("under").3, "{src}");
        let text = lowered.ascii(&Options::ASCII).unwrap();
        for word in ["Bold", "big", "under"] {
            assert!(text.contains(word), "{src}\n{text}");
        }
    }
    // A larger text makes the node taller.
    let height = |label: &str| {
        let lowered = diagram::lower(&format!("digraph {{ a [shape=box, label=<{label}>] }}"));
        lowered.scene(&Approx, &Theme::LIGHT).unwrap().height
    };
    assert!(height("<font point-size=\"40\">x</font>") > height("x"));
    assert_eq!(height("<b>x</b>"), height("x"));
}

/// DOT-3: an HTML label is drawn as its text, a line per `<br/>` and per table row.
#[test]
fn html_labels() {
    let (c, d) = lowered(
        "digraph {\n  a [label=<<table>\n    <tr><td>x</td><td>y &amp; z</td></tr>\n    <tr><td>w</td></tr>\n  </table>>]\n  b [label=<one<br/>two>]\n  a -> b [label=<<i>e</i>>]\n}\n",
    );
    assert_eq!(d, []);
    // A table is compartments: the first row the title, the others rows of cells.
    assert_eq!(c.nodes[0].label.text, "x y & z");
    assert_eq!(c.nodes[0].sections, [vec![Row::plain("w")]]);
    assert_eq!(c.nodes[1].label.text, "one\ntwo");
    assert_eq!(c.edges[0].label.as_ref().unwrap().text, "e");
}

/// DOT-3: an HTML table label is compartments: `<HR/>` starts a section, a row's cells are
/// columns, a nested table is text, and a cell's `PORT` is a record port (DOT-2).
#[test]
fn html_tables() {
    let src = "digraph { rankdir=LR
      t [shape=plaintext, label=<<TABLE BORDER=\"0\">
        <TR><TD COLSPAN=\"2\"><B>users</B></TD></TR>
        <TR><TD PORT=\"id\">id</TD><TD>int</TD></TR>
        <TR><TD port='name'>name</TD><TD>text</TD></TR>
        <HR/>
        <TR><TD PORT=pk><TABLE><TR><TD>pk</TD></TR><TR><TD>id</TD></TR></TABLE></TD></TR>
      </TABLE>>]
      a -> t:name; b -> t:pk; t:id -> c }";
    let c = chart(src);
    let t = &c.nodes[0];
    assert_eq!(t.shape, Shape::Rect);
    assert_eq!(t.label.text, "users");
    let row = |cells: &[&str]| {
        let mut row = Row::default();
        row.cells = cells.iter().map(|c| (*c).to_owned()).collect();
        row
    };
    assert_eq!(
        t.sections,
        [
            vec![row(&["id", "int"]), row(&["name", "text"])],
            vec![row(&["pk id"])],
        ]
    );
    let rows: Vec<_> = c.edges.iter().map(|e| e.rows).collect();
    assert_eq!(rows, [[None, Some(2)], [None, Some(3)], [Some(1), None]]);
    let out = ascii::render(&c, &Options::UNICODE).unwrap();
    let line = |text: &str| out.lines().find(|l| l.contains(text)).unwrap();
    for field in ["name", "pk id"] {
        assert!(line(field).contains('►'), "{field}\n{out}");
    }
    // Text around a table, or two tables, is drawn as text.
    let (c, d) = lowered("digraph { a [label=<x<table><tr><td>y</td></tr></table>>] }");
    assert_eq!(
        (c.nodes[0].label.text.as_str(), c.nodes[0].sections.len()),
        ("xy", 0)
    );
    let table = "a table is drawn as its text, unless it is all of a node's `label` and has its \
                 text in cells";
    assert_eq!(d, [(Severity::Warning, table.to_owned())]);
    // An image is lost wherever it is.
    let (c, d) = lowered(
        "digraph { a [label=<<TABLE><TR><TD><IMG SRC=\"x.png\"/></TD><TD>y</TD></TR></TABLE>>] }",
    );
    assert_eq!(c.nodes[0].label.text, "y");
    let image = "the images in HTML labels are not drawn";
    assert_eq!(d, [(Severity::Warning, image.to_owned())]);
}

/// DOT-3: a blank graph label is no title; `minlen` is a whole number of ranks from 1 to 10.
#[test]
fn blank_labels_and_lengths() {
    for src in [
        "digraph { label=\"\"; a }",
        "digraph { label=\" \\n \"; a }",
        "digraph { label=<<b> </b>>; a }",
    ] {
        let lowered = diagram::lower(src);
        let c = lowered.diagram.into_graph();
        assert_eq!(c.title, None, "{src}");
        let out = ascii::render(&c, &Options::UNICODE).unwrap();
        assert!(out.starts_with('╭'), "{src}\n{out}");
    }
    let c = chart(
        "digraph { a -> b [minlen=nan]; a -> c [minlen=99]; a -> d [minlen=\"-inf\"]; a -> e [minlen=2.6] }",
    );
    let lengths: Vec<u8> = c.edges.iter().map(|e| e.length).collect();
    assert_eq!(lengths, [1, 10, 0, 3]);
}

/// DOT-2: `rank=same` puts a subgraph's nodes in one rank, `constraint=false` leaves an edge
/// out of the ranking, and `minlen=0` lets an edge's ends share a rank.
#[test]
fn ranks() {
    let c = chart("digraph { a -> b; a -> c; { rank=same; b; c } b -> c }");
    assert_eq!(c.same_rank, [vec!["b".to_owned(), "c".to_owned()]]);
    let draw = |src: &str| ascii::render(&chart(src), &Options::UNICODE).unwrap();
    // b and c side by side, the edge between them straight.
    let out = draw("digraph { a -> b; a -> c; { rank=same; b; c } b -> c }");
    assert!(out.contains("( b ├──►( c )"), "{out}");
    // Every node mentioned in the subgraph, edges included, and rank set after them.
    let c = chart("digraph { subgraph s { x -> y; z; rank=same } }");
    assert_eq!(c.same_rank, [vec!["x", "y", "z"]]);
    let out = draw("digraph { subgraph s { x -> y; rank=same } }");
    assert!(out.contains("( x ├──►( y )"), "{out}");
    // An edge left out of the ranking, and one of length 0.
    for attr in [
        "constraint=false",
        "constraint=no",
        "constraint=0",
        "minlen=0",
    ] {
        let out = draw(&format!("digraph {{ x -> y [{attr}] }}"));
        assert!(out.contains("( x ├──►( y )"), "{attr}\n{out}");
    }
    let c = chart("digraph { x -> y [constraint=yes]; x -> z [constraint=false] }");
    let constraint: Vec<bool> = c.edges.iter().map(|e| e.constraint).collect();
    assert_eq!(constraint, [true, false]);
    // An edge against the ranks of the others runs upward.
    let out = draw("digraph { a -> b -> c; c -> a [constraint=false] }");
    let (a, c) = (out.find("( a )").unwrap(), out.find("( c )").unwrap());
    assert!(a < c, "{out}");
}

#[test]
fn rank_warnings() {
    let messages =
        |src: &str| -> Vec<String> { lowered(src).1.into_iter().map(|(_, m)| m).collect() };
    assert_eq!(
        messages("digraph { rank=same; a }"),
        ["`rank` applies to subgraphs; ignored on the graph"]
    );
    assert!(messages("digraph { { rank=min; a; b } }").is_empty());
    assert_eq!(
        messages("digraph { { rank=up; a; b } }"),
        ["unknown `rank` `up`: expected same, min, max, source, or sink"]
    );
    assert_eq!(
        messages("digraph { a -> b [constraint=maybe] }"),
        ["`constraint` `maybe` is not a boolean; read as true"]
    );
    assert!(
        lowered("digraph { { rank=up; a; b } }")
            .0
            .same_rank
            .is_empty()
    );
    assert_eq!(
        messages("digraph { subgraph cluster_p { a } { rank=same; a; b; c } }"),
        ["`rank=same` nodes in different clusters do not share a rank"]
    );
    assert_eq!(
        messages("digraph { subgraph cluster_p { a } { rank=sink; a; b } }"),
        ["`rank=sink` nodes in different clusters do not share a rank"]
    );
}

/// DOT-3: with `compound=true`, `lhead` and `ltail` end an edge at a cluster holding its head
/// or tail.
#[test]
fn compound_edges() {
    let src = |extra: &str, attrs: &str| {
        format!(
            "digraph {{ {extra} subgraph cluster_p {{ a; b }} subgraph cluster_q {{ c }} \
             a -> c [{attrs}] }}"
        )
    };
    let ends = |c: &Flowchart| (c.edges[0].from.clone(), c.edges[0].to.clone());
    let c = chart(&src("compound=true;", "lhead=cluster_q"));
    assert_eq!(ends(&c), ("a".into(), "cluster_q".into()));
    let c = chart(&src("compound=yes;", "ltail=cluster_p, lhead=cluster_q"));
    assert_eq!(ends(&c), ("cluster_p".into(), "cluster_q".into()));
    // The route runs from border to border.
    let out = ascii::render(&c, &Options::UNICODE).unwrap();
    assert!(out.contains("└───────┬───────┘"), "{out}");
    assert!(out.contains("▼\n    ┌───────┐"), "{out}");
    let messages = |src: &str| -> Vec<String> {
        let (c, d) = lowered(src);
        assert_eq!(ends(&c), ("a".into(), "c".into()), "{src}");
        d.into_iter().map(|(_, m)| m).collect()
    };
    assert_eq!(
        messages(&src("", "lhead=cluster_q")),
        ["`lhead` needs `compound=true` on the graph; ignored"]
    );
    assert_eq!(
        messages(&src("compound=true;", "lhead=cluster_z")),
        ["`lhead` `cluster_z` is not a cluster; ignored"]
    );
    assert_eq!(
        messages(&src("compound=true;", "ltail=cluster_q")),
        ["`ltail` `cluster_q` does not hold the edge's tail alone; ignored"]
    );
    assert_eq!(
        messages(&src("compound=false;", "lhead=cluster_q")),
        ["`lhead` needs `compound=true` on the graph; ignored"]
    );
}

/// DOT-3: `ordering=out` keeps a node's out-edges in source order along the rank below it, and
/// `ordering=in` its in-edges along the rank above.
#[test]
fn ordering() {
    let c = chart("digraph { ordering=out; a; b [ordering=in]; c [ordering=\"\"] }");
    assert_eq!(
        c.ordering,
        [
            ("a".to_owned(), EdgeOrder::Out),
            ("b".to_owned(), EdgeOrder::In)
        ]
    );
    let draw = |src: &str| ascii::render(&chart(src), &Options::UNICODE).unwrap();
    let before = |out: &str, x: &str, y: &str| {
        out.find(&format!("( {x} )")).unwrap() < out.find(&format!("( {y} )")).unwrap()
    };
    // Without `ordering`, c and b swap to untangle; with it, they keep source order.
    let src = "x -> b; a -> c; a -> b; y -> c";
    let out = draw(&format!("digraph {{ {src} }}"));
    assert!(before(&out, "b", "c"), "{out}");
    let out = draw(&format!("digraph {{ a [ordering=out]; {src} }}"));
    assert!(before(&out, "c", "b"), "{out}");
    // c -> a enters a left of b -> a, so c goes left of b.
    let src = "b -> x; c -> a; b -> a; c -> y";
    let out = draw(&format!("digraph {{ {src} }}"));
    assert!(before(&out, "b", "c") && !out.contains('┼'), "{out}");
    let out = draw(&format!("digraph {{ ordering=in; {src} }}"));
    assert!(before(&out, "c", "b") && !out.contains('┼'), "{out}");
    assert_eq!(
        lowered("digraph { ordering=up; a; b }").1,
        [(
            Severity::Warning,
            "unknown `ordering` `up`: expected out or in".to_owned()
        )]
    );
}

/// DOT-2: a compass port puts an edge's end toward that side of the node, along the rank.
#[test]
fn ports() {
    let c = lowered(
        "digraph { a:e -> b; a:p:SW -> c; a:_ -> d:n; a -> e [tailport=w, headport=\"p:se\"] }",
    )
    .0;
    let ports: Vec<_> = c.edges.iter().map(|e| e.ports).collect();
    use Compass::*;
    assert_eq!(
        ports,
        [
            [Some(East), None],
            [Some(SouthWest), None],
            [None, Some(North)],
            [Some(West), Some(SouthEast)],
        ]
    );
    // A node's port beats the attribute.
    let c = chart("digraph { a:e -> b [tailport=w] }");
    assert_eq!(c.edges[0].ports, [Some(East), None]);
    let draw = |src: &str| ascii::render(&chart(src), &Options::UNICODE).unwrap();
    // a's ports run west to east, whichever way b and c lie: ports in the order the edges
    // take anyway change nothing, and the other order swaps the ends.
    for (dir, first, last) in [
        ("TB", "w", "e"),
        ("BT", "w", "e"),
        ("LR", "n", "s"),
        ("RL", "n", "s"),
    ] {
        let plain = draw(&format!("digraph {{ rankdir={dir}; a -> b; a -> c }}"));
        let along = draw(&format!(
            "digraph {{ rankdir={dir}; a:{first} -> b; a:{last} -> c }}"
        ));
        let against = draw(&format!(
            "digraph {{ rankdir={dir}; a:{last} -> b; a:{first} -> c }}"
        ));
        assert_eq!(plain, along, "{dir}");
        assert_ne!(plain, against, "{dir}\n{against}");
    }
    let messages =
        |src: &str| -> Vec<String> { lowered(src).1.into_iter().map(|(_, m)| m).collect() };
    assert_eq!(
        messages("digraph { a:p:up -> b }"),
        [
            "`a` has no record port `p`; the edge joins the node",
            "unknown compass point `up`: expected n, ne, e, se, s, sw, w, nw, c, or _",
        ]
    );
    assert_eq!(
        messages("digraph { a -> b [headport=p] }"),
        ["`b` has no record port `p`; the edge joins the node"]
    );
}

/// DOT-2: a record port joins its field's line in a left-right graph.
#[test]
fn record_ports() {
    let src = |dir: &str| {
        format!(
            "digraph {{ rankdir={dir}; node [shape=record]
              s [label=\"<h> head|{{<x> one|<y> two}}|<n> three\"]
              t -> s:y; u -> s:h:w; v -> s [headport=n]; s:x -> w }}"
        )
    };
    let c = chart(&src("LR"));
    let rows: Vec<_> = c.edges.iter().map(|e| e.rows).collect();
    // `n` names a field here, not north.
    assert_eq!(
        rows,
        [
            [None, Some(2)],
            [None, Some(0)],
            [None, Some(3)],
            [Some(1), None]
        ]
    );
    assert_eq!(c.edges[1].ports, [None, Some(Compass::West)]);
    // Each edge reaches the box on its field's line.
    for dir in ["LR", "RL"] {
        let out = ascii::render(&chart(&src(dir)), &Options::UNICODE).unwrap();
        let line = |text: &str| out.lines().find(|l| l.contains(text)).unwrap();
        for field in ["head", "two", "three"] {
            assert!(line(field).contains(['►', '◄']), "{dir} {field}\n{out}");
        }
        assert!(line("one").contains('─'), "{dir}\n{out}");
    }
    // The scene too: in LR each edge's head, its rightmost point, is level with its field.
    let s = diagram::lower(&src("LR"))
        .diagram
        .scene(&Approx, &Theme::LIGHT)
        .unwrap();
    let text_y = |want: &str| {
        s.elements
            .iter()
            .find_map(|e| match &e.primitive {
                Primitive::Text { text, center, .. } if text == want => Some(center.y),
                _ => None,
            })
            .unwrap()
    };
    let head = |edge: usize| {
        s.elements
            .iter()
            .filter(|e| e.owner == Owner::Edge(edge))
            .flat_map(|e| match &e.primitive {
                Primitive::Path { segments, .. } => segments.clone(),
                _ => Vec::new(),
            })
            .filter_map(|seg| match seg {
                Segment::Move(p) | Segment::Line(p) => Some(p),
                _ => None,
            })
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap()
    };
    for (edge, field) in [(0, "two"), (1, "head"), (2, "three")] {
        let (y, want) = (head(edge).y, text_y(field));
        assert!((y - want).abs() <= 3.0, "{field}: {y} vs {want}");
    }
    // In a top-down graph the fields lie across, and an edge joins its field's middle.
    assert_eq!(lowered(&src("TB")).1, []);
    let out = ascii::render(&chart(&src("TB")), &Options::UNICODE).unwrap();
    let column = |line: &str, c: char| line.chars().position(|x| x == c);
    let lines: Vec<&str> = out.lines().collect();
    let top = lines.iter().position(|l| l.contains("head")).unwrap();
    let heads: Vec<usize> = lines[..top]
        .iter()
        .flat_map(|l| {
            l.chars()
                .enumerate()
                .filter(|(_, c)| *c == '▼')
                .map(|(i, _)| i)
        })
        .collect();
    let start = column(lines[top], 'h').unwrap();
    assert!(
        heads.iter().any(|&x| (start..start + 4).contains(&x)),
        "{out}"
    );
    // A table's rows have no place along the side of a top-down graph.
    let (_, d) = lowered(
        "digraph { t [label=<<table><tr><td>a</td></tr><tr><td port='p'>b</td></tr></table>>]
          x -> t:p }",
    );
    assert_eq!(
        d,
        [(
            Severity::Warning,
            "table ports are drawn only when `rankdir` is LR or RL; the edge joins the node".into()
        )]
    );
}

/// DOT-2: the ports of a table whose first row is empty are on their own rows.
#[test]
fn ports_below_an_empty_row() {
    let c = chart(
        "digraph { rankdir=LR; t [label=<<table><tr><td></td></tr><tr><td port='p'>pp</td></tr>
          <tr><td port='q'>qq</td></tr></table>>]; a -> t:p; b -> t:q }",
    );
    let out = ascii::render(&c, &Options::UNICODE).unwrap();
    for row in ["pp", "qq"] {
        let line = out.lines().find(|l| l.contains(row)).unwrap();
        assert!(line.contains('►'), "{row}\n{out}");
    }
}

/// DOT-3: `\l` and `\r` put a line at the left or right in boxes and records.
#[test]
fn aligned_lines() {
    let draw = |src: &str| ascii::render(&chart(src), &Options::UNICODE).unwrap();
    for src in [
        "digraph { a [shape=box, label=\"long line\\lab\\lcd\\r\"] }",
        "digraph { a [shape=record, label=\"{long line\\lab\\lcd\\r}\"] }",
        "digraph { a [shape=record, label=\"{long line\\lab\\lcd\\r|x}\"] }",
    ] {
        let out = draw(src);
        assert!(out.contains("│ ab        │"), "{src}\n{out}");
        assert!(out.contains("│        cd │"), "{src}\n{out}");
    }
}

/// DOT-3: a `polygon` is drawn by its `sides`, and `setlinewidth` sets the line width.
#[test]
fn polygons_and_line_widths() {
    let c = chart(
        "digraph { a [shape=polygon]; b [shape=polygon, sides=3]; c [shape=polygon, sides=7]
          d [shape=house, style=\"setlinewidth(3)\"]; a -> b [style=\"setlinewidth(4)\"] }",
    );
    let shapes: Vec<_> = c.nodes.iter().map(|n| n.shape).collect();
    assert_eq!(
        shapes,
        [
            Shape::Rect,
            Shape::Triangle,
            Shape::Hexagon,
            Shape::TrapezoidBottom
        ]
    );
    assert_eq!(c.nodes[3].styles[0].value, "3px");
    assert_eq!(c.edges[0].styles[0].value, "4px");
}

/// DOT-3: attributes that change nothing here are ignored without a warning.
#[test]
fn quiet_attributes() {
    let (_, d) = lowered(
        "digraph { graph [bb=\"0,0,9,9\", size=\"7,5\", margin=0, _draw_=\"c 1\"]
          a [pos=\"1,2\", URL=\"https://example.com\", tooltip=x, id=n1]; a -> b [lp=\"3,4\"] }",
    );
    assert_eq!(d, []);
}

/// DOT-3: the edges between nodes of one `group` are kept straight before others.
#[test]
fn groups() {
    let c = chart("digraph { a [group=g]; b [group=h]; c [group=g]; d [group=\"\"] }");
    assert_eq!(c.groups, [vec!["a", "c"], vec!["b"]]);
    let draw = |src: &str| ascii::render(&chart(src), &Options::UNICODE).unwrap();
    // Whether the column through the middle of `lower` runs straight up to `upper`'s box.
    let straight = |out: &str, upper: &str, lower: &str| {
        let lines: Vec<Vec<char>> = out.lines().map(|l| l.chars().collect()).collect();
        let find = |node: &str| {
            let label: Vec<char> = format!("( {node} )").chars().collect();
            let row = lines
                .iter()
                .position(|l| l.windows(label.len()).any(|w| w == label.as_slice()))
                .unwrap();
            let col = lines[row]
                .windows(label.len())
                .position(|w| w == label.as_slice())
                .unwrap();
            (row, col + 2)
        };
        let ((top, _), (bottom, col)) = (find(upper), find(lower));
        (top + 1..bottom - 1).all(|r| lines[r].get(col).is_some_and(|c| "┬│▼".contains(*c)))
    };
    // A diamond centers a over b and c; grouped, the edges through b run straight.
    let src = "a -> b; a -> c; b -> d; c -> d";
    let out = draw(&format!("digraph {{ {src} }}"));
    assert!(!straight(&out, "a", "b"), "{out}");
    let out = draw(&format!(
        "digraph {{ node [group=g]; a; b; d; node [group=\"\"]; {src} }}"
    ));
    assert!(straight(&out, "a", "b"), "{out}");
}

/// DOT-2: `rank=min` and `max` put a subgraph's nodes in the first or last rank, and `source`
/// and `sink` in a rank of their own above or below every other node.
#[test]
fn end_ranks() {
    let c = chart("digraph { a -> b; { rank=min; c } { rank=SINK; d; e } }");
    assert_eq!(c.end_ranks.len(), 2);
    assert_eq!(c.end_ranks[0], (RankEnd::Min, vec!["c".to_owned()]));
    assert_eq!(
        c.end_ranks[1],
        (RankEnd::Sink, vec!["d".into(), "e".into()])
    );
    let draw = |src: &str| ascii::render(&chart(src), &Options::UNICODE).unwrap();
    let row = |out: &str, node: &str| {
        let i = out.find(&format!("( {node} )")).unwrap();
        out[..i].matches('\n').count()
    };
    // b joins a's rank as the first; the edge into it runs up from c.
    let out = draw("digraph { a -> b -> c; { rank=min; c } }");
    assert_eq!(row(&out, "a"), row(&out, "c"), "{out}");
    assert!(row(&out, "b") > row(&out, "c"), "{out}");
    // A source is alone above, a sink alone below.
    let out = draw("digraph { a -> b; x; { rank=source; b } }");
    assert!(row(&out, "b") < row(&out, "a"), "{out}");
    assert!(row(&out, "b") < row(&out, "x"), "{out}");
    let out = draw("digraph { a -> b; x -> y -> z; { rank=max; b } }");
    assert_eq!(row(&out, "b"), row(&out, "z"), "{out}");
    let out = draw("digraph { a -> b; x -> y -> z; { rank=sink; a } }");
    assert!(row(&out, "a") > row(&out, "z"), "{out}");
    assert!(row(&out, "b") < row(&out, "a"), "{out}");
}

/// LAYOUT-4: a flat edge between neighbors is straight, with its label on the line. One between
/// nodes that are not runs below the rank, or above it through its label; between clusters it
/// passes their borders.
#[test]
fn flat_edges() {
    let draw = |src: &str| ascii::render(&chart(src), &Options::UNICODE).unwrap();
    let out = draw("digraph { {rank=same; a; b; c} a -> c }");
    assert_eq!(out.lines().nth(1), Some("( a ├──►( c )   ( b )"), "{out}");
    let out = draw("digraph { {rank=same; a; b; c} a -> b -> c; a -> c }");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[1], "( a ├──►( b ├──►( c )", "{out}");
    assert_eq!(lines[3], "  │               ▲", "{out}");
    assert_eq!(lines[4], "  └───────────────┘", "{out}");
    let out = draw("digraph { {rank=same; a; b} b -> a [label=go] }");
    assert_eq!(out.lines().nth(1), Some("( b ├──go─►( a )"), "{out}");
    let out = draw("digraph { {rank=same; a; b; c} a -> b -> c; a -> c [label=go] }");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "  ┌──────go───────┐", "{out}");
    assert!(
        lines[1].starts_with("  │") && lines[1].ends_with('▼'),
        "{out}"
    );
    // Out of a cluster's bottom and into the other's.
    let out = draw(
        "digraph { subgraph cluster_p { a } subgraph cluster_q { b } a -> b [constraint=false] }",
    );
    assert!(out.contains("└───┼───┘   └───┼───┘"), "{out}");
    assert!(out.contains("    └───────────┘"), "{out}");
    let out = draw(
        "digraph { subgraph cluster_p { a } subgraph cluster_q { b } a -> b [constraint=false, label=x] }",
    );
    assert!(out.starts_with("    ┌─────x─────┐\n"), "{out}");
    assert!(out.contains("┌───┼───┐   ┌───┼───┐"), "{out}");
}

/// DOT-3: an attribute that many nodes or edges share is reported once.
#[test]
fn shared_attributes_warn_once() {
    let (_, d) = lowered(
        "digraph {\n  node [color=nope]\n  edge [color=nope, dir=sideways]\n  a -> b -> c -> a\n  d [color=nope]\n}\n",
    );
    let messages: Vec<&str> = d.iter().map(|(_, m)| m.as_str()).collect();
    assert_eq!(
        messages,
        [
            "unknown color `nope`; ignored",
            "unknown color `nope`; ignored",
            "unknown `dir` `sideways`: expected forward, back, both, or none",
            "unknown color `nope`; ignored",
        ]
    );
}

/// DOT-1: subgraphs nest 64 deep; a deeper one is an error, and neither it nor a wide stroke
/// breaks the drawing.
#[test]
fn limits() {
    let src = format!("digraph {{ a {}", "{ b -> ".repeat(50_000));
    let lowered = diagram::lower(&src);
    let messages: Vec<&str> = lowered
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert!(
        messages.contains(&"subgraphs nested more than 64 deep"),
        "{messages:?}"
    );
    let c = lowered.diagram.into_graph();
    assert_eq!(c.nodes.len(), 2);
    assert!(!ascii::render(&c, &Options::UNICODE).unwrap().is_empty());

    // No edge is drawn across a subgraph that was skipped.
    let src = format!(
        "digraph {{ {}a -> {{ b }} -> c{} }}",
        "{ ".repeat(64),
        " }".repeat(64)
    );
    let c = diagram::lower(&src).diagram.into_graph();
    let ids: Vec<&str> = c.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["a", "c"]);
    assert!(c.edges.is_empty(), "{:?}", c.edges);

    let lowered =
        diagram::lower("digraph { a -> b [penwidth=1000000000, dir=both]; c [penwidth=99999] }");
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let s = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
    assert!(
        s.width < 1000.0 && s.height < 1000.0,
        "{}x{}",
        s.width,
        s.height
    );
}

/// DOT-3: graph, node, and edge attributes.
#[test]
fn attributes() {
    let src = "digraph {\n  rankdir=RL; label=\"T\"; bgcolor=black\n  a [shape=box, style=\"filled,rounded,dashed\", color=blue, fontcolor=\"#123456\", penwidth=3]\n  b [style=filled]\n  a -> b [dir=back, arrowtail=odiamond, headlabel=h, taillabel=t, minlen=3, style=bold, penwidth=2, fontcolor=red]\n  b -> a [dir=both, arrowhead=none, arrowtail=crow, style=invis]\n}\n";
    let lowered = diagram::lower(src);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let theme = lowered.theme.apply(&Theme::LIGHT);
    assert_eq!(theme.background, Color::rgb(0));
    let c = lowered.diagram.into_graph();
    assert_eq!(c.direction, Direction::RightLeft);
    assert_eq!(c.title.as_deref(), Some("T"));
    let a = &c.nodes[0];
    assert_eq!(a.shape, Shape::Rounded);
    assert_eq!(style(&a.styles, "fill"), Some("#0000ff"));
    assert_eq!(style(&a.styles, "stroke"), Some("#0000ff"));
    assert_eq!(style(&a.styles, "color"), Some("#123456"));
    assert_eq!(style(&a.styles, "stroke-width"), Some("3px"));
    assert_eq!(style(&a.styles, "stroke-dasharray"), Some("5 5"));
    assert_eq!(style(&c.nodes[1].styles, "fill"), Some("#d3d3d3"));
    let e = &c.edges[0];
    assert_eq!((e.start, e.end), (Some(Arrow::HollowDiamond), None));
    assert_eq!(e.end_label.as_ref().unwrap().text, "h");
    assert_eq!(e.start_label.as_ref().unwrap().text, "t");
    assert_eq!(e.length, 3);
    assert_eq!(e.stroke, Stroke::Thick);
    assert_eq!(style(&e.styles, "stroke-width"), Some("2px"));
    assert_eq!(style(&e.styles, "color"), Some("#ff0000"));
    let e = &c.edges[1];
    assert_eq!((e.start, e.end), (Some(Arrow::OneMany), None));
    assert_eq!(e.stroke, Stroke::Invisible);
}

/// DOT-3: record labels are compartments: the first field is the title, each other field a
/// section of rows.
#[test]
fn records() {
    let c = chart(
        "digraph {\n  n [shape=record, label=\"{Name|<f> a\\lb\\l|{c|d}}\"]\n  m [shape=record, label=\"single\"]\n}\n",
    );
    let n = &c.nodes[0];
    assert_eq!(n.label.text, "Name");
    let texts: Vec<_> = (n.record.as_ref().unwrap().texts().into_iter())
        .map(|(l, a)| (l.text.as_str(), a.to_vec()))
        .collect();
    assert_eq!(
        texts,
        [
            ("Name", vec![]),
            ("a\nb", vec![Align::Left, Align::Left]),
            ("c", vec![]),
            ("d", vec![])
        ]
    );
    assert_eq!(c.nodes[1].label.text, "single");
    assert!(c.nodes[1].record.is_none());
}

/// DOT-3, DOT-4: what is not drawn is a warning, once per name.
#[test]
fn warnings() {
    let (c, d) = lowered(
        "digraph {\n  rotate=90; rotate=0\n  { rank=same; a; b }\n  a:p -> b:s\n  a [label=<<img/>x>, shape=star2]\n  b [image=x, color=nope]\n  a -> b [arrowhead=zzz, layer=2]\n}\ndigraph two {}\n",
    );
    let w = |s: &str| (Severity::Warning, s.to_owned());
    assert_eq!(
        d,
        [
            w("the graph attribute `rotate` is not supported; ignored"),
            w("`a` has no record port `p`; the edge joins the node"),
            w("the images in HTML labels are not drawn"),
            w("the shape `star2` is not supported; drawn as an ellipse"),
            w("the node attribute `image` is not supported; ignored"),
            w("unknown color `nope`; ignored"),
            w("unknown arrow `zzz`; drawn as `normal`"),
            w("the edge attribute `layer` is not supported; ignored"),
            w("only the first graph in a file is drawn"),
        ]
    );
    assert_eq!(c.nodes[0].label.text, "x");
}

/// DOT-3: what tunes Graphviz's layout, sizes, and fonts is ignored without a warning, as other
/// tools write it into every file.
#[test]
fn layout_attributes_are_quiet() {
    let (c, d) = lowered(
        r#"digraph {
          graph [fontname="Helvetica", fontsize=12, nodesep=0.5, ranksep="1 equally", splines=ortho,
                 overlap=false, layout=dot, newrank=true, concentrate=true, labelloc=t, margin=0]
          node [fontname="Helvetica", fontsize=10, width=1.2, height=0.4, fixedsize=true, margin="0.1,0.1"]
          edge [fontname="Helvetica", fontsize=9, arrowsize=0.7, weight=2, len=1.5, labeldistance=2]
          a -> b
        }"#,
    );
    assert_eq!(d, []);
    assert_eq!(c.nodes.len(), 2);
}

/// DOT-3: `peripheries` is how many outlines a node has, and 0 no outline.
#[test]
fn peripheries() {
    let (c, d) = lowered(
        r#"digraph {
          a [shape=circle, peripheries=2]
          b [peripheries=1]
          c [shape=box, peripheries=0, color=red, style=filled]
          subgraph cluster_x { peripheries=0; bgcolor=gray; d }
        }"#,
    );
    assert_eq!(d, []);
    assert_eq!(c.nodes[0].shape, Shape::DoubleCircle);
    assert_eq!(c.nodes[1].shape, Shape::Ellipse);
    assert_eq!(style(&c.nodes[2].styles, "stroke"), Some("none"));
    assert_eq!(style(&c.nodes[2].styles, "fill"), Some("#ff0000"));
    assert_eq!(style(&c.subgraphs[0].styles, "stroke"), Some("none"));

    let c = chart(
        r#"digraph {
          a [shape=box, peripheries=2]
          b [peripheries=3]
          c [shape=doubleoctagon]
          d [shape=tripleoctagon]
          e [shape=doubleoctagon, peripheries=1]
          f [shape=doublecircle]
          g [shape=doublecircle, peripheries=3]
          h [shape=point, peripheries=2]
          i [shape=plaintext, peripheries=1]
          j [shape=plaintext, peripheries=0]
          k [shape=box, peripheries=900]
          l [shape=record, label="x|y", peripheries=2]
        }"#,
    );
    let drawn: Vec<_> = c.nodes.iter().map(|n| (n.shape, n.peripheries)).collect();
    assert_eq!(
        drawn,
        [
            (Shape::Rect, 2),
            (Shape::Ellipse, 3),
            (Shape::Hexagon, 2),
            (Shape::Hexagon, 3),
            (Shape::Hexagon, 1),
            (Shape::DoubleCircle, 1),
            (Shape::Circle, 3),
            (Shape::FramedCircle, 1),
            (Shape::Rect, 1),
            (Shape::Text, 1),
            (Shape::Rect, 8),
            (Shape::Rect, 2),
        ]
    );
}

/// DOT-3: the outlines are 5 pixels apart around the node, which is that much larger, only the
/// innermost is filled, and an edge ends at the outermost.
#[test]
fn outlines() {
    /// The boxes of node 0's paths, with whether each is filled.
    fn boxes(scene: &Scene) -> Vec<([f32; 4], bool)> {
        (scene.elements.iter())
            .filter(|e| e.owner == Owner::Node(0))
            .filter_map(|e| match &e.primitive {
                Primitive::Path { segments, fill, .. } => {
                    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    let mut from = f32::NAN;
                    for s in segments {
                        let (p, bulge) = match s {
                            Segment::Move(p) | Segment::Line(p) => (p, 0.0),
                            // Half an ellipse from side to side.
                            Segment::Arc { to, radii, .. }
                                if (from - to.x).abs() > radii.x * 1.9 =>
                            {
                                (to, radii.y)
                            }
                            Segment::Arc { to, .. } | Segment::Cubic { to, .. } => (to, 0.0),
                            Segment::Close => continue,
                        };
                        from = p.x;
                        b = [
                            b[0].min(p.x),
                            b[1].min(p.y - bulge),
                            b[2].max(p.x),
                            b[3].max(p.y + bulge),
                        ];
                    }
                    Some((b, fill.is_some()))
                }
                _ => None,
            })
            .collect()
    }
    let scene = |src: &str| {
        let lowered = diagram::lower(src);
        assert_eq!(lowered.diagnostics, [], "{src}");
        lowered.scene(&Approx, &Theme::LIGHT).unwrap()
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.1;
    let shapes = [
        "box",
        "ellipse",
        "circle",
        "diamond",
        "hexagon",
        "triangle",
        "trapezium",
        "parallelogram",
        "cylinder",
        "note",
        "folder",
        "component",
        "box3d",
        "cds",
        "star",
        "record",
    ];
    for shape in shapes {
        for style in ["", "style=rounded, "] {
            let of = |n: u8| {
                scene(&format!(
                    "digraph {{ a [shape={shape}, {style}peripheries={n}, label=\"a|b\"]; b; a -> b }}"
                ))
            };
            let (one, three) = (of(1), of(3));
            let (plain, rings) = (boxes(&one), boxes(&three));
            assert_eq!(rings.len(), plain.len() + 2, "{shape}");
            assert!(!rings[0].1 && !rings[1].1, "{shape}");
            let size = |b: [f32; 4]| (b[2] - b[0], b[3] - b[1]);
            let (outer, next) = (size(rings[0].0), size(rings[1].0));
            assert!(
                near(outer.0, next.0 + 10.0) && near(outer.1, next.1 + 10.0),
                "{shape}"
            );
            // The node inside them is the one drawn without them.
            for (a, b) in plain.iter().zip(&rings[2..]) {
                let (a_size, b_size) = (size(a.0), size(b.0));
                assert!(
                    near(a_size.0, b_size.0) && near(a_size.1, b_size.1),
                    "{shape}"
                );
                assert_eq!(a.1, b.1, "{shape}");
            }
            assert!(near(three.height, one.height + 20.0), "{shape}");
        }
    }
    // Text has a double border for any number of them.
    let text = |src: &str| diagram::lower(src).ascii(&Options::UNICODE).unwrap();
    assert!(text("digraph { a [shape=box, peripheries=2] }").contains('\u{2554}'));
    assert!(!text("digraph { a [shape=box] }").contains('\u{2554}'));
}

/// DOT-3: a node's `xlabel` is text beside it, in its `fontcolor`, without a box or a line.
#[test]
fn node_xlabels() {
    let src = "digraph { a [shape=box, xlabel=\"\\N one\\ntwo\", fontcolor=red]; a -> b }";
    let c = chart(src);
    assert_eq!(c.notes.len(), 1);
    assert_eq!((c.notes[0].target.as_str(), c.notes[0].bare), ("a", true));
    assert_eq!(c.notes[0].label.text, "a one\ntwo");
    let with = diagram::lower(src).scene(&Approx, &Theme::LIGHT).unwrap();
    let without = diagram::lower("digraph { a [shape=box, fontcolor=red]; a -> b }")
        .scene(&Approx, &Theme::LIGHT)
        .unwrap();
    // The two lines of text are all there is more.
    assert_eq!(with.elements.len(), without.elements.len() + 2);
    let texts = texts(&with);
    let find = |t: &str| texts.iter().find(|r| r.0 == t).unwrap();
    assert_eq!(find("a one").2, Color::rgb(0xff0000));
    assert_eq!(find("two").2, Color::rgb(0xff0000));
    let out = ascii::render(&c, &Options::UNICODE).unwrap();
    assert!(out.contains("a one") && out.contains("two"), "{out}");
    // Not for one without text, or of a node that is not drawn.
    for src in [
        "digraph { a [xlabel=\"\"] }",
        "digraph { a [xlabel=\" \"] }",
        "digraph { a [xlabel=x, style=invis] }",
    ] {
        assert!(chart(src).notes.is_empty(), "{src}");
    }
}

/// DOT-3: an edge without a `label` has its `xlabel`, which Graphviz's orthogonal edges need.
#[test]
fn edge_xlabels() {
    let (c, d) = lowered("digraph { splines=ortho; a -> b [xlabel=\"one\\ntwo\"] }");
    assert_eq!(d, []);
    assert_eq!(c.edges[0].label.as_ref().unwrap().text, "one\ntwo");
    let (c, d) = lowered("digraph { a -> b [xlabel=x, label=l] }");
    assert_eq!(c.edges[0].label.as_ref().unwrap().text, "l");
    assert_eq!(
        d,
        [(
            Severity::Warning,
            "an edge with a `label` is drawn without its `xlabel`".to_owned()
        )]
    );
}

/// DOT-2: `cluster=true` makes a cluster of a subgraph with any name, or none.
#[test]
fn clusters_by_attribute() {
    let (c, d) = lowered(
        r#"digraph {
          subgraph cats { cluster=true; label="Cats"; a }
          subgraph { graph [cluster=true, label="Dogs"]; b }
          subgraph { cluster=1; c }
          subgraph birds { cluster=false; d }
        }"#,
    );
    assert_eq!(d, []);
    let clusters: Vec<_> = (c.subgraphs.iter())
        .map(|s| (s.title.text.as_str(), s.members.clone()))
        .collect();
    assert_eq!(
        clusters,
        [
            ("Cats", vec!["a".to_owned()]),
            ("Dogs", vec!["b".to_owned()]),
            ("", vec!["c".to_owned()])
        ]
    );
}

#[test]
fn syntax_errors() {
    let errors = |src: &str| -> Vec<String> {
        diagram::lower(src)
            .diagnostics
            .into_iter()
            .map(|d| d.message)
            .collect()
    };
    assert_eq!(
        errors("digraph { a -- b }"),
        ["`--` in a `digraph`: expected `->`"]
    );
    assert_eq!(errors("digraph {"), ["unclosed block: expected `}`"]);
    assert!(errors("digraph {}").is_empty());
}

/// A repeated `strict` edge adds only its own attributes, not the current `edge` defaults.
#[test]
fn strict_repeat_ignores_defaults() {
    let c = chart("strict digraph { edge [color=blue]  a -> b [color=red, label=x]  a -> b }");
    assert_eq!(c.edges.len(), 1);
    assert_eq!(style(&c.edges[0].styles, "stroke"), Some("#ff0000"));
    assert_eq!(c.edges[0].label.as_ref().unwrap().text, "x");
}

/// `\G` in a cluster's label is the cluster's own name, even if it was renamed apart from a node.
#[test]
fn cluster_label_graph_name() {
    let c = chart("digraph G { subgraph cluster_x { label=\"\\G here\"; a } }");
    assert_eq!(c.subgraphs[0].title.text, "cluster_x here");
    let c = chart("digraph G { subgraph cluster_x { label=\"\\G\"; a } cluster_x -> a }");
    assert_eq!(c.subgraphs[0].id, "cluster_x_");
    assert_eq!(c.subgraphs[0].title.text, "cluster_x");
}

/// `style=rounded` rounds a cluster's corners.
#[test]
fn cluster_rounded() {
    let (c, d) = lowered("digraph { subgraph cluster_x { style=\"rounded,filled\"; a } }");
    assert_eq!(d, []);
    assert_eq!(style(&c.subgraphs[0].styles, "border-radius"), Some("16px"));
}

/// A named subgraph used as an operand stands for all its nodes so far.
#[test]
fn reopened_subgraph_operand() {
    let c = chart("digraph { subgraph s { a }  x -> subgraph s { } }");
    let pairs: Vec<_> = c
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str()))
        .collect();
    assert_eq!(pairs, [("x", "a")]);
    let c = chart("digraph { subgraph s { a } subgraph s { b }  x -> subgraph s { } }");
    assert_eq!(c.edges.len(), 2);
}

/// Quoted strings: an escaped backslash before a line break is not a join, and CRLF is one
/// line break.
#[test]
fn quoted_string_escapes() {
    let label = |src: &str| chart(src).nodes[0].label.text.clone();
    assert_eq!(label("digraph { a [label=\"C:\\\\\nD\"] }"), "C:\\\nD");
    assert_eq!(label("digraph { a [label=\"C:\\\nD\"] }"), "C:D");
    assert_eq!(label("digraph { a [label=\"C:\\\r\nD\"] }"), "C:D");
    assert_eq!(label("digraph { a [label=\"x\r\ny\"] }"), "x\ny");
}

/// A header ID may be a `+` concatenation of strings.
#[test]
fn detection_concatenated_name() {
    assert_eq!(Kind::of("digraph \"a\" + \"b\" { a }"), Kind::Dot);
    assert_eq!(Kind::of("digraph \"a\" + { a }"), Kind::Flowchart);
}

/// An unclosed string or HTML string runs to the end of the source and keeps all its text.
#[test]
fn unclosed_labels_keep_their_text() {
    for (src, text) in [
        ("digraph { a [label=<x é", "x é"),
        ("digraph { a [label=<x<b>é", "xé"),
        ("digraph { a [label=\"é", "é"),
        ("digraph { a [label=\"q\\\"", "q\""),
    ] {
        let (c, d) = lowered(src);
        assert!(!d.is_empty(), "{src}");
        assert_eq!(c.nodes[0].label.text, text, "{src}");
    }
}
