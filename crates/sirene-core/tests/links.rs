//! Links from `click` in SVG (DISPLA-14).

use sirene_core::diagram;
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
            assert_eq!(messages.len(), 1, "{src}\n{messages:?}");
            assert!(messages[0].contains("is not drawn"), "{messages:?}");
        }
        let (svg, messages) = draw(&format!("{head}\"https://a.example\"{tail}\n"));
        assert_eq!(links(&svg).len(), 1, "{head}\n{svg}");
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
        png::write(&scene, png::Options::default().with_scale(1.0)).unwrap()
    };
    let src = "flowchart LR\n  A --> B\n";
    let linked = format!("{src}  click A \"https://a\" \"tip\"\n");
    assert!(png(src) == png(&linked));
}
