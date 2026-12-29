//! Inline styles (PSKIN-4): `#fill;line:color;line.dashed;text:color` after an element, a note's
//! position, or a link, and `##[dashed]color` for an element's border.

use rowan::TextRange;

use super::lines;
use crate::diagnostic::Diagnostic;
use crate::flowchart::{Stroke, Style};

/// The parts that take a color after a `:`, and the CSS property each sets.
const COLORS: [(&str, &str); 3] = [("back", "fill"), ("line", "stroke"), ("text", "color")];

/// The parts with a value that sirene does not draw.
const UNDRAWN: [&str; 2] = ["header", "shadowing"];

/// What an inline style sets.
#[derive(Debug, Default)]
struct Inline {
    styles: Vec<Style>,
    line: Option<Line>,
    problems: Vec<Problem>,
}

/// `line.dashed`, `line.dotted`, and `line.bold`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Line {
    Dashed,
    Dotted,
    Bold,
}

#[derive(Debug)]
enum Problem {
    Color(String),
    Undrawn(String),
}

fn style(property: &str, value: impl Into<String>) -> Style {
    Style {
        property: property.into(),
        value: value.into(),
    }
}

fn line(name: &str) -> Option<Line> {
    Some(match name {
        "dashed" => Line::Dashed,
        "dotted" => Line::Dotted,
        "bold" => Line::Bold,
        _ => return None,
    })
}

/// `s`, which starts with `#`, split after its inline style. A `:` ends the style unless it
/// follows a part that takes a value, so `#pink:text` and `#line:red : text` have a text.
pub(crate) fn split(s: &str) -> (&str, &str) {
    let ends = |c: char| c.is_whitespace() || matches!(c, ';' | ':' | '{' | '[' | '<' | '"');
    let word = |at: usize| at + s[at..].find(ends).unwrap_or(s.len() - at);
    if let Some(border) = s.strip_prefix("##") {
        let bracket = border
            .strip_prefix('[')
            .and_then(|b| b.find(']'))
            .map_or(0, |i| i + 2);
        return s.split_at(word(2 + bracket));
    }
    let mut at = usize::from(s.starts_with('#'));
    loop {
        let start = at;
        at = word(at);
        let name = s[start..at].to_ascii_lowercase();
        if COLORS.iter().any(|(k, _)| *k == name) || UNDRAWN.contains(&name.as_str()) {
            let value = s[at..].strip_prefix(':').unwrap_or_default();
            if value.starts_with(|c| !ends(c)) {
                at = word(at + 1);
            }
        }
        let more = s[at..].strip_prefix(';');
        at += usize::from(more.is_some());
        if !more.is_some_and(|r| r.starts_with(|c| !ends(c))) {
            return s.split_at(at);
        }
    }
}

/// Reads an inline style, whose plain color sets the property `main`.
fn read(spec: &str, main: &str) -> Inline {
    let mut out = Inline::default();
    let color = |out: &mut Inline, property: &str, value: &str, written: String| match lines::color(
        value,
    ) {
        Some(c) => out.styles.push(style(property, c)),
        None => out.problems.push(Problem::Color(written)),
    };
    if let Some(border) = spec.strip_prefix("##") {
        let (kind, name) = match border.strip_prefix('[').and_then(|b| b.split_once(']')) {
            Some((kind, name)) => (kind.trim().to_ascii_lowercase(), name),
            None => (String::new(), border),
        };
        out.line = line(&kind);
        if out.line.is_none() && !kind.is_empty() {
            out.problems.push(Problem::Undrawn(spec.to_owned()));
        }
        if !name.is_empty() {
            color(&mut out, "stroke", name, spec.to_owned());
        }
        return out;
    }
    for part in spec.trim_start_matches('#').split(';') {
        let lower = part.to_ascii_lowercase();
        if let Some((name, value)) = lower.split_once(':') {
            match COLORS.iter().find(|(k, _)| *k == name) {
                Some((_, property)) => color(&mut out, property, value, part.to_owned()),
                // Shadows are never drawn.
                None if name == "shadowing" && value == "false" => {}
                None => out.problems.push(Problem::Undrawn(part.to_owned())),
            }
        } else if let Some(name) = lower.strip_prefix("line.") {
            match line(name) {
                Some(l) => out.line = Some(l),
                None => out.problems.push(Problem::Undrawn(part.to_owned())),
            }
        } else if !part.is_empty() {
            color(&mut out, main, part, format!("#{part}"));
        }
    }
    out
}

/// The inline style that the `<<name>>` after an activity or a state stands for: `#pink;line:red`,
/// `##[dashed]blue` for the border, `###red` for the text, or properties
/// (`FontColor:red;BackGroundColor:blue`).
pub(crate) fn stereotype(name: &str) -> Option<String> {
    if let Some(text) = name.strip_prefix("###") {
        return Some(format!("#text:{text}"));
    }
    if name.starts_with('#') {
        return Some(name.to_owned());
    }
    let part = |p: &str| {
        let (key, value) = p.split_once(':')?;
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        let key = match key.as_str() {
            "backgroundcolor" => "back",
            "fontcolor" => "text",
            "linecolor" | "bordercolor" => "line",
            k => k,
        };
        Some(format!("{key}:{value}"))
    };
    let parts: Vec<String> = (name.split(';').map(str::trim))
        .filter(|p| !p.is_empty())
        .map(part)
        .collect::<Option<_>>()?;
    (!parts.is_empty()).then(|| format!("#{}", parts.join(";")))
}

/// The styles that `spec` gives an element, container, or note, with a warning at `at` for each
/// part that is not drawn.
pub(crate) fn element(spec: &str, at: TextRange, d: &mut Vec<Diagnostic>) -> Vec<Style> {
    let found = read(spec, "fill");
    let mut styles = found.styles;
    styles.extend(found.line.map(|l| match l {
        Line::Dashed => style("stroke-dasharray", "5 5"),
        Line::Dotted => style("stroke-dasharray", "2 3"),
        Line::Bold => style("stroke-width", "2px"),
    }));
    d.extend(found.problems.into_iter().map(|p| {
        let message = match p {
            Problem::Color(c) => format!("unknown color `{c}`; drawing the default"),
            Problem::Undrawn(s) => format!("`{s}` is not drawn; ignoring it"),
        };
        Diagnostic::warning(at, message)
    }));
    styles
}

/// The styles and stroke that `spec` gives a link, and what in it is not drawn.
pub(crate) fn link(spec: &str) -> (Vec<Style>, Option<Stroke>, Vec<String>) {
    let found = read(spec, "stroke");
    let stroke = found.line.map(|l| match l {
        Line::Dashed | Line::Dotted => Stroke::Dotted,
        Line::Bold => Stroke::Thick,
    });
    let problems = found.problems.into_iter().map(|p| match p {
        Problem::Color(c) => format!("color `{c}`"),
        Problem::Undrawn(s) => format!("style `{s}`"),
    });
    (found.styles, stroke, problems.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::Diagram;
    use crate::flowchart::Flowchart;

    fn graph(body: &str) -> (Flowchart, Vec<String>) {
        let (d, diagnostics) =
            super::super::parse(&format!("@startuml\n{body}\n@enduml\n")).lower();
        let Diagram::Graph(g) = d else {
            panic!("expected a graph: {body}");
        };
        (g, diagnostics.into_iter().map(|d| d.message).collect())
    }

    fn pairs(styles: &[Style]) -> Vec<(&str, &str)> {
        (styles.iter())
            .map(|s| (s.property.as_str(), s.value.as_str()))
            .collect()
    }

    #[test]
    fn where_a_style_ends() {
        for (s, spec) in [
            ("#pink", "#pink"),
            ("#pink:text", "#pink"),
            ("#pink : text", "#pink"),
            ("#red-green;line:00FFFF rest", "#red-green;line:00FFFF"),
            (
                "#pink;line:red;line.bold;text:red : x",
                "#pink;line:red;line.bold;text:red",
            ),
            ("#line:red:x", "#line:red"),
            ("#text: a note", "#text"),
            ("#line.dotted;line:blue{", "#line.dotted;line:blue"),
            ("#pink; x", "#pink;"),
            ("##[dashed]blue {", "##[dashed]blue"),
            ("##[bold]{", "##[bold]"),
            ("##00FFFF", "##00FFFF"),
            ("#red<<x>>", "#red"),
            ("#", "#"),
            ("##[dashed", "##"),
        ] {
            assert_eq!(split(s), (spec, &s[spec.len()..]), "{s}");
        }
    }

    #[test]
    fn elements_containers_and_notes() {
        let all = [
            ("fill", "#ffc0cb"),
            ("stroke", "#ff0000"),
            ("color", "#0000ff"),
            ("stroke-dasharray", "5 5"),
        ];
        let spec = "#pink;line:red;text:blue;line.dashed";
        for body in [
            format!("class A {spec}"),
            format!("class A {spec} {{\n+x\n}}"),
            format!("state A {spec}"),
            format!("state A {spec} : text"),
            format!("rectangle A {spec}"),
            format!("[A] {spec}"),
        ] {
            let (g, d) = graph(&body);
            assert!(d.is_empty(), "{body}: {d:?}");
            assert_eq!(g.nodes.len(), 1, "{body}");
            assert_eq!(g.nodes[0].id, "A", "{body}");
            assert_eq!(pairs(&g.nodes[0].styles), all, "{body}");
        }
        for body in [
            format!("package A {spec} {{\nclass B\n}}"),
            format!("state A {spec} {{\nstate B\n}}"),
            format!("node A {spec} {{\n[B]\n}}"),
        ] {
            let (g, d) = graph(&body);
            assert!(d.is_empty(), "{body}: {d:?}");
            assert_eq!(g.subgraphs[0].title.text, "A", "{body}");
            assert_eq!(pairs(&g.subgraphs[0].styles), all, "{body}");
        }
        for body in [
            format!("class A\nnote left of A {spec} : hi"),
            format!("state A\nnote left of A {spec}\nhi\nend note"),
            format!("[A]\nnote left of [A] {spec} : hi"),
        ] {
            let (g, d) = graph(&body);
            assert!(d.is_empty(), "{body}: {d:?}");
            assert_eq!(g.notes[0].label.text, "hi", "{body}");
            assert_eq!(pairs(&g.notes[0].styles), all, "{body}");
        }
    }

    #[test]
    fn borders() {
        for (spec, want) in [
            ("##blue", &[("stroke", "#0000ff")][..]),
            (
                "##[dashed]blue",
                &[("stroke", "#0000ff"), ("stroke-dasharray", "5 5")],
            ),
            ("##[dotted]", &[("stroke-dasharray", "2 3")]),
            ("##[bold]", &[("stroke-width", "2px")]),
            (
                "#red|green ##[bold]blue",
                &[
                    ("fill", "#ff0000"),
                    ("stroke", "#0000ff"),
                    ("stroke-width", "2px"),
                ],
            ),
            ("#line.bold", &[("stroke-width", "2px")]),
            ("#back:red", &[("fill", "#ff0000")]),
        ] {
            for kw in ["class", "state", "node"] {
                let (g, d) = graph(&format!("{kw} A {spec}"));
                assert!(d.is_empty(), "{kw} {spec}: {d:?}");
                assert_eq!(pairs(&g.nodes[0].styles), want, "{kw} {spec}");
            }
        }
    }

    #[test]
    fn links() {
        for (first, arrow) in [
            ("class A", "-->"),
            ("[*] --> A", "-->"),
            ("node A", "-up->"),
        ] {
            let (g, d) = graph(&format!(
                "{first}\nA {arrow} B #red;line.bold;text:blue : go"
            ));
            assert!(d.is_empty(), "{first}: {d:?}");
            assert!(
                g.nodes.iter().any(|n| n.id == "B" && n.label.text == "B"),
                "{first}"
            );
            let e = g.edges.last().unwrap();
            assert_eq!(e.label.as_ref().unwrap().text, "go", "{first}");
            assert_eq!(e.stroke, Stroke::Thick, "{first}");
            assert_eq!(
                pairs(&e.styles),
                [("stroke", "#ff0000"), ("color", "#0000ff")],
                "{first}"
            );
        }
        let (g, d) = graph("class A\nA --> \"1\" B #line:green;line.dashed");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(pairs(&g.edges[0].styles), [("stroke", "#008000")]);
        assert_eq!(g.edges[0].stroke, Stroke::Dotted);
        assert_eq!(g.edges[0].label, None);
        assert_eq!(g.edges[0].end_label.as_ref().unwrap().text, "1");
    }

    #[test]
    fn unknown_parts_are_warnings() {
        let (_, d) = graph("class A #nope;line:nah;line.wavy;header:red;shadowing:false");
        assert_eq!(
            d,
            [
                "unknown color `#nope`; drawing the default",
                "unknown color `line:nah`; drawing the default",
                "`line.wavy` is not drawn; ignoring it",
                "`header:red` is not drawn; ignoring it",
            ]
        );
        let (_, d) = graph("class A ##[wavy]red");
        assert_eq!(d, ["`##[wavy]red` is not drawn; ignoring it"]);
        let (_, d) = graph("class A\nA --> B #nope : x");
        assert_eq!(d, ["`-->`: color `#nope` is not drawn; ignoring it"]);
    }
}
