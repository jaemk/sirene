//! PlantUML diagrams (PUML-*): sequence diagrams lowered to the sequence model (PSEQ-*), and
//! the other kinds lowered to the graph model, one module each.

mod activity;
mod board;
mod c4lib;
mod chen;
mod chronology;
mod class;
pub(crate) mod creole;
mod data;
mod decor;
mod description;
mod detect;
pub mod edit;
mod embedded;
mod files;
mod gantt;
mod hide;
mod include;
mod inline;
mod latex;
pub(crate) mod lines;
mod link;
mod lower;
mod mindmap;
mod nwdiag;
mod parser;
mod preprocess;
mod regex;
mod skin;
mod state;
mod themes;
mod timing;
mod wire;

use std::path::Path;

use rowan::GreenNode;

pub use detect::{Kind, kind};
pub use include::Included;

use crate::diagnostic::Diagnostic;
use crate::diagram::Diagram;
use crate::syntax::SyntaxNode;
use crate::theme::ThemeConfig;

/// Whether sirene draws diagrams of `kind` yet (PUML-2).
pub(crate) fn supported(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Sequence
            | Kind::Activity
            | Kind::Class
            | Kind::State
            | Kind::Description
            | Kind::Mindmap
            | Kind::Wbs
            | Kind::Gantt
            | Kind::Timing
            | Kind::Json
            | Kind::Yaml
            | Kind::Other(
                "dot"
                    | "ebnf"
                    | "files"
                    | "salt"
                    | "board"
                    | "wire"
                    | "ditaa"
                    | "regex"
                    | "chen"
                    | "nwdiag"
                    | "chronology"
                    | "latex"
                    | "math"
                    | "creole"
            )
    )
}

/// The words after `@start` of the documents sirene draws, `uml` first (LSP-2).
pub(crate) fn start_words() -> Vec<&'static str> {
    let mut out = vec!["uml"];
    out.extend(
        detect::START_KINDS
            .iter()
            .filter(|(_, k)| supported(*k))
            .map(|(w, _)| *w),
    );
    out
}

/// The `skinparam` settings that have an effect in some kind, in PlantUML's CamelCase (LSP-2).
pub(crate) fn skinparams() -> Vec<String> {
    skin::settings()
}

/// The names of the themes `!theme` reads (LSP-2).
pub(crate) fn themes() -> impl Iterator<Item = &'static str> {
    themes::names()
}

/// Records a `@startcreole` document's text (PCREO-1) as a left-aligned header over an empty
/// drawing: the decorations draw Creole runs, lists, rules, tables, and formulas. Blank lines
/// before and after the text are dropped; blank lines between are kept.
fn creole_document(root: &SyntaxNode) {
    let body = lines::body(root, |_| true);
    let mut rows: Vec<(String, rowan::TextRange)> = Vec::new();
    let mut at = 0usize;
    for line in body.split('\n') {
        let start = at;
        at += line.len() + 1;
        let text = line.trim_end_matches('\r').trim_end();
        let size = |n: usize| rowan::TextSize::new(u32::try_from(n).unwrap_or(u32::MAX));
        let range = rowan::TextRange::at(size(start), size(text.len()));
        for l in creole::newlines(text.trim_start()).split('\n') {
            rows.push((l.to_owned(), range));
        }
    }
    let first = rows.iter().position(|(l, _)| !l.trim().is_empty());
    let last = rows.iter().rposition(|(l, _)| !l.trim().is_empty());
    let (Some(first), Some(last)) = (first, last) else {
        return;
    };
    decor::record(decor::Item {
        slot: decor::Slot::Header,
        lines: rows[first..=last].to_vec(),
        horizontal: crate::decor::HAlign::Left,
        vertical: crate::decor::VAlign::Top,
    });
}

/// Whether `kind`'s documents are written in another language, whose lines PlantUML's `'`
/// comments do not apply to.
pub(crate) fn raw(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Other("dot" | "ebnf" | "regex" | "latex" | "math" | "salt" | "ditaa")
    )
}

/// A graph whose labels are Creole text: `<latex>` and `<math>` tags in them are formulas
/// (LEMB-2).
fn creole_graph(
    mut chart: crate::flowchart::Flowchart,
    mut diagnostics: Vec<Diagnostic>,
    root: &SyntaxNode,
) -> (Diagram, Vec<Diagnostic>) {
    link::links_in_text(&mut chart);
    diagnostics.extend(creole::mark_labels(&mut chart, root));
    (Diagram::Graph(chart), diagnostics)
}

/// The result of parsing PlantUML source: a lossless syntax tree plus diagnostics.
#[derive(Debug, Clone)]
pub struct Parse {
    green: GreenNode,
    diagnostics: Vec<Diagnostic>,
    kind: Kind,
    /// The tree of the text the preprocessor expanded the source to, when it had directives
    /// to evaluate (PPRE-2). Lowering reads it; `green` stays the source's own tree.
    expanded: Option<Box<(GreenNode, preprocess::Expansion)>>,
}

impl Parse {
    /// Root of the syntax tree. Its text is the parsed source, with each lone `\r` read as `\n`.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// The files the document includes, those that could not be read too (PPRE-6).
    pub fn files(&self) -> &[Included] {
        self.expanded.as_ref().map_or(&[], |e| &e.1.files)
    }

    /// The document's kind (PUML-1).
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Whether the document had preprocessor directives that were evaluated (PPRE-1).
    pub fn preprocessed(&self) -> bool {
        self.expanded.is_some()
    }

    /// Lowers the tree to its model: a sequence diagram, or a graph for the other kinds. The
    /// returned diagnostics include the parser's, ordered by position.
    pub fn lower(&self) -> (Diagram, Vec<Diagnostic>) {
        let (diagram, diagnostics, _) = self.lower_themed();
        (diagram, diagnostics)
    }

    /// [`lower`](Self::lower), and the theme the document's `skinparam` and `<style>` settings
    /// give the whole diagram (PSKIN-1).
    pub fn lower_themed(&self) -> (Diagram, Vec<Diagnostic>, ThemeConfig) {
        let root = match &self.expanded {
            Some(e) => SyntaxNode::new_root(e.0.clone()),
            None => self.syntax(),
        };
        decor::reset();
        skin::reset();
        let (diagram, mut lowering) = match self.kind {
            Kind::Activity => {
                let (chart, d) = activity::lower(&root);
                creole_graph(chart, d, &root)
            }
            Kind::Class => {
                let (chart, d) = class::lower(&root);
                creole_graph(chart, d, &root)
            }
            Kind::State => {
                let (chart, d) = state::lower(&root);
                creole_graph(chart, d, &root)
            }
            Kind::Description => {
                let (chart, d) = description::lower(&root);
                creole_graph(chart, d, &root)
            }
            Kind::Mindmap => {
                let (map, d) = mindmap::lower_mindmap(&root);
                (Diagram::Mindmap(map), d)
            }
            Kind::Gantt => {
                let (g, d) = gantt::lower(&root);
                (Diagram::Gantt(g), d)
            }
            Kind::Timing => {
                let (t, d) = timing::lower(&root);
                (Diagram::Timing(t), d)
            }
            Kind::Json => {
                let (chart, d) = data::lower_json(&root);
                creole_graph(chart, d, &root)
            }
            Kind::Yaml => {
                let (chart, d) = data::lower_yaml(&root);
                creole_graph(chart, d, &root)
            }
            Kind::Other("dot") => {
                let (chart, d) = embedded::lower_dot(&root);
                (Diagram::Graph(chart), d)
            }
            Kind::Other("ebnf") => {
                let (chart, d) = embedded::lower_ebnf(&root);
                (Diagram::Railroad(chart), d)
            }
            Kind::Other("chen") => {
                let (chart, d) = chen::lower(&root);
                creole_graph(chart, d, &root)
            }
            Kind::Other("chronology") => {
                let (t, d) = chronology::lower(&root);
                (Diagram::Timeline(t), d)
            }
            Kind::Other("nwdiag") => {
                let (chart, d) = nwdiag::lower(&root);
                creole_graph(chart, d, &root)
            }
            Kind::Other("regex") => {
                let (chart, d) = regex::lower(&root);
                (Diagram::Railroad(chart), d)
            }
            Kind::Other(word @ ("latex" | "math")) => {
                let flavor = if word == "math" {
                    crate::equation::Flavor::AsciiMath
                } else {
                    crate::equation::Flavor::Tex
                };
                let (e, d) = latex::lower(&root, flavor);
                (Diagram::Equation(e), d)
            }
            Kind::Other("creole") => {
                creole_document(&root);
                (Diagram::default(), Vec::new())
            }
            Kind::Other("salt") => {
                // The decorations, `'` comments, and preprocessor lines are not cells.
                let mut read = Vec::new();
                let claimed = decor::claim(&root, decor::Raw::Salt, &mut read);
                let body = lines::body(&root, |l| {
                    let t = l.text.trim_start();
                    !(claimed.contains(&l.range.start())
                        || t.starts_with('\'')
                        || t.strip_prefix('!')
                            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphabetic())))
                });
                let (w, mut d) = crate::salt::parse(&body);
                d.extend(read);
                (Diagram::Wireframe(w), d)
            }
            Kind::Other("wire") => {
                let (w, d) = wire::lower(&root);
                (Diagram::Wire(w), d)
            }
            Kind::Other("board") => {
                let (w, d) = board::lower(&root);
                (Diagram::Wireframe(w), d)
            }
            Kind::Other("ditaa") => {
                let text = root.text().to_string();
                let body = lines::body(&root, |_| true);
                // The options follow `@startditaa` on its line.
                let (options, at) = text
                    .to_ascii_lowercase()
                    .find("@startditaa")
                    .map(|i| i + "@startditaa".len())
                    .map_or(("", 0), |i| {
                        let end = text[i..].find('\n').map_or(text.len(), |n| i + n);
                        (&text[i..end], i)
                    });
                let (drawing, d) = crate::ditaa::parse(&body, options, at);
                (Diagram::Ditaa(drawing), d)
            }
            Kind::Other("files") => {
                let (view, d) = files::lower(&root);
                (Diagram::TreeView(view), d)
            }
            Kind::Wbs => {
                let (chart, d) = mindmap::lower_wbs(&root);
                creole_graph(chart, d, &root)
            }
            Kind::Sequence => {
                let (seq, d) = lower::lower(&root);
                (Diagram::Sequence(seq), d)
            }
            // The parser reports the kinds not drawn yet; their drawing is empty.
            _ => (Diagram::default(), Vec::new()),
        };
        let mut diagram = diagram;
        let mut theme = ThemeConfig::default();
        // Where another reader reads the body, the settings are the lines `decor::claim` took.
        let apart = matches!(
            self.kind,
            Kind::Json | Kind::Yaml | Kind::Other("ebnf" | "regex" | "salt" | "board" | "wire")
        );
        if apart || !raw(self.kind) {
            let settings = if apart {
                let claimed = decor::take_settings();
                lines::body(&root, |l| claimed.contains(&l.range.start()))
            } else {
                root.to_string()
            };
            let params = skin::read(&settings);
            let mut skin = skin::resolve(&params, self.kind);
            skin.apply(&mut diagram, self.kind);
            lowering.extend(skin.diagnostics);
            theme.variables = skin.theme;
        }
        let plain = matches!(self.kind, Kind::Other("files" | "wire" | "board"));
        if !raw(self.kind)
            && !plain
            && let Some(at) = creole::first_icon(&root.to_string())
        {
            let size = |n: usize| rowan::TextSize::new(u32::try_from(n).unwrap_or(u32::MAX));
            lowering.push(Diagnostic::warning(
                rowan::TextRange::new(size(at.start), size(at.end)),
                "icons, sprites, and images are not drawn; left out of the text",
            ));
        }
        let (mut diagram, decorations) = decor::apply(diagram, decor::take(), &root);
        lowering.extend(decorations);
        if let Some(e) = &self.expanded {
            let map = &e.1;
            for d in &mut lowering {
                map.move_to_source(d);
            }
            // A header, legend, or the like holds the graph.
            let mut inner = &mut diagram;
            while let Diagram::Decorated(d) = inner {
                inner = &mut d.diagram;
            }
            if let Diagram::Graph(chart) = inner {
                let ranges = (chart.nodes.iter_mut())
                    .flat_map(|n| n.mentions.iter_mut())
                    .chain(chart.edges.iter_mut().map(|e| &mut e.range))
                    .chain(chart.subgraphs.iter_mut().map(|s| &mut s.range))
                    .chain(chart.notes.iter_mut().map(|n| &mut n.range));
                for r in ranges {
                    *r = map.to_source(*r);
                }
            }
        }
        let diagnostics = crate::diagnostic::merge(&self.diagnostics, lowering);
        log::debug!(
            "lowered a PlantUML {} diagram; {} diagnostics",
            self.kind.name(),
            diagnostics.len()
        );
        (diagram, diagnostics, theme)
    }
}

/// Parses PlantUML source. Never fails; problems are reported as diagnostics. An `!include` of a
/// file is one: [`parse_in`] reads them.
pub fn parse(src: &str) -> Parse {
    parse_with(src, None)
}

/// [`parse`], reading the PlantUML files that `src` includes from the directory `dir` (PPRE-6).
pub fn parse_in(src: &str, dir: &Path) -> Parse {
    parse_with(src, Some(dir))
}

pub(crate) fn parse_with(src: &str, dir: Option<&Path>) -> Parse {
    if let Some((green, diagnostics)) = crate::lines::oversized(src) {
        return Parse {
            green,
            diagnostics,
            kind: Kind::Sequence,
            expanded: None,
        };
    }
    // A lone `\r` is a line break; offsets are unchanged.
    let src = crate::lines::lone_cr_as_lf(src);
    let kind = kind(&src);
    // The documents of another language have no preprocessor lines.
    let expansion = if raw(kind) {
        None
    } else {
        preprocess::expand(&src, dir)
    };
    let Some(expansion) = expansion else {
        let (green, diagnostics) = parser::parse(&src, kind);
        return Parse {
            green,
            diagnostics,
            kind,
            expanded: None,
        };
    };
    let kind = self::kind(&expansion.text);
    let (green, _) = parser::parse(&src, kind);
    let (expanded, parsed) = parser::parse(&expansion.text, kind);
    let mut diagnostics = expansion.diagnostics.clone();
    if !expansion.only_definitions {
        diagnostics.extend(parsed.into_iter().map(|mut d| {
            expansion.move_to_source(&mut d);
            d
        }));
    }
    diagnostics.sort_by_key(|d| d.range.start());
    Parse {
        green,
        diagnostics,
        kind,
        expanded: Some(Box::new((expanded, expansion))),
    }
}

/// Whether `src` has a PlantUML `@start...` line, which may follow other text as PlantUML
/// allows (PSEQ-1, LANGS-1).
pub fn is_plantuml(src: &str) -> bool {
    src[crate::lines::bom_len(src)..]
        .lines()
        .any(|l| l.trim_start().starts_with("@start"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(d: &Diagram) -> Vec<String> {
        let Diagram::Graph(g) = d else {
            panic!("expected a graph");
        };
        g.nodes.iter().map(|n| n.id.clone()).collect()
    }

    #[test]
    fn preprocessed_source_draws_its_expansion() {
        let src = "@startuml\n!define BOX(n) class n\n!$k = 2\nBOX(A)\nBOX(B)\n!if $k == 2\nA --> B\n!endif\n@enduml\n";
        let p = parse(src);
        assert!(p.preprocessed());
        assert_eq!(p.kind(), Kind::Class);
        // The tree is the source's own.
        assert_eq!(p.syntax().to_string(), src);
        let (d, diagnostics) = p.lower();
        assert_eq!(names(&d), ["A", "B"]);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn expanded_diagnostics_point_at_the_source() {
        let src = "@startuml\n!define BAD(n) n ->\nBAD(A)\nA -> B\n@enduml\n";
        let (_, diagnostics) = parse(src).lower();
        let call = src.find("BAD(A)").unwrap();
        assert!(!diagnostics.is_empty());
        for d in &diagnostics {
            let r = d.range;
            let (s, e) = (usize::from(r.start()), usize::from(r.end()));
            assert!(e <= src.len() && s <= e, "{d:?}");
            assert!(s >= call && e <= call + "BAD(A)".len(), "{d:?}");
        }
    }

    #[test]
    fn expanded_graphs_have_source_ranges() {
        let body = "!define LINK(a, b) a --> b : a long label\nnode N {\n[A]\n}\n[B]\n\
                    LINK(A, B)\nnote right of B : hi\n";
        for legend in ["", "legend\nabout\nend legend\n"] {
            let src = format!("@startuml\n{legend}{body}@enduml\n");
            let (mut d, diagnostics) = parse(&src).lower();
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            while let Diagram::Decorated(inner) = d {
                d = inner.diagram;
            }
            let Diagram::Graph(g) = d else {
                panic!("expected a graph");
            };
            let text = |r: rowan::TextRange| src[std::ops::Range::<usize>::from(r)].trim();
            assert_eq!(text(g.edges[0].range), "LINK(A, B)", "{legend}");
            assert!(text(g.subgraphs[0].range).starts_with("node N"), "{legend}");
            assert_eq!(text(g.notes[0].range), "note right of B : hi", "{legend}");
            let b = g.nodes.iter().find(|n| n.id == "B").unwrap();
            assert!(
                b.mentions.iter().all(|&m| text(m).contains('B')),
                "{legend}"
            );
        }
    }

    #[test]
    fn a_definition_only_document_has_no_diagnostics() {
        let p = parse("@startdef a\n!define X 1\n@enddef\n");
        let (_, d) = p.lower();
        assert!(d.is_empty(), "{d:?}");
        assert!(p.diagnostics().is_empty());
    }

    #[test]
    fn preprocessor_errors_keep_the_rest() {
        let src = "@startuml\n!$a = 1 / 0\nA -> B\n@enduml\n";
        let (d, diagnostics) = parse(src).lower();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains("division by zero"));
        let Diagram::Sequence(s) = d else {
            panic!("expected a sequence diagram");
        };
        assert_eq!(s.participants.len(), 2);
    }

    #[test]
    fn preprocessed_documents_are_not_drawing_editable() {
        let src = "@startuml\n!define N node\nN A\n@enduml\n";
        assert!(!edit::editable(src));
        assert!(edit::editable("@startuml\nnode A\n@enduml\n"));
    }

    #[test]
    fn skinparam_sets_the_theme_and_element_styles() {
        let src = "@startuml\nskinparam backgroundColor #eef\nskinparam ArrowColor red\n\
                   skinparam rectangle {\n  BackgroundColor pink\n  BorderColor #red\n}\n\
                   skinparam Monochrome true\n<style>\nnode {\n  BackgroundColor lightblue\n}\n</style>\n\
                   rectangle R\nnode N #yellow\ndatabase D\n@enduml\n";
        let (d, diagnostics, theme) = parse(src).lower_themed();
        let Diagram::Graph(g) = d else {
            panic!("expected a graph");
        };
        let styles = |id: &str| -> Vec<(String, String)> {
            let n = g.node(id).unwrap();
            n.styles
                .iter()
                .map(|s| (s.property.clone(), s.value.clone()))
                .collect()
        };
        let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        assert_eq!(styles("R"), [pair("fill", "pink"), pair("stroke", "red")]);
        // The element's own color comes last, so it wins.
        assert_eq!(
            styles("N"),
            [pair("fill", "lightblue"), pair("fill", "#ffff00")]
        );
        assert!(styles("D").is_empty());
        assert_eq!(
            theme.variables,
            [pair("background", "#eef"), pair("lineColor", "red")]
        );
        let messages: Vec<_> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, ["`monochrome` is not drawn; ignoring it"]);
        let range = diagnostics[0].range;
        assert_eq!(
            &src[usize::from(range.start())..usize::from(range.end())],
            "Monochrome"
        );
    }

    #[test]
    fn skinparam_in_other_kinds() {
        let (d, diagnostics, theme) = parse(
            "@startuml\nskinparam ParticipantBackgroundColor #ddd\nskinparam sequenceArrowColor blue\nA -> B\n@enduml\n",
        )
        .lower_themed();
        let Diagram::Sequence(d) = d else {
            panic!("expected a sequence diagram");
        };
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(d.participants.iter().all(|p| p.color.is_some()));
        let set: Vec<&str> = theme.variables.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(set, ["lineColor"]);
        let (_, _, none) = parse("@startuml\nA -> B\n@enduml\n").lower_themed();
        assert!(none.variables.is_empty());
    }

    #[test]
    fn skinparam_styles_only_the_elements_named() {
        let styled = |src: &str| -> Vec<(String, usize)> {
            let (d, _, _) = parse(src).lower_themed();
            let Diagram::Graph(g) = d else {
                panic!("expected a graph");
            };
            g.nodes
                .iter()
                .map(|n| (n.id.clone(), n.styles.len()))
                .collect()
        };
        // Start and stop circles and the diamond are not actions.
        let activity = styled(
            "@startuml\nskinparam activityBackgroundColor red\nstart\n:a;\nif (x) then\n:b;\nendif\nstop\n@enduml\n",
        );
        assert_eq!(
            activity.iter().filter(|(_, n)| *n > 0).count(),
            2,
            "{activity:?}"
        );
        let class = styled(
            "@startuml\nskinparam classBackgroundColor red\nskinparam interfaceBackgroundColor blue\nclass C\ninterface I\nenum E\n@enduml\n",
        );
        let count = |id: &str| class.iter().find(|(n, _)| n == id).unwrap().1;
        // Those of `class` are for every keyword, under its own.
        assert_eq!((count("C"), count("I"), count("E")), (1, 2, 1));
        let state = styled(
            "@startuml\nskinparam stateBackgroundColor red\n[*] --> S\nS --> [*]\n@enduml\n",
        );
        assert_eq!(state.iter().filter(|(_, n)| *n > 0).count(), 1, "{state:?}");
        // An element a kind does not draw is a warning, not a silent no-op.
        let (_, d, _) =
            parse("@startuml\nskinparam rectangleBackgroundColor red\nstart\n:a;\n@enduml\n")
                .lower_themed();
        assert_eq!(d.len(), 1, "{d:?}");
    }

    #[test]
    fn skinparam_in_blocks_and_data_documents() {
        let (_, _, theme) = parse(
            "@startuml\nnote over A\nskinparam backgroundColor red\nend note\nA -> B\n@enduml\n",
        )
        .lower_themed();
        assert!(theme.variables.is_empty(), "{:?}", theme.variables);
        let (_, d, theme) =
            parse("@startjson\nskinparam backgroundColor #eef\n<style>\nroot { FontColor red }\n</style>\n{\"a\":1}\n@endjson\n")
                .lower_themed();
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(theme.variables.len(), 2);
        let (_, d, _) = parse("@startyaml\nskinparam: x\n@endyaml\n").lower_themed();
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn skinparam_after_lines_that_are_not_blocks() {
        let background = |src: &str| -> Vec<(String, String)> {
            let (_, _, theme) = parse(src).lower_themed();
            theme.variables
        };
        let red = [("background".to_owned(), "red".to_owned())];
        for src in [
            "@startuml\nclass Book {\n  title\n  author\n}\nskinparam backgroundColor red\n@enduml\n",
            "@startuml\nclass Book {\n  note\n}\nskinparam backgroundColor red\n@enduml\n",
            "@startuml\nstart\n:first\nnote\nlast;\nskinparam backgroundColor red\n@enduml\n",
            "@startuml\nA -> B\nhnote over A\nx\nend note\nskinparam backgroundColor red\n@enduml\n",
        ] {
            assert_eq!(background(src), red, "{src}");
        }
        // A block opener with no closer is not a block, nor takes a later block's closer;
        // a message or field named `skinparam` is no setting.
        for src in [
            "@startuml\nclass A {\n  title\n}\nskinparam backgroundColor red\ntitle\nT\nend title\n@enduml\n",
            "@startuml\nclass A {\n  legend\n}\nskinparam backgroundColor red\nlegend\nT\nendlegend\n@enduml\n",
            "@startuml\nskinparam backgroundColor red\nskinparam -[#red]> B : hi\nskinparam ..> B : uses\n@enduml\n",
            "@startuml\nskinparam backgroundColor red\nclass C {\n  skinparam : String\n}\n@enduml\n",
        ] {
            let (_, diagnostics, theme) = parse(src).lower_themed();
            assert_eq!(theme.variables, red, "{src}");
            assert!(
                diagnostics.iter().all(|d| !d.message.contains("not drawn")),
                "{src}: {diagnostics:?}"
            );
        }
        for src in [
            "@startuml\nstart\n:first\nnote on bar;\nskinparam backgroundColor red\n@enduml\n",
            "@startuml\nclass Memo {\n  note as text\n}\nskinparam backgroundColor red\n@enduml\n",
        ] {
            assert_eq!(background(src), red, "{src}");
        }
        // A value with a `:` is read.
        let (_, _, theme) = parse(
            "@startuml\nskinparam backgroundColor red\nskinparam svgLinkTarget http://x.com\nclass A\n@enduml\n",
        )
        .lower_themed();
        assert_eq!(theme.variables, red);
        // A block's body is text: a note (over a quoted participant, a member, with a link),
        // a legend, a title, a ref.
        for src in [
            "@startuml\nnote over \"A b\"\nskinparam backgroundColor blue\nend note\nA -> B\n@enduml\n",
            "@startuml\nclass A\nnote left of A::foo\nskinparam backgroundColor blue\nend note\n@enduml\n",
            "@startuml\nA -> B\nnote left of A [[http://x.com]]\nskinparam backgroundColor blue\nend note\n@enduml\n",
            "@startuml\nA -> B\nlegend\nskinparam backgroundColor blue\nendlegend\n@enduml\n",
            "@startuml\nA -> B\ntitle\nskinparam backgroundColor blue\nend title\n@enduml\n",
            "@startuml\nA -> B\nref over A\nskinparam backgroundColor blue\nend ref\n@enduml\n",
        ] {
            assert!(background(src).is_empty(), "{src}");
        }
    }

    #[test]
    fn style_selectors_on_their_own_line() {
        let (d, diagnostics, theme) = parse(
            "@startuml\n<style>\nroot {\n  rectangle\n\n  {\n    BackgroundColor red\n  }\n}\n</style>\nrectangle R\n@enduml\n",
        )
        .lower_themed();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(theme.variables.is_empty(), "{:?}", theme.variables);
        let Diagram::Graph(g) = d else {
            panic!("expected a graph");
        };
        assert_eq!(g.node("R").unwrap().styles.len(), 1);
        // A selector of several words on its own line is read as on the `{` line.
        let own = parse(
            "@startuml\n<style>\nroot rectangle\n{\n BackgroundColor red\n}\n</style>\nrectangle R\n@enduml\n",
        )
        .lower_themed();
        let same = parse(
            "@startuml\n<style>\nroot rectangle {\n BackgroundColor red\n}\n</style>\nrectangle R\n@enduml\n",
        )
        .lower_themed();
        assert!(own.2.variables.is_empty(), "{:?}", own.2.variables);
        assert_eq!(own.1.len(), same.1.len());
        // A property with no value before `}` stays a property, not a selector.
        let params = skin::read(
            "<style>\nrectangle {\n BackgroundColor red\n Shadowing\n}\n{\n LineColor blue\n}\n</style>\n",
        );
        let keys: Vec<&str> = params.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "rectanglebackgroundcolor",
                "rectangleshadowing",
                "bordercolor"
            ]
        );
    }

    #[test]
    fn yaml_keeps_skinparam_like_data() {
        for src in [
            "@startyaml\nskinparam-mode: on\n@endyaml\n",
            "@startyaml\nskinparam x: 1\n@endyaml\n",
            "@startyaml\ntext: |\n  skinparam is a word\n@endyaml\n",
        ] {
            let (d, diagnostics, theme) = parse(src).lower_themed();
            assert!(diagnostics.is_empty(), "{src}: {diagnostics:?}");
            assert!(theme.variables.is_empty(), "{src}");
            let Diagram::Graph(g) = d else {
                panic!("expected a graph");
            };
            assert!(!g.nodes.is_empty(), "{src}");
        }
        // A JSON setting may be indented; a YAML one's value may hold a URL.
        for src in [
            "@startjson\n  skinparam backgroundColor red\n{\"a\": 1}\n@endjson\n",
            "@startyaml\nskinparam backgroundColor red\nskinparam backgroundImage http://x\na: 1\n@endyaml\n",
        ] {
            let (d, diagnostics, theme) = parse(src).lower_themed();
            assert!(
                diagnostics
                    .iter()
                    .all(|d| d.severity != crate::Severity::Error),
                "{src}: {diagnostics:?}"
            );
            assert_eq!(
                theme.variables,
                [("background".to_owned(), "red".to_owned())],
                "{src}"
            );
            let Diagram::Graph(g) = d else {
                panic!("expected a graph");
            };
            assert!(!g.nodes.is_empty(), "{src}");
        }
    }

    #[test]
    fn lone_cr_is_a_line_break() {
        let (d, _) = parse("@startuml\r:a;\r@enduml\r").lower();
        let Diagram::Graph(g) = d else {
            panic!("expected a graph");
        };
        assert!(!g.nodes.is_empty());
        let labels: Vec<_> = g.nodes.iter().map(|n| n.label.clone()).collect();
        assert!(labels.iter().any(|l| l.text.contains('a')), "{labels:?}");
    }

    #[test]
    fn lone_cr_keeps_text_and_diagnostic_ranges() {
        let lf = "@startuml\nA -> B\nB -> C\n";
        let cr = lf.replace('\n', "\r");
        let crlf = lf.replace('\n', "\r\n");
        let (p_lf, p_cr, p_crlf) = (parse(lf), parse(&cr), parse(&crlf));
        // A lone `\r` reads as `\n`; `\r\n` stays as written.
        assert_eq!(p_cr.syntax().to_string(), lf);
        assert_eq!(p_crlf.syntax().to_string(), crlf);
        let msg = "missing `@enduml`; the diagram runs to the end of the file";
        for p in [&p_lf, &p_cr, &p_crlf] {
            assert_eq!(p.diagnostics().len(), 1);
            assert_eq!(p.diagnostics()[0].message, msg);
        }
        assert_eq!(p_lf.diagnostics()[0].range, p_cr.diagnostics()[0].range);
    }

    #[test]
    fn lone_cr_diagnostic_points_at_its_line() {
        // The bad value is on the third line; its range must slice to it.
        let src = "@startjson\r{\r\"a\" 1\r}\r@endjson\r";
        let p = parse(src);
        let (_, d) = p.lower();
        assert_eq!(d.len(), 1, "{d:?}");
        let text = p.syntax().to_string();
        let r = d[0].range;
        assert_eq!(&text[usize::from(r.start())..usize::from(r.end())], "1");
        let lf = parse(&src.replace('\r', "\n"));
        assert_eq!(lf.lower().1[0].range, r);
    }

    #[test]
    fn lone_cr_sequence_lowers_like_lf() {
        let lf = "@startuml\nA -> B: hi\nB --> A: ok\n@enduml\n";
        let (a, da) = parse(lf).lower();
        let (b, db) = parse(&lf.replace('\n', "\r")).lower();
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
        assert_eq!(da.len(), db.len());
    }
}
