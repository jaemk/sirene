//! Links in SVG (DISPLA-14).

use sirene_core::diagram;
use sirene_core::flowchart::Click;
use sirene_core::scene::{
    Approx, Color, Element, Link, Owner, Primitive, Pt, Rect, Scene, Theme, svg,
};

/// The SVG of `src` and its messages.
fn draw(src: &str) -> (String, Vec<String>) {
    let lowered = diagram::lower(src);
    let scene = lowered.diagram.scene(&Approx, &Theme::LIGHT).unwrap();
    let messages = lowered.diagnostics.into_iter().map(|d| d.message);
    (svg::write(&scene), messages.collect())
}

/// Each link of `svg`: its start tag, and what is inside it.
fn links(svg: &str) -> Vec<(&str, &str)> {
    let found: Vec<_> = svg
        .split("<a ")
        .skip(1)
        .map(|s| {
            let (link, _) = s.split_once("</a>").expect("a closed link");
            link.split_once('>').expect("a start tag")
        })
        .collect();
    assert_eq!(found.len(), svg.matches("</a>").count(), "{svg}");
    found
}

/// The start tag of each link of `src`, which reads without a message.
fn tags(src: &str) -> Vec<String> {
    let (svg, messages) = draw(src);
    assert!(messages.is_empty(), "{src}\n{messages:?}");
    links(&svg).iter().map(|l| l.0.to_owned()).collect()
}

/// The URL and the texts of each link of `src`, which reads without a message, in order.
fn linked(src: &str) -> Vec<(String, Vec<String>)> {
    let (svg, messages) = draw(src);
    assert!(messages.is_empty(), "{src}\n{messages:?}");
    let inner = |s: &str, from: &str, to: &str| -> Vec<String> {
        (s.split(from).skip(1))
            .filter_map(|t| Some(t.split_once(to)?.0.to_owned()))
            .collect()
    };
    (links(&svg).iter())
        .map(|(tag, inside)| {
            let texts = (inside.split("<text ").skip(1))
                .filter_map(|t| Some(t.split_once('>')?.1.split_once("</text>")?.0.to_owned()))
                .collect();
            (inner(tag, "href=\"", "\"").concat(), texts)
        })
        .collect()
}

/// `linked` as `URL: text, text`, for the links with text.
fn listed(src: &str) -> Vec<String> {
    (linked(src).into_iter())
        .filter(|(_, texts)| !texts.is_empty())
        .map(|(url, texts)| format!("{url}: {}", texts.join(", ")))
        .collect()
}

#[test]
fn flowchart_links() {
    let (svg, messages) = draw(
        "flowchart LR\n  A --> B --> C --> D\n  click A \"https://a.example/?x=1&y=2\" \"Go <b>there</b>\"\n  \
         click B href \"docs/b.html\" _blank\n  click C callback \"tip\"\n  click D \"#d\" _self\n",
    );
    assert!(messages.is_empty(), "{messages:?}");
    let links = links(&svg);
    let tags: Vec<&str> = links.iter().map(|l| l.0).collect();
    assert_eq!(
        tags,
        [
            "href=\"https://a.example/?x=1&amp;y=2\"",
            "href=\"docs/b.html\" target=\"_blank\" rel=\"noopener\"",
            "href=\"#d\" target=\"_self\"",
        ]
    );
    // The link holds the node's shape and label, and its tooltip comes first.
    assert!(
        links[0]
            .1
            .starts_with("<title>Go there</title>\n<path d=\""),
        "{svg}"
    );
    assert!(links[0].1.ends_with(">A</text>\n"), "{svg}");
    assert!(!links[1].1.contains("<title>"), "{svg}");
}

/// Without a `click` that links, the SVG has no link.
#[test]
fn no_links() {
    let (svg, _) = draw("flowchart LR\n  A --> B\n  click A call f()\n");
    assert!(!svg.contains("<a ") && !svg.contains("</a>"), "{svg}");
}

/// A URL that could run a script is a warning and is not written, in every diagram type.
#[test]
fn unsafe_urls_are_not_drawn() {
    for (head, tail) in [
        ("flowchart\n  A\n  click A href ", ""),
        ("flowchart\n  A\n  click A ", " \"tip\" _blank"),
        ("classDiagram\n  class A\n  link A ", ""),
        ("classDiagram\n  class A\n  click A href ", " \"tip\""),
        ("stateDiagram-v2\n  A --> B\n  click A ", " \"tip\""),
        ("stateDiagram-v2\n  A --> B\n  click A href ", ""),
        ("gantt\n  T :A, 2014-01-01, 1d\n  click A href ", ""),
        ("digraph {\n  a [URL=", "]\n}"),
        ("digraph {\n  a -> b [label=x, href=", "]\n}"),
        (
            "digraph {\n  subgraph cluster_a { label=x; URL=",
            "; a }\n}",
        ),
        ("C4Context\n  Person(a, \"A\", $link=", ")"),
    ] {
        for url in [
            "javascript:alert(1)",
            " JavaScript:alert(1)",
            "java\tscript:alert(1)",
            "data:text/html,x",
            "",
        ] {
            let src = format!("{head}\"{url}\"{tail}\n");
            let (svg, messages) = draw(&src);
            assert!(!svg.contains("<a "), "{src}\n{svg}");
            // An empty attribute or argument is none.
            if url.is_empty() && (head.starts_with("digraph") || head.starts_with("C4")) {
                assert!(messages.is_empty(), "{src}\n{messages:?}");
                continue;
            }
            assert_eq!(messages.len(), 1, "{src}\n{messages:?}");
            assert!(messages[0].contains("is not drawn"), "{messages:?}");
        }
        let (svg, messages) = draw(&format!("{head}\"https://a.example\"{tail}\n"));
        assert!(!links(&svg).is_empty(), "{head}\n{svg}");
        assert!(messages.is_empty(), "{messages:?}");
    }
}

/// The writer checks a scene's links itself, and writes text that cannot leave its attribute.
#[test]
fn the_writer_checks_links() {
    let element = |owner| {
        Element::new(
            owner,
            Primitive::text("x", Pt::new(1.0, 1.0), 10.0, Color::rgb(0)),
        )
    };
    let mut scene = Scene::new(
        10.0,
        10.0,
        Color::rgb(0xffffff),
        vec![element(Owner::Node(0)), element(Owner::Node(1))],
    );
    scene
        .links
        .push(Link::new(Owner::Node(0), "javascript:alert(1)"));
    let mut quoted = Link::new(Owner::Node(1), "https://a/\" onclick=\"x()\"><script>");
    quoted.target = Some("\" onclick=\"x()".to_owned());
    quoted.tooltip = Some("</title><script>".to_owned());
    scene.links.push(quoted);
    // Nothing is drawn for these.
    scene.links.push(Link::new(Owner::Node(9), "https://b"));
    let svg = svg::write(&scene);
    assert_eq!(
        links(&svg),
        [(
            "href=\"https://a/&quot; onclick=&quot;x()&quot;&gt;&lt;script&gt;\"",
            "<title>&lt;/title&gt;&lt;script&gt;</title>\n<text x=\"1\" y=\"1\" font-size=\"10\" \
             text-anchor=\"middle\" dominant-baseline=\"central\" fill=\"#000000\">x</text>\n"
        )]
    );
}

/// A clipped path in a link still refers to its own clip path.
#[test]
fn clip_paths_in_links() {
    let mut path = Primitive::path(Vec::new(), None, None);
    if let Primitive::Path { clip, .. } = &mut path {
        *clip = Some(Rect::new(0.0, 0.0, 1.0, 1.0));
    }
    let mut scene = Scene::new(
        10.0,
        10.0,
        Color::rgb(0xffffff),
        vec![Element::new(Owner::Node(0), path)],
    );
    scene.links.push(Link::new(Owner::Node(0), "https://a"));
    let svg = svg::write(&scene);
    let id = svg.split("clipPath id=\"").nth(1).unwrap();
    let id = id.split('"').next().unwrap();
    assert!(id.starts_with("sirene-") && id.ends_with("-clip0"), "{svg}");
    assert!(svg.contains(&format!("clip-path=\"url(#{id})\"")), "{svg}");
}

/// Class and state links open in a new tab, as Mermaid's do, unless a class link names a target.
#[test]
fn class_and_state_links() {
    let (svg, messages) = draw(
        "classDiagram\n  class A\n  class B\n  class C\n  note for A \"note text\"\n  \
         link A \"https://a\" \"tip\"\n  click B href \"https://b\" _self\n  click C \"https://c\"\n",
    );
    assert!(messages.is_empty(), "{messages:?}");
    let found = links(&svg);
    let tags: Vec<&str> = found.iter().map(|l| l.0).collect();
    assert_eq!(
        tags,
        [
            "href=\"https://a\" target=\"_blank\" rel=\"noopener\"",
            "href=\"https://b\" target=\"_self\"",
            "href=\"https://c\" target=\"_blank\" rel=\"noopener\"",
        ]
    );
    // A note on a class is not part of its link.
    assert!(svg.contains("note text"));
    assert!(found.iter().all(|l| !l.1.contains("note text")), "{svg}");

    // The `click` may come before the state.
    let (svg, messages) = draw(
        "stateDiagram-v2\n  click Busy \"https://a\" \"tip\"\n  [*] --> Idle\n  Idle --> Busy\n  \
         click Idle href \"/b\"\n",
    );
    assert!(messages.is_empty(), "{messages:?}");
    let found = links(&svg);
    assert_eq!(found[0].0, "href=\"/b\" target=\"_blank\" rel=\"noopener\"");
    assert!(found[1].1.starts_with("<title>tip</title>\n"), "{svg}");
    assert!(found[1].1.contains(">Busy</text>"), "{svg}");
}

#[test]
fn gantt_links() {
    let (svg, messages) = draw(
        "gantt\n  title Plan\n  One :a, 2014-01-01, 3d\n  Two :b, after a, 3d\n  Three :c, after b, 3d\n  \
         click a,c href \"https://x\"\n  click b call f(\"1\", 2) href \"y.html\"\n",
    );
    assert_eq!(
        messages,
        ["callbacks are not supported in gantt charts; ignoring it"]
    );
    let found = links(&svg);
    let tags: Vec<&str> = found.iter().map(|l| l.0).collect();
    assert_eq!(
        tags,
        [
            "href=\"https://x\"",
            "href=\"y.html\"",
            "href=\"https://x\""
        ]
    );
    for ((_, inside), name) in found.iter().zip(["One", "Two", "Three"]) {
        assert!(inside.contains(&format!(">{name}</text>")), "{svg}");
    }
}

/// `URL` and its like in DOT, with their escapes (DOT-7).
#[test]
fn dot_links() {
    let src = "digraph G {
  node [URL=\"https://a/\\G/\\N\", tooltip=\"Open \\N\", target=_blank]
  a; b [href=\"https://b\", tooltip=\"\", target=\"\"]
  c [URL=\"\"]
  a -> b [label=ab, URL=\"https://a/\\T/\\H\", headURL=\"https://no\"]
  b -> c [label=bc, edgeURL=\"https://edge\", edgetarget=_top, labelURL=\"https://label\"]
  c -> a [label=ca, labelhref=\"https://label\", labeltooltip=tip, tooltip=no]
  subgraph cluster_x { label=X; URL=\"https://a/\\G\"; x [URL=\"\"] }
}\n";
    assert_eq!(
        listed(src),
        [
            "https://a/cluster_x: X",
            "https://a/G/a: a",
            "https://b: b",
            "https://a/a/b: ab",
            "https://edge: bc",
            "https://label: ca",
        ]
    );
    let (svg, _) = draw(src);
    for part in [
        "href=\"https://a/G/a\" target=\"_blank\" rel=\"noopener\"><title>Open a</title>",
        "href=\"https://edge\" target=\"_top\">",
        "href=\"https://label\"><title>tip</title>",
    ] {
        assert!(svg.contains(part), "{part}\n{svg}");
    }
    // The defaults of a graph's nodes give one warning, at the attribute.
    let (_, messages) = draw("graph { node [URL=\"javascript:x\"]; a; b; c }\n");
    assert_eq!(messages.len(), 1, "{messages:?}");
}

/// `[[url]]` after an item, and `url of` (PUML-7).
#[test]
fn plantuml_links() {
    let plain = |src: &str| listed(&format!("@startuml\n{src}\n@enduml\n"));
    assert_eq!(
        plain(
            "package P [[https://p]] #pink {\n  class A [[https://a{tip} text]] {\n    x : int\n  }\n}\n\
             class B\nA --> B [[https://ab]] : uses\nurl of B is [[https://b]]"
        ),
        [
            "https://p: P",
            "https://a: A, x : int",
            "https://b: B",
            "https://ab: uses"
        ]
    );
    assert_eq!(
        plain(
            "node N [[https://n]] {\n  [C] as c [[https://c]] #pink\n}\nactor U [[https://u]]\n\
             U --> c [[https://uc]] : asks\ndatabase D\nurl for D [[https://d]]"
        ),
        [
            "https://n: N",
            "https://c: C",
            "https://u: U",
            "https://d: D",
            "https://uc: asks"
        ]
    );
    assert_eq!(
        plain(
            "state S [[https://s]] {\n  state T [[https://t]]\n}\nstate V\n\
             S --> V [[https://sv]] : go\nurl of V is [[https://v]]"
        ),
        [
            "https://s: S",
            "https://t: T",
            "https://v: V",
            "https://sv: go"
        ]
    );
    assert_eq!(
        plain("start\n:one; [[https://one]]\n:two\nlines; [[https://two]]\n:three;\nstop"),
        ["https://one: one", "https://two: two, lines"]
    );
    assert_eq!(
        plain(
            "participant A [[https://a]]\nactor B\nA -> B [[https://ab{tip}]] : hi\nB -> A : no\n\
             url of B is [[https://b]]\nnote over A : text"
        ),
        ["https://ab: hi", "https://a: A, A", "https://b: B, B"]
    );
    let (svg, messages) = draw("@startuml\nA -> A\nnote over A [[https://no]] : text\n@enduml\n");
    assert!(links(&svg).is_empty());
    assert_eq!(messages, ["the link of a note is not drawn; ignoring it"]);
    // They open in the whole window, and have their tooltip.
    let (svg, _) = draw("@startuml\nclass A [[https://a{the <b>tip} text]]\n@enduml\n");
    let (tag, inside) = links(&svg)[0];
    assert_eq!(tag, "href=\"https://a\" target=\"_top\"");
    assert!(inside.starts_with("<title>the "), "{svg}");
}

#[test]
fn plantuml_gantt_links() {
    assert_eq!(
        listed(
            "@startgantt\nProject starts 2026-01-05\n[A] lasts 3 days\n[B] lasts 2 days\n\
             [A] links to [[https://a]]\n@endgantt\n"
        ),
        ["https://a: A"]
    );
    let (_, messages) = draw("@startgantt\n[A] lasts 3 days\n[A] links to B\n@endgantt\n");
    assert_eq!(
        messages,
        ["cannot read `links to B`: expected `links to [[https://example.com]]`"]
    );
}

/// A link in an item's text is the item's, when it has no other.
#[test]
fn plantuml_links_in_text() {
    let plain = |src: &str| listed(&format!("@startuml\n{src}\n@enduml\n"));
    assert_eq!(
        plain(
            "component \"see [[https://a one]] or [[https://b two]]\" as x\n[own] as y [[https://y]]\n\
             x --> y : [[https://l the label]]"
        ),
        [
            "https://a: see, one, or, two",
            "https://y: own",
            "https://l: the label"
        ]
    );
    assert_eq!(
        plain("start\n:go [[https://a there]];\n:~[[https://no]];\nstop"),
        ["https://a: go, there"]
    );
    // One that is not drawn leaves the text alone, without a warning.
    assert!(plain("start\n:go [[javascript:x there]];\nstop").is_empty());
}

/// A URL that is not drawn is a warning at its `[[url]]`.
#[test]
fn unsafe_plantuml_urls() {
    for src in [
        "class A [[@]]",
        "class A\nurl of A is [[@]]",
        "class A\nclass B\nA --> B [[@]] : x",
        "package P [[@]] {\n  class A\n}",
        "node N [[@]] {\n  [A]\n}",
        "[A] [[@]]",
        "state S [[@]]\nS --> [*]",
        "[*] --> S [[@]] : x",
        "start\n:a; [[@]]\nstop",
        "participant A [[@]]\nA -> A : x",
        "A -> B [[@]] : x",
        "A -> B : x\nurl of A is [[@]]",
    ] {
        let src = format!(
            "@startuml\n{}\n@enduml\n",
            src.replace('@', "javascript:a()")
        );
        let (svg, messages) = draw(&src);
        assert!(!svg.contains("<a "), "{src}\n{svg}");
        assert_eq!(messages.len(), 1, "{src}\n{messages:?}");
        assert!(messages[0].contains("is not drawn"), "{messages:?}");
        let at = &diagram::lower(&src).diagnostics[0].range;
        assert_eq!(
            &src[usize::from(at.start())..usize::from(at.end())],
            "[[javascript:a()]]"
        );
    }
}

/// `link` and `links` in Mermaid sequence diagrams (MSEQ-6).
#[test]
fn sequence_links() {
    let src = "sequenceDiagram
  participant A as Alice
  link A: Dashboard @ https://a.example/d
  A->>B: hi
  links B: {\"Wiki\": \"https://b.example/w\"}\n";
    assert_eq!(
        listed(src),
        [
            "https://a.example/d: Alice, Alice",
            "https://b.example/w: B, B"
        ]
    );
    let (svg, _) = draw(src);
    let tag = "href=\"https://a.example/d\" target=\"_blank\" rel=\"noopener\"";
    assert!(
        links(&svg)
            .iter()
            .any(|l| l.0 == tag && l.1.starts_with("<title>Dashboard</title>")),
        "{svg}"
    );

    let (svg, messages) = draw(
        "sequenceDiagram\n  A->>B: hi\n  links A: {\"One\": \"https://1\", \"Two\": \"https://2\"}\n  \
         link A: Three @ https://3\n  link B: none\n  links B: x\n  link\n  link B: X @ javascript:x\n  \
         properties A: {\"class\": \"internal\"}\n",
    );
    assert_eq!(
        messages,
        [
            "only the first link of `A` is drawn; ignoring the others",
            "only the first link of `A` is drawn; ignoring the others",
            "expected `TEXT @ URL` after the name; ignoring it",
            "expected `{\"TEXT\": \"URL\"}` after the name; ignoring it",
            "expected `link NAME: TEXT @ URL`",
            "the link to `javascript:x` is not drawn; expected an `http`, `https`, `mailto`, `tel`, \
             or relative URL",
            "`properties` is not supported in sequence diagrams; ignoring it",
        ]
    );
    assert!(
        svg.contains("https://1") && !svg.contains("https://2"),
        "{svg}"
    );
}

/// `$link` in Mermaid's C4 diagrams (MC4-6) and in the PlantUML library.
#[test]
fn c4_links() {
    let calls = "Person(u, \"User\", $link=\"https://u\")
System_Boundary(b, \"Bank\", $link=\"https://b\") {
  Container(api, \"API\", \"Rust\", \"Serves\", \"\", \"\", \"https://api?a=1&b=[x y]\")
}
Rel(u, api, \"Calls\", $link=\"https://rel\")\n";
    let urls = |src: &str| {
        let mut urls: Vec<String> = linked(src).into_iter().map(|(url, _)| url).collect();
        urls.sort();
        urls.dedup();
        urls
    };
    assert_eq!(
        urls(&format!("C4Container\n{calls}")),
        [
            "https://api?a=1&amp;b=[x y]",
            "https://b",
            "https://rel",
            "https://u"
        ]
    );
    assert_eq!(
        urls(&format!(
            "@startuml\n!include <C4/C4_Container>\n{calls}Deployment_Node(n, \"N\", $link=\"https://n\")\n@enduml\n"
        )),
        [
            "https://api?a=1&amp;b=%5Bx%20y%5D",
            "https://b",
            "https://n",
            "https://rel",
            "https://u"
        ]
    );
}

/// The cards with a ticket, on a board with a base URL for them (MKAN-2).
#[test]
fn kanban_links() {
    let board = |url: &str| {
        format!(
            "---\nconfig:\n  kanban:\n    ticketBaseUrl: '{url}'\n---\nkanban\n  todo[To do]\n    \
             a[One]@{{ ticket: T-1 }}\n    b[Two]\n  done[Done]\n    c[Three]@{{ ticket: T-3 }}\n"
        )
    };
    let src = board("https://t/#TICKET#");
    assert_eq!(
        listed(&src),
        ["https://t/T-1: One, T-1", "https://t/T-3: Three, T-3"]
    );
    assert_eq!(
        tags(&src)[0],
        "href=\"https://t/T-1\" target=\"_blank\" rel=\"noopener\""
    );
    let (svg, messages) = draw(&board("javascript:#TICKET#"));
    assert!(!svg.contains("<a "), "{svg}");
    assert_eq!(messages.len(), 1, "{messages:?}");
}

/// Each run of an item's elements is in its link, but not the notes of a graph's items.
#[test]
fn notes_are_outside_links() {
    let (svg, messages) = draw(
        "@startuml\n[A] [[https://a]]\nnote right of A : beside\nnode P [[https://p]] {\n  [B]\n}\n\
         note left of P : left\n@enduml\n",
    );
    assert!(messages.is_empty(), "{messages:?}");
    let found = links(&svg);
    assert!(svg.contains(">beside</text>") && svg.contains(">left</text>"));
    assert!(
        (found.iter()).all(|l| !l.1.contains("beside") && !l.1.contains("left")),
        "{svg}"
    );
    assert_eq!(
        found.iter().filter(|l| l.0.contains("https://a")).count(),
        1
    );
}

/// A folded subgraph is drawn as a node with its link.
#[test]
fn collapsed_subgraphs_keep_their_link() {
    let src = "flowchart\n  subgraph S\n    A\n  end\n  S@{ view: collapsed }\n";
    let diagram::Diagram::Graph(mut chart) = diagram::lower(src).diagram else {
        panic!("a flowchart");
    };
    let click = Some(Click::Link {
        url: "https://s".to_owned(),
        target: None,
    });
    chart.subgraphs[0].click = click.clone();
    let folded = chart.collapsed().expect("a folded chart").chart;
    assert_eq!(folded.nodes.len(), 1);
    assert_eq!(folded.nodes[0].click, click);
}

/// A folded subgraph hides the links of the nodes in it, and the others keep theirs.
#[test]
fn collapsed_subgraphs() {
    let (svg, _) = draw(
        "flowchart\n  subgraph S\n    A\n  end\n  S@{ view: collapsed }\n  A --> B\n  \
         click A \"https://a\"\n  click B \"https://b\"\n",
    );
    let found = links(&svg);
    assert_eq!(found.len(), 1, "{svg}");
    assert_eq!(found[0].0, "href=\"https://b\"");
    assert!(found[0].1.contains(">B</text>"), "{svg}");
}

/// Links do not change a PNG.
#[cfg(feature = "png")]
#[test]
fn png_ignores_links() {
    use sirene_core::scene::png;

    let png = |src: &str| {
        let scene = diagram::lower(src)
            .diagram
            .scene(&Approx, &Theme::LIGHT)
            .unwrap();
        png::write(&scene, &png::Options::default().with_scale(1.0)).unwrap()
    };
    let src = "flowchart LR\n  A --> B\n";
    let linked = format!("{src}  click A \"https://a\" \"tip\"\n");
    assert!(png(src) == png(&linked));
}
