//! The entry point for every diagram sirene draws (LANGS-2).

use std::borrow::Cow;
use std::path::Path;

use crate::architecture::{self, Architecture};
use crate::ascii::{self, Options};
use crate::block::{self, Block};
use crate::c4::{self, C4};
use crate::cynefin::{self, Cynefin};
use crate::decor::Decorated;
use crate::diagnostic::{Diagnostic, Severity};
use crate::equation::Equation;
use crate::eventmodel::{self, EventModel};
use crate::flowchart::{self, Flowchart};
use crate::gantt::{self, Gantt};
use crate::git::{self, GitGraph};
use crate::info::{self, Info};
use crate::ishikawa::{self, Ishikawa};
use crate::journey::{self, Journey};
use crate::kanban::{self, Kanban};
use crate::mindmap::{self, Mindmap};
use crate::packet::{self, Packet};
use crate::pie::{self, Pie};
use crate::plantuml;
pub use crate::plantuml::Included;
use crate::quadrant::{self, QuadrantChart};
use crate::radar::{self, Radar};
use crate::railroad::{self, Railroad};
use crate::salt::Wireframe;
use crate::sankey::{self, Sankey};
use crate::scene::{self, Accessible, Scene, TextMetrics, Theme};
use crate::sequence::{self, Sequence};
use crate::syntax::SyntaxNode;
use crate::theme::ThemeConfig;
use crate::timeline::{self, Timeline};
use crate::timing::Timing;
use crate::treemap::{self, Treemap};
use crate::treeview::{self, TreeView};
use crate::venn::{self, Venn};
use crate::visio::Visio;
use crate::wardley::{self, Wardley};
use crate::xychart::{self, XyChart};
use crate::{class, dot, er, requirement, state, usecase, zenuml};
use rowan::TextRange;

/// The type of diagram a source is. Mermaid's header keyword picks it (LANGS-1); every source of
/// another language is one type, whatever it draws.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Kind {
    #[default]
    Flowchart,
    Sequence,
    State,
    Class,
    Er,
    Git,
    Timeline,
    Pie,
    Gantt,
    Mindmap,
    Journey,
    Quadrant,
    XyChart,
    Requirement,
    Kanban,
    Packet,
    Radar,
    Sankey,
    Treemap,
    Block,
    Architecture,
    C4,
    ZenUml,
    Info,
    Ishikawa,
    Venn,
    Wardley,
    TreeView,
    UseCase,
    Railroad,
    /// A flowchart whose top-level subgraphs are lanes (`swimlane-beta`).
    Swimlane,
    Cynefin,
    EventModel,
    /// A flowchart of `flow` containers with agentflow's shapes and edges (`agentflow-beta`).
    Agentflow,
    /// A Graphviz DOT graph (DOT-1), detected by its `graph` or `digraph` header (LANGS-1).
    Dot,
    /// A PlantUML diagram of any type (PSEQ-1), detected by its `@start` line (LANGS-1).
    PlantUml,
    /// One TeX formula (LEMB-3), from a `.tex` file or `--lang latex`.
    Latex,
    /// A Visio `.vsdx` drawing (VISIO-12), read from bytes.
    Visio,
}

/// A diagram language (LANGS-1).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Mermaid,
    /// Graphviz DOT (DOT-1).
    Dot,
    /// PlantUML (PSEQ-7).
    PlantUml,
    /// One TeX formula, drawn as an equation (LEMB-3).
    Latex,
    /// A Visio `.vsdx` drawing, read from bytes (VISIO-12).
    Visio,
}

impl Lang {
    /// The language a diagram file's extension names: `.mmd` or `.mermaid` for Mermaid, `.dot`
    /// or `.gv` for DOT, `.puml`, `.plantuml`, `.pu`, or `.iuml` for PlantUML, and `.tex` or
    /// `.latex` for one TeX formula, and `.vsdx` for a Visio drawing, in any case (DOT-5, PSEQ-7,
    /// LEMB-3, VISIO-12).
    pub fn of_path(path: &Path) -> Option<Lang> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "mmd" | "mermaid" => Some(Lang::Mermaid),
            "dot" | "gv" => Some(Lang::Dot),
            "puml" | "plantuml" | "pu" | "iuml" => Some(Lang::PlantUml),
            "tex" | "latex" => Some(Lang::Latex),
            "vsdx" => Some(Lang::Visio),
            _ => None,
        }
    }

    /// The language a Markdown code block's info string names: `mermaid`, `dot` or `graphviz`,
    /// or `plantuml` or `puml`, in any case (MARKDO-1). It is read from the first word (GitHub,
    /// `mermaid title`), up to any `{` (`mermaid{...}`), or the first class or bare word in braces
    /// (Pandoc's `{.mermaid}`, MyST's `{mermaid}`).
    pub fn of_info(info: &str) -> Option<Lang> {
        match crate::markdown::info_word(info)?.as_str() {
            "mermaid" => Some(Lang::Mermaid),
            "dot" | "graphviz" => Some(Lang::Dot),
            "plantuml" | "puml" => Some(Lang::PlantUml),
            _ => None,
        }
    }
}

/// The type's [`name`](Kind::name).
impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl Kind {
    /// Every type, in declaration order.
    pub const ALL: &[Kind] = &[
        Kind::Flowchart,
        Kind::Sequence,
        Kind::State,
        Kind::Class,
        Kind::Er,
        Kind::Git,
        Kind::Timeline,
        Kind::Pie,
        Kind::Gantt,
        Kind::Mindmap,
        Kind::Journey,
        Kind::Quadrant,
        Kind::XyChart,
        Kind::Requirement,
        Kind::Kanban,
        Kind::Packet,
        Kind::Radar,
        Kind::Sankey,
        Kind::Treemap,
        Kind::Block,
        Kind::Architecture,
        Kind::C4,
        Kind::ZenUml,
        Kind::Info,
        Kind::Ishikawa,
        Kind::Venn,
        Kind::Wardley,
        Kind::TreeView,
        Kind::UseCase,
        Kind::Railroad,
        Kind::Swimlane,
        Kind::Cynefin,
        Kind::EventModel,
        Kind::Agentflow,
        Kind::Dot,
        Kind::PlantUml,
        Kind::Latex,
        Kind::Visio,
    ];

    /// The language this type is written in.
    pub fn lang(self) -> Lang {
        match self {
            Kind::Dot => Lang::Dot,
            Kind::PlantUml => Lang::PlantUml,
            Kind::Latex => Lang::Latex,
            Kind::Visio => Lang::Visio,
            _ => Lang::Mermaid,
        }
    }

    /// The type's name in messages, e.g. `sequence diagram` or `DOT graph`.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Flowchart => "flowchart",
            Kind::Sequence => "sequence diagram",
            Kind::State => "state diagram",
            Kind::Class => "class diagram",
            Kind::Er => "ER diagram",
            Kind::Git => "git graph",
            Kind::Timeline => "timeline",
            Kind::Pie => "pie chart",
            Kind::Gantt => "gantt chart",
            Kind::Mindmap => "mindmap",
            Kind::Journey => "user journey",
            Kind::Quadrant => "quadrant chart",
            Kind::XyChart => "XY chart",
            Kind::Requirement => "requirement diagram",
            Kind::Kanban => "kanban board",
            Kind::Packet => "packet diagram",
            Kind::Radar => "radar chart",
            Kind::Sankey => "sankey diagram",
            Kind::Treemap => "treemap",
            Kind::Block => "block diagram",
            Kind::Architecture => "architecture diagram",
            Kind::C4 => "C4 diagram",
            Kind::ZenUml => "ZenUML diagram",
            Kind::Info => "info diagram",
            Kind::Ishikawa => "ishikawa diagram",
            Kind::Venn => "venn diagram",
            Kind::Wardley => "Wardley map",
            Kind::TreeView => "tree view",
            Kind::UseCase => "use case diagram",
            Kind::Railroad => "railroad diagram",
            Kind::Swimlane => "swimlane diagram",
            Kind::Cynefin => "Cynefin diagram",
            Kind::EventModel => "event modeling diagram",
            Kind::Agentflow => "agentflow diagram",
            Kind::Dot => "DOT graph",
            Kind::PlantUml => "PlantUML diagram",
            Kind::Latex => "LaTeX formula",
            Kind::Visio => "Visio drawing",
        }
    }

    /// The type of the diagram `src` is: DOT when it starts with a DOT graph header, PlantUML when
    /// it has an `@start` line, otherwise the Mermaid type its header names, and a flowchart when
    /// it names none.
    pub fn of(src: &str) -> Kind {
        Kind::of_lang(src, None)
    }

    /// The type of the diagram `src` is, read as `lang` when given (DOT-5): DOT whatever the
    /// source looks like, or a Mermaid type even when it starts like a DOT graph.
    pub fn of_lang(src: &str, lang: Option<Lang>) -> Kind {
        prepare(src, lang).0
    }

    /// Every header word [`Kind::mermaid_word`] reads, with the type it names (LSP-2).
    pub(crate) fn mermaid_headers() -> Vec<(&'static str, Kind)> {
        let mut out: Vec<(&'static str, Kind)> = ["flowchart", "graph", "flowchart-elk"]
            .into_iter()
            .map(|h| (h, Kind::Flowchart))
            .collect();
        out.push((flowchart::SWIMLANE, Kind::Swimlane));
        out.push((flowchart::AGENTFLOW, Kind::Agentflow));
        for (headers, kind) in [
            (sequence::HEADERS, Kind::Sequence),
            (state::HEADERS, Kind::State),
            (class::HEADERS, Kind::Class),
            (er::HEADERS, Kind::Er),
            (git::HEADERS, Kind::Git),
            (timeline::HEADERS, Kind::Timeline),
            (pie::HEADERS, Kind::Pie),
            (gantt::HEADERS, Kind::Gantt),
            (mindmap::HEADERS, Kind::Mindmap),
            (journey::HEADERS, Kind::Journey),
            (quadrant::HEADERS, Kind::Quadrant),
            (xychart::HEADERS, Kind::XyChart),
            (requirement::HEADERS, Kind::Requirement),
            (kanban::HEADERS, Kind::Kanban),
            (packet::HEADERS, Kind::Packet),
            (radar::HEADERS, Kind::Radar),
            (sankey::HEADERS, Kind::Sankey),
            (treemap::HEADERS, Kind::Treemap),
            (block::HEADERS, Kind::Block),
            (architecture::HEADERS, Kind::Architecture),
            (c4::HEADERS, Kind::C4),
            (zenuml::HEADERS, Kind::ZenUml),
            (info::HEADERS, Kind::Info),
            (ishikawa::HEADERS, Kind::Ishikawa),
            (venn::HEADERS, Kind::Venn),
            (wardley::HEADERS, Kind::Wardley),
            (treeview::HEADERS, Kind::TreeView),
            (usecase::HEADERS, Kind::UseCase),
            (railroad::HEADERS, Kind::Railroad),
            (cynefin::HEADERS, Kind::Cynefin),
            (eventmodel::HEADERS, Kind::EventModel),
        ] {
            out.extend(headers.iter().map(|&h| (h, kind)));
        }
        out
    }

    fn mermaid_word(word: &str) -> Kind {
        // `gitGraph:` and `gitGraph TB:` name the direction in the same word or the next.
        let word = word.strip_suffix(':').unwrap_or(word);
        if sequence::HEADERS.contains(&word) {
            Kind::Sequence
        } else if state::HEADERS.contains(&word) {
            Kind::State
        } else if class::HEADERS.contains(&word) {
            Kind::Class
        } else if er::HEADERS.contains(&word) {
            Kind::Er
        } else if git::HEADERS.contains(&word) {
            Kind::Git
        } else if timeline::HEADERS.contains(&word) {
            Kind::Timeline
        } else if pie::HEADERS.contains(&word) {
            Kind::Pie
        } else if gantt::HEADERS.contains(&word) {
            Kind::Gantt
        } else if mindmap::HEADERS.contains(&word) {
            Kind::Mindmap
        } else if journey::HEADERS.contains(&word) {
            Kind::Journey
        } else if quadrant::HEADERS.contains(&word) {
            Kind::Quadrant
        } else if xychart::HEADERS.contains(&word) {
            Kind::XyChart
        } else if requirement::HEADERS.contains(&word) {
            Kind::Requirement
        } else if kanban::HEADERS.contains(&word) {
            Kind::Kanban
        } else if packet::HEADERS.contains(&word) {
            Kind::Packet
        } else if radar::HEADERS.contains(&word) {
            Kind::Radar
        } else if sankey::HEADERS.contains(&word) {
            Kind::Sankey
        } else if treemap::HEADERS.contains(&word) {
            Kind::Treemap
        } else if block::HEADERS.contains(&word) {
            Kind::Block
        } else if architecture::HEADERS.contains(&word) {
            Kind::Architecture
        } else if c4::HEADERS.contains(&word) {
            Kind::C4
        } else if zenuml::HEADERS.contains(&word) {
            Kind::ZenUml
        } else if info::HEADERS.contains(&word) {
            Kind::Info
        } else if ishikawa::HEADERS.contains(&word) {
            Kind::Ishikawa
        } else if venn::HEADERS.contains(&word) {
            Kind::Venn
        } else if wardley::HEADERS.contains(&word) {
            Kind::Wardley
        } else if treeview::HEADERS.contains(&word) {
            Kind::TreeView
        } else if usecase::HEADERS.contains(&word) {
            Kind::UseCase
        } else if railroad::HEADERS.contains(&word) {
            Kind::Railroad
        } else if word == flowchart::SWIMLANE {
            Kind::Swimlane
        } else if word == flowchart::AGENTFLOW {
            Kind::Agentflow
        } else if cynefin::HEADERS.contains(&word) {
            Kind::Cynefin
        } else if eventmodel::HEADERS.contains(&word) {
            Kind::EventModel
        } else {
            Kind::Flowchart
        }
    }
}

/// The Mermaid types sirene draws, for messages about the others (LANGS-4).
#[doc(hidden)]
pub const DRAWN: &str = "flowchart, sequence, state, class, ER, git graph, timeline, pie, gantt, \
     mindmap, journey, quadrant, XY, requirement, kanban, packet, radar, sankey, treemap, block, architecture, C4, ZenUML, info, ishikawa, venn, Wardley, tree view, use case, railroad, swimlane, Cynefin, event modeling, and agentflow diagrams";

/// Why a Visio drawing is not drawn as text (VISIO-12).
#[doc(hidden)]
pub const NO_TEXT_FORM: &str = "a Visio drawing has no text form";

/// A lowered diagram of any type (LANGS-2).
///
/// Only [`Diagram::Graph`] holds a model from the documented API ([`crate::flowchart`]); the
/// other variants' models are implementation details, not covered by semver. Draw any variant
/// with [`Diagram::scene`] and [`Diagram::ascii`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Diagram {
    /// Flowcharts, and the state, class, and ER diagrams lowered to the graph model.
    Graph(Flowchart),
    Sequence(Sequence),
    Git(GitGraph),
    Timeline(Timeline),
    Pie(Pie),
    Gantt(Gantt),
    Mindmap(Mindmap),
    Journey(Journey),
    Quadrant(QuadrantChart),
    XyChart(XyChart),
    Kanban(Kanban),
    Packet(Packet),
    Radar(Radar),
    Sankey(Sankey),
    Treemap(Treemap),
    Block(Block),
    Architecture(Architecture),
    C4(C4),
    Info(Info),
    Ishikawa(Ishikawa),
    Venn(Venn),
    Wardley(Wardley),
    TreeView(TreeView),
    Wireframe(Wireframe),
    /// A PlantUML wire diagram (PWIRE-2).
    Wire(crate::wire::Wire),
    Ditaa(crate::ditaa::Drawing),
    Railroad(Railroad),
    Cynefin(Cynefin),
    EventModel(EventModel),
    Timing(Timing),
    /// One formula: a PlantUML `@startlatex` document (PCREO-3), a TeX file, or a Markdown
    /// formula (LEMB-3).
    Equation(Equation),
    /// A PlantUML diagram with a `header`, `footer`, `caption`, or `legend` (PCOM-1).
    Decorated(Box<Decorated>),
    /// A Visio drawing and the page drawn (VISIO-11).
    Visio(Visio),
}

impl Default for Diagram {
    fn default() -> Self {
        Diagram::Graph(Flowchart::default())
    }
}

impl Diagram {
    /// The graph model, for the types lowered to it.
    pub fn graph(&self) -> Option<&Flowchart> {
        match self {
            Diagram::Graph(f) => Some(f),
            Diagram::Decorated(d) => d.diagram.graph(),
            _ => None,
        }
    }

    /// The graph model, or an empty one for the other types.
    pub fn into_graph(self) -> Flowchart {
        match self {
            Diagram::Graph(f) => f,
            Diagram::Decorated(d) => d.diagram.into_graph(),
            _ => Flowchart::default(),
        }
    }

    /// The drawing, with text measured by `metrics` (DISPLA-1).
    pub fn scene(&self, metrics: &impl TextMetrics, theme: &Theme) -> crate::Result<Scene> {
        let _phase = crate::profile::Phase::start("scene");
        Ok(match self {
            Diagram::Graph(f) => return scene::flowchart(f, metrics, theme),
            Diagram::Sequence(s) => scene::sequence(s, metrics, theme),
            Diagram::Git(g) => scene::git_graph(g, metrics, theme),
            Diagram::Timeline(t) => scene::timeline(t, metrics, theme),
            Diagram::Pie(p) => scene::pie(p, metrics, theme),
            Diagram::Gantt(g) => scene::gantt(g, metrics, theme),
            Diagram::Mindmap(m) => scene::mindmap(m, metrics, theme),
            Diagram::Journey(j) => scene::journey(j, metrics, theme),
            Diagram::Quadrant(q) => scene::quadrant(q, metrics, theme),
            Diagram::XyChart(c) => scene::xychart(c, metrics, theme),
            Diagram::Kanban(k) => scene::kanban(k, metrics, theme),
            Diagram::Packet(p) => scene::packet(p, metrics, theme),
            Diagram::Radar(r) => scene::radar(r, metrics, theme),
            Diagram::Sankey(s) => scene::sankey(s, metrics, theme),
            Diagram::Treemap(t) => scene::treemap(t, metrics, theme),
            Diagram::Block(b) => return scene::block(b, metrics, theme),
            Diagram::Architecture(a) => return scene::architecture(a, metrics, theme),
            Diagram::C4(c) => return scene::c4(c, metrics, theme),
            Diagram::Info(i) => scene::info(i, metrics, theme),
            Diagram::Ishikawa(i) => scene::ishikawa(i, metrics, theme),
            Diagram::Venn(v) => scene::venn(v, metrics, theme),
            Diagram::Wardley(w) => scene::wardley(w, metrics, theme),
            Diagram::TreeView(t) => scene::treeview(t, metrics, theme),
            Diagram::Wireframe(w) => scene::salt(w, metrics, theme),
            Diagram::Wire(w) => scene::wire(w, metrics, theme),
            Diagram::Ditaa(d) => scene::ditaa(d, metrics, theme),
            Diagram::Railroad(r) => scene::railroad(r, metrics, theme),
            Diagram::Cynefin(c) => scene::cynefin(c, metrics, theme),
            Diagram::EventModel(c) => scene::eventmodel(c, metrics, theme),
            Diagram::Timing(t) => scene::timing(t, metrics, theme),
            Diagram::Equation(e) => scene::equation(e, metrics, theme),
            Diagram::Decorated(d) => return scene::decorated(d, metrics, theme),
            Diagram::Visio(v) => return scene::visio(v, metrics, theme),
        })
    }

    /// The drawing as text (ASCIIR-1), with control characters from labels replaced
    /// (ASCIIR-2).
    pub fn ascii(&self, options: &Options) -> crate::Result<String> {
        let _phase = crate::profile::Phase::start("ascii");
        self.ascii_unsanitized(options).map(ascii::sanitize)
    }

    fn ascii_unsanitized(&self, options: &Options) -> crate::Result<String> {
        Ok(match self {
            Diagram::Graph(f) => return ascii::render(f, options),
            Diagram::Sequence(s) => ascii::sequence(s, options),
            Diagram::Git(g) => ascii::git_graph(g, options),
            Diagram::Timeline(t) => ascii::timeline(t, options),
            Diagram::Pie(p) => ascii::pie(p, options),
            Diagram::Gantt(g) => ascii::gantt(g, options),
            Diagram::Mindmap(m) => ascii::mindmap(m, options),
            Diagram::Journey(j) => ascii::journey(j, options),
            Diagram::Quadrant(q) => ascii::quadrant(q, options),
            Diagram::XyChart(c) => ascii::xychart(c, options),
            Diagram::Kanban(k) => ascii::kanban(k, options),
            Diagram::Packet(p) => ascii::packet(p, options),
            Diagram::Radar(r) => ascii::radar(r, options),
            Diagram::Sankey(s) => ascii::sankey(s, options),
            Diagram::Treemap(t) => ascii::treemap(t, options),
            Diagram::Block(b) => ascii::block(b, options),
            Diagram::Architecture(a) => ascii::architecture(a, options),
            Diagram::C4(c) => ascii::c4(c, options),
            Diagram::Info(i) => ascii::info(i, options),
            Diagram::Ishikawa(i) => ascii::ishikawa(i, options),
            Diagram::Venn(v) => ascii::venn(v, options),
            Diagram::Wardley(w) => ascii::wardley(w, options),
            Diagram::TreeView(t) => ascii::treeview(t, options),
            Diagram::Wireframe(w) => ascii::salt(w, options),
            Diagram::Wire(w) => ascii::wire(w, options),
            Diagram::Ditaa(d) => ascii::ditaa(d, options),
            Diagram::Railroad(r) => ascii::railroad(r, options),
            Diagram::Cynefin(c) => ascii::cynefin(c, options),
            Diagram::EventModel(c) => ascii::eventmodel(c, options),
            Diagram::Timing(t) => ascii::timing(t, options),
            Diagram::Equation(e) => ascii::equation(e, options),
            Diagram::Decorated(d) => return ascii::decorated(d, options),
            Diagram::Visio(_) => return Err(crate::Error::new(NO_TEXT_FORM)),
        })
    }
}

/// A diagram and the problems found reading it.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lowered {
    pub diagram: Diagram,
    pub diagnostics: Vec<Diagnostic>,
    /// The diagram's own `theme` and `themeVariables` (MTHEME-1).
    pub theme: ThemeConfig,
    /// The type the source was read as (LANGS-1); [`Kind::lang`] is its language.
    pub kind: Kind,
    /// The diagram's `accTitle` and `accDescr` (DISPLA-15), which [`Lowered::scene`] keeps.
    pub accessible: Accessible,
    /// The other files the drawing is made from, which PlantUML's `!include` names, those that
    /// could not be read too (PPRE-6). Empty unless [`lower_in`] read them.
    pub files: Vec<Included>,
}

impl Lowered {
    /// The problems that are errors. `svg`, `png`, and `ascii` still draw what was read when
    /// there are some.
    pub fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
    }

    /// Whether reading the source found an error.
    pub fn has_errors(&self) -> bool {
        self.errors().next().is_some()
    }

    /// The number of pages the drawing has as outputs (VISIO-11): one for every type but a Visio
    /// drawing, which has each of its non-background pages.
    pub fn page_count(&self) -> usize {
        match &self.diagram {
            Diagram::Visio(v) => v.page_count(),
            _ => 1,
        }
    }

    /// This drawing showing output page `n` (0-based), or `None` when there is no such page.
    pub fn with_page(&self, n: usize) -> Option<Lowered> {
        match &self.diagram {
            Diagram::Visio(v) => Some(Lowered {
                diagram: Diagram::Visio(v.with_page(n)?),
                ..self.clone()
            }),
            _ => (n == 0).then(|| self.clone()),
        }
    }

    /// The drawing in `theme` with the diagram's own theme settings applied over it, as
    /// `sirene svg`, `sirene png`, and `sirene pdf` draw it.
    pub fn scene(&self, metrics: &impl TextMetrics, theme: &Theme) -> crate::Result<Scene> {
        let mut scene = self.diagram.scene(metrics, &self.theme.apply(theme))?;
        scene.accessible = self.accessible.clone();
        Ok(scene)
    }

    /// The drawing as text, as `sirene ascii` prints it with the default options, or `sirene text`
    /// with `Options::UNICODE`.
    pub fn ascii(&self, options: &Options) -> crate::Result<String> {
        self.diagram.ascii(options)
    }

    /// A standalone SVG document, with text measured by [`scene::Approx`], as `sirene svg`
    /// writes it.
    pub fn svg(&self, theme: &Theme) -> crate::Result<String> {
        Ok(scene::svg::write(&self.scene(&scene::Approx, theme)?))
    }

    /// A PNG drawn with the embedded font, as `sirene png` writes it.
    #[cfg(feature = "png")]
    pub fn png(&self, theme: &Theme, options: &scene::png::Options) -> crate::Result<Vec<u8>> {
        scene::png::write(&self.scene(&scene::png::FontMetrics, theme)?, options)
    }

    /// [`svg`](Self::svg) with text in the font `family` (named, not embedded), still measured
    /// by [`scene::Approx`].
    pub fn svg_in_family(&self, theme: &Theme, family: &str) -> crate::Result<String> {
        Ok(scene::svg::write_in_family(
            &self.scene(&scene::Approx, theme)?,
            family,
        ))
    }

    /// [`svg`](Self::svg), laid out and written in `font`.
    #[cfg(feature = "png")]
    pub fn svg_with_font(&self, theme: &Theme, font: &scene::font::Font) -> crate::Result<String> {
        let scene = self.scene(font, theme)?;
        Ok(scene::svg::write_in_family(&scene, font.family()))
    }

    /// [`png`](Self::png), laid out and drawn in `font`.
    #[cfg(feature = "png")]
    pub fn png_with_font(
        &self,
        theme: &Theme,
        options: &scene::png::Options,
        font: &scene::font::Font,
    ) -> crate::Result<Vec<u8>> {
        scene::png::write_with_font(&self.scene(font, theme)?, options, font)
    }

    /// A one-page PDF drawn with the embedded font, as `sirene pdf` writes it.
    #[cfg(feature = "pdf")]
    pub fn pdf(&self, theme: &Theme) -> crate::Result<Vec<u8>> {
        scene::pdf::write(&self.scene(&scene::png::FontMetrics, theme)?)
    }

    /// [`pdf`](Self::pdf), laid out and drawn in `font`.
    #[cfg(feature = "pdf")]
    pub fn pdf_with_font(&self, theme: &Theme, font: &scene::font::Font) -> crate::Result<Vec<u8>> {
        scene::pdf::write_with_font(&self.scene(font, theme)?, font)
    }
}

impl From<flowchart::Lowered> for Lowered {
    fn from(l: flowchart::Lowered) -> Self {
        Lowered {
            diagram: Diagram::Graph(l.flowchart),
            diagnostics: l.diagnostics,
            ..Default::default()
        }
    }
}

/// The first word of `src` after frontmatter, comments, and directives.
pub(crate) fn header(src: &str) -> &str {
    let r = &src[crate::lines::preamble_end(src)..];
    let end = r
        .find(|c: char| c.is_whitespace() || c == ';')
        .unwrap_or(r.len());
    &r[..end]
}

/// Pick the language and prepare its source without changing byte offsets. DOT treats
/// lone CR as whitespace. The PlantUML parser handles its own line endings.
fn prepare(src: &str, lang: Option<Lang>) -> (Kind, Cow<'_, str>) {
    match lang {
        Some(Lang::Dot) => return (Kind::Dot, Cow::Borrowed(src)),
        Some(Lang::PlantUml) => return (Kind::PlantUml, Cow::Borrowed(src)),
        Some(Lang::Latex) => return (Kind::Latex, Cow::Borrowed(src)),
        Some(Lang::Visio) => return (Kind::Visio, Cow::Borrowed(src)),
        None if dot::is_dot(src) => return (Kind::Dot, Cow::Borrowed(src)),
        _ => {}
    }
    let prepared = crate::lines::lone_cr_as_lf(src);
    let word = header(&prepared);
    let mermaid = Kind::mermaid_word(word);
    let kind = if lang.is_none()
        && mermaid == Kind::Flowchart
        && !matches!(word, "flowchart" | "flowchart-elk" | "graph")
        && plantuml::is_plantuml(&prepared)
    {
        Kind::PlantUml
    } else {
        mermaid
    };
    (kind, prepared)
}

// The same kind-to-parser mapping drives model lowering and syntax-only theme extraction.
// Graph parsers use their existing Lowered conversion. Others name their Diagram variant.
macro_rules! dispatch {
    ($kind:expr, $mermaid:ident, $dot:expr, $plantuml:expr, $latex:expr, $visio:expr) => {
        match $kind {
            Kind::Dot => $dot,
            Kind::PlantUml => $plantuml,
            Kind::Latex => $latex,
            Kind::Visio => $visio,
            Kind::Flowchart | Kind::Swimlane | Kind::Agentflow => $mermaid!(flowchart),
            Kind::State => $mermaid!(state),
            Kind::Class => $mermaid!(class),
            Kind::Er => $mermaid!(er),
            Kind::Requirement => $mermaid!(requirement),
            Kind::UseCase => $mermaid!(usecase),
            Kind::Sequence => $mermaid!(sequence, Sequence),
            Kind::Git => $mermaid!(git, Git),
            Kind::Timeline => $mermaid!(timeline, Timeline),
            Kind::Pie => $mermaid!(pie, Pie),
            Kind::Gantt => $mermaid!(gantt, Gantt),
            Kind::Mindmap => $mermaid!(mindmap, Mindmap),
            Kind::Journey => $mermaid!(journey, Journey),
            Kind::Quadrant => $mermaid!(quadrant, Quadrant),
            Kind::XyChart => $mermaid!(xychart, XyChart),
            Kind::Kanban => $mermaid!(kanban, Kanban),
            Kind::Packet => $mermaid!(packet, Packet),
            Kind::Radar => $mermaid!(radar, Radar),
            Kind::Sankey => $mermaid!(sankey, Sankey),
            Kind::Treemap => $mermaid!(treemap, Treemap),
            Kind::Block => $mermaid!(block, Block),
            Kind::Architecture => $mermaid!(architecture, Architecture),
            Kind::C4 => $mermaid!(c4, C4),
            Kind::ZenUml => $mermaid!(zenuml, Sequence),
            Kind::Info => $mermaid!(info, Info),
            Kind::Ishikawa => $mermaid!(ishikawa, Ishikawa),
            Kind::Venn => $mermaid!(venn, Venn),
            Kind::Wardley => $mermaid!(wardley, Wardley),
            Kind::TreeView => $mermaid!(treeview, TreeView),
            Kind::Railroad => $mermaid!(railroad, Railroad),
            Kind::Cynefin => $mermaid!(cynefin, Cynefin),
            Kind::EventModel => $mermaid!(eventmodel, EventModel),
        }
    };
}

/// The syntax of a source, for highlighting it.
pub(crate) enum Syntax {
    /// A lossless tree, and whether it is PlantUML's.
    Tree(SyntaxNode, bool),
    Tex,
    None,
}

/// Parses `src` with the parser its header picks, without lowering it.
pub(crate) fn syntax(src: &str, lang: Option<Lang>) -> Syntax {
    let (kind, src) = prepare(src, lang);
    macro_rules! tree {
        ($module:ident $(, $variant:ident)?) => {
            Syntax::Tree($module::parse(&src).syntax(), false)
        };
    }
    dispatch!(
        kind,
        tree,
        Syntax::Tree(dot::parse(&src).syntax(), false),
        Syntax::Tree(plantuml::parse(&src).syntax(), true),
        Syntax::Tex,
        Syntax::None
    )
}

/// Parses and lowers `src` with the parser its header picks (LANGS-2), and reads its theme
/// settings (MTHEME-1).
pub fn lower(src: &str) -> Lowered {
    lower_as(src, None)
}

/// [`lower`], reading `src` as `lang` when given instead of detecting it (DOT-5).
pub fn lower_as(src: &str, lang: Option<Lang>) -> Lowered {
    lower_with(src, lang, None, u32::MAX as usize)
}

/// [`lower_as`], reading the files that a PlantUML document includes (`!include style.puml`) from
/// `dir`, the directory `src` is from (PPRE-6). Only PlantUML files are read, by their extension.
/// Without it, and in [`lower_as`], an `!include` of a file is an error.
pub fn lower_in(src: &str, lang: Option<Lang>, dir: &Path) -> Lowered {
    lower_with(src, lang, Some(dir), u32::MAX as usize)
}

fn lower_with(src: &str, lang: Option<Lang>, dir: Option<&Path>, limit: usize) -> Lowered {
    let _phase = crate::profile::Phase::start("lower");
    if let Some(diagnostic) = crate::lines::source_limit(src, limit) {
        return unread(diagnostic, lang);
    }
    let (kind, src) = prepare(src, lang);
    let mut lowered = lower_prepared(&src, kind, dir);
    lowered.kind = kind;
    lowered.diagnostics.sort_by_key(|d| d.range.start());
    cap(&mut lowered.diagnostics);
    lowered
}

/// A source in `lang` that `error` kept from being read: an empty drawing of the language's type,
/// or an empty flowchart for a source whose language was to be detected.
fn unread(error: Diagnostic, lang: Option<Lang>) -> Lowered {
    Lowered {
        diagnostics: vec![error],
        kind: Kind::of_lang("", lang),
        ..Default::default()
    }
}

/// The most diagnostics one diagram reports (LANGS-8).
pub const MAX_DIAGNOSTICS: usize = 500;

/// Keeps the first [`MAX_DIAGNOSTICS`] and replaces the rest with one that counts them, an error
/// when any of them is.
fn cap(diagnostics: &mut Vec<Diagnostic>) {
    if diagnostics.len() <= MAX_DIAGNOSTICS {
        return;
    }
    let rest = diagnostics.split_off(MAX_DIAGNOSTICS);
    let message = format!("{} more problems not shown", rest.len());
    let error = rest.iter().any(|d| d.severity == Severity::Error);
    diagnostics.push(if error {
        Diagnostic::new(rest[0].range, message)
    } else {
        Diagnostic::warning(rest[0].range, message)
    });
}

/// Extract theme settings from the same directive tokens as the selected Mermaid parser.
pub(crate) fn read_theme(src: &str) -> ThemeConfig {
    if src.len() > u32::MAX as usize {
        return ThemeConfig::default();
    }
    let (kind, src) = prepare(src, Some(Lang::Mermaid));
    macro_rules! read {
        ($module:ident $(, $variant:ident)?) => {
            ThemeConfig::from_syntax(&$module::parse(&src).syntax())
        };
    }
    dispatch!(
        kind,
        read,
        ThemeConfig::default(),
        ThemeConfig::default(),
        ThemeConfig::default(),
        ThemeConfig::default()
    )
}

/// A DOT graph (DOT-2), its `bgcolor` as the theme's background.
fn lower_dot(src: &str) -> Lowered {
    let l = dot::parse(src).lower();
    let mut theme = ThemeConfig::default();
    if let Some(c) = l.background {
        let hex = format!("#{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a);
        theme.variables.push(("background".into(), hex));
    }
    Lowered {
        diagram: Diagram::Graph(l.flowchart),
        diagnostics: l.diagnostics,
        theme,
        kind: Kind::Dot,
        ..Default::default()
    }
}

fn lower_prepared(src: &str, kind: Kind, dir: Option<&Path>) -> Lowered {
    macro_rules! into_lowered {
        ($value:expr) => {
            Lowered::from($value)
        };
        ($value:expr, $variant:ident) => {{
            let (model, diagnostics) = $value;
            Lowered {
                diagram: Diagram::$variant(model),
                diagnostics,
                ..Default::default()
            }
        }};
    }

    macro_rules! lower {
        ($module:ident $(, $variant:ident)?) => {{
            let parsed = $module::parse(src);
            let mut lowered = into_lowered!(parsed.lower() $(, $variant)?);
            let root = parsed.syntax();
            lowered.theme = ThemeConfig::from_syntax(&root);
            // Few diagrams have it, so the tree is walked only for those that may.
            if src.contains("acc") {
                lowered.accessible = Accessible::from_syntax(&root);
            }
            lowered.diagnostics.extend(lowered.theme.diagnostics());
            lowered
        }};
    }

    dispatch!(
        kind,
        lower,
        lower_dot(src),
        {
            let parsed = plantuml::parse_with(src, dir);
            let (diagram, diagnostics, theme) = parsed.lower_themed();
            Lowered {
                diagram,
                diagnostics,
                theme,
                files: parsed.files().to_vec(),
                ..Default::default()
            }
        },
        lowered_equation(Equation::tex(src)),
        Lowered {
            diagnostics: vec![Diagnostic::new(
                TextRange::default(),
                "a Visio drawing is read from bytes, not text",
            )],
            kind: Kind::Visio,
            ..Default::default()
        }
    )
}

/// An equation read from TeX, as a lowered diagram.
fn lowered_equation((equation, diagnostics): (Equation, Vec<Diagnostic>)) -> Lowered {
    Lowered {
        diagram: Diagram::Equation(equation),
        diagnostics,
        kind: Kind::Latex,
        ..Default::default()
    }
}

/// Reads `bytes` as `lang` when given, else as a Visio package when they start with the ZIP
/// magic `PK\x03\x04`, else as UTF-8 text in its detected language (VISIO-12). A package that
/// cannot be read is one error diagnostic and an empty drawing; the drawing is the first page,
/// and [`Lowered::with_page`] picks another.
pub fn lower_bytes(bytes: &[u8], lang: Option<Lang>) -> Lowered {
    let visio = lang == Some(Lang::Visio) || (lang.is_none() && bytes.starts_with(b"PK\x03\x04"));
    if !visio {
        return match std::str::from_utf8(bytes) {
            Ok(src) => lower_as(src, lang),
            Err(e) => {
                let message = crate::source::not_utf8(bytes, e.valid_up_to());
                unread(Diagnostic::new(TextRange::default(), message), lang)
            }
        };
    }
    let _phase = crate::profile::Phase::start("lower");
    match crate::visio::read(bytes) {
        Ok((v, mut diagnostics)) => {
            for d in v.problems() {
                if !diagnostics.contains(&d) {
                    diagnostics.push(d);
                }
            }
            cap(&mut diagnostics);
            Lowered {
                diagram: Diagram::Visio(v),
                diagnostics,
                kind: Kind::Visio,
                ..Default::default()
            }
        }
        Err(e) => unread(
            Diagnostic::new(TextRange::default(), e.report()),
            Some(Lang::Visio),
        ),
    }
}

/// The formula `src` as written (a Markdown `$...$` or `$$...$$` body), in text style when
/// `inline`, otherwise display style (LEMB-3). Diagnostics are positioned in `src`.
pub fn lower_formula(src: &str, inline: bool) -> Lowered {
    if let Some(diagnostic) = crate::lines::source_limit(src, u32::MAX as usize) {
        return unread(diagnostic, Some(Lang::Latex));
    }
    lowered_equation(Equation::formula(src, inline))
}

#[cfg(test)]
mod tests {
    use super::*;

    // LANGS-13, MTHEME-6: all public entry points agree on preparation and recovery.
    #[test]
    fn recovered_directives_and_theme_across_line_endings() {
        for nl in ["\n", "\r\n", "\r"] {
            let src = [
                "flowchart TD",
                "%%{broken",
                "A[\"literal %%{ marker\"]",
                "%%{init: {'theme':'dark'}}%%",
                "B",
                "",
            ]
            .join(nl);
            let result = lower(&src);
            assert_eq!(Kind::of(&src), Kind::Flowchart);
            assert_eq!(ThemeConfig::read(&src), result.theme);
            assert_eq!(
                result.theme.name.as_ref().map(|n| n.0.as_str()),
                Some("dark")
            );
            let start = src.find("%%{broken").unwrap();
            assert_eq!(
                result.diagnostics.len(),
                1,
                "{nl:?}: {:?}",
                result.diagnostics
            );
            assert_eq!(
                result.diagnostics[0].message,
                "unclosed directive: expected `}%%`"
            );
            assert_eq!(
                result.diagnostics[0].range,
                rowan::TextRange::new((start as u32).into(), ((start + 3) as u32).into())
            );
            let Diagram::Graph(graph) = result.diagram else {
                panic!("expected graph")
            };
            assert_eq!(
                graph
                    .nodes
                    .iter()
                    .map(|n| n.id.as_str())
                    .collect::<Vec<_>>(),
                ["A", "B"]
            );

            let pie = [
                "%% comment",
                "%%{init: {'theme':'dark'}}%%",
                "pie",
                "\"A\": 1",
                "",
            ]
            .join(nl);
            assert_eq!(Kind::of(&pie), Kind::Pie);
            let lowered = lower(&pie);
            assert_eq!(lowered.kind, Kind::Pie);
            assert_eq!(ThemeConfig::read(&pie), lowered.theme);
            assert_eq!(lowered.theme.name.unwrap().0, "dark");
            assert_eq!(lowered.diagnostics, []);

            let invalid = ["---", "config:", "  theme: dark", "pie", "\"A\": 1", ""].join(nl);
            let lowered = lower(&invalid);
            assert_eq!(lowered.theme, ThemeConfig::default());
            assert_eq!(ThemeConfig::read(&invalid), lowered.theme);
            assert_eq!(
                lowered.diagnostics[0].range,
                rowan::TextRange::new(0.into(), 3.into())
            );
        }
    }

    // LANGS-13: quotes protect literal markers and a malformed quote cannot conceal the next
    // directive, even across many successive unclosed openers.
    #[test]
    fn directive_recovery_and_quoted_markers() {
        let valid =
            "%%{init: {\n 'theme': 'dark',\n 'unused': '%%{ literal'\n}}%%\npie\n\"A\": 1\n";
        let result = lower(valid);
        assert_eq!(result.kind, Kind::Pie);
        assert_eq!(result.theme.name.unwrap().0, "dark");
        assert_eq!(result.diagnostics, []);
        let mut src = "flowchart TD\n".to_owned();
        for _ in 0..10_000 {
            src.push_str("%%{'unclosed\n");
        }
        src.push_str("A\n%%{init: {'theme':'dark'}}%%\n");
        let result = lower(&src);
        assert_eq!(result.diagnostics.len(), MAX_DIAGNOSTICS + 1);
        assert_eq!(result.theme.name.unwrap().0, "dark");
        let Diagram::Graph(graph) = result.diagram else {
            panic!("expected graph")
        };
        assert_eq!(graph.nodes[0].id, "A");
    }

    #[test]
    fn directive_recovery_in_custom_trivia_parsers() {
        let theme = "%%{init: {unused: '}%%', theme: dark}}%%";
        for (header, body, expected) in [
            ("usecase-beta", "actor A", Kind::UseCase),
            ("railroad-ebnf-beta", "r = 'token';", Kind::Railroad),
        ] {
            for nl in ["\n", "\r\n", "\r"] {
                let src = ["%%{broken", header, "%%{unfinished", body, theme, ""].join(nl);
                assert_eq!(Kind::of(&src), expected);
                let result = lower(&src);
                assert_eq!(ThemeConfig::read(&src), result.theme);
                assert_eq!(result.theme.name.unwrap().0, "dark");
                assert_eq!(
                    result.diagnostics.len(),
                    2,
                    "{src:?}: {:?}",
                    result.diagnostics
                );
                assert!(
                    result
                        .diagnostics
                        .iter()
                        .all(|d| d.message.starts_with("unclosed directive"))
                );
                match result.diagram {
                    Diagram::Graph(graph) => assert_eq!(graph.nodes[0].id, "A"),
                    Diagram::Railroad(chart) => assert_eq!(chart.rules[0].name, "r"),
                    _ => panic!("expected a use case or railroad diagram"),
                }
            }
        }
    }

    #[test]
    fn unclosed_directive_quote_does_not_consume_later_lines() {
        for newline in ["\n", "\r\n", "\r"] {
            let src = [
                "%%{init: {theme: 'broken",
                "pie",
                "\"Kept\": 1",
                "%% Unrelated marker }%%",
            ]
            .join(newline);
            assert_eq!(Kind::of(&src), Kind::Pie);
            let lowered = lower(&src);
            assert_eq!(lowered.diagnostics.len(), 1);
            assert!(
                lowered.diagnostics[0]
                    .message
                    .starts_with("unclosed directive")
            );
            let Diagram::Pie(pie) = lowered.diagram else {
                panic!("expected pie diagram")
            };
            assert_eq!(pie.slices[0].label, "Kept");
        }
    }

    #[test]
    fn directive_recovery_at_statement_separators() {
        for sep in ["\n;", " ; "] {
            let src =
                format!("flowchart TD\n%%{{unfinished{sep}%%{{init: {{theme: dark}}}}%%\nA\n");
            let result = lower(&src);
            assert_eq!(result.theme.name.unwrap().0, "dark");
            assert_eq!(
                result.diagnostics.len(),
                1,
                "{src:?}: {:?}",
                result.diagnostics
            );
            assert!(
                result.diagnostics[0]
                    .message
                    .starts_with("unclosed directive")
            );
            assert_eq!(flowchart::parse(&src).syntax().to_string(), src);
        }
        // An apostrophe in a node ID is not a directive quote. Even if later directives
        // appear quoted to the lookahead scanner, its search for the next marker is shared.
        let src = format!(
            "flowchart TD\n{}%%{{init: {{theme: dark}}}}%%\nB\n",
            "A';%%{unfinished\n".repeat(10_000)
        );
        let result = lower(&src);
        assert_eq!(result.diagnostics.len(), MAX_DIAGNOSTICS + 1);
        let Diagram::Graph(graph) = result.diagram else {
            panic!("expected graph")
        };
        assert!(graph.nodes.iter().any(|n| n.id == "B"));
        assert_eq!(flowchart::parse(&src).syntax().to_string(), src);
    }

    // LANGS-12, MTHEME-5: dispatch and theme extraction share parser boundaries.
    #[test]
    fn preamble_dispatch_and_theme_boundaries() {
        let src = "---\ntitle: |\n  @startuml\n---\npie\n  \"A\": 1\n";
        let result = lower(src);
        assert_eq!(result.kind, Kind::Pie);
        assert_eq!(
            Kind::of(&src.replace("pie", "flowchart-elk")),
            Kind::Flowchart
        );
        assert_eq!(result.diagnostics, []);
        let Diagram::Pie(pie) = result.diagram else {
            panic!("expected pie")
        };
        assert_eq!(
            pie.slices,
            [crate::pie::Slice {
                label: "A".into(),
                value: 1.0
            }]
        );

        let src = "%%{unclosed\npie\n  \"A\": 1\n";
        let result = lower(src);
        assert_eq!(result.kind, Kind::Pie);
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(
            result.diagnostics[0].message,
            "unclosed directive: expected `}%%`"
        );
        assert_eq!(result.diagnostics[0].line_col(src), (1, 1));
        let Diagram::Pie(pie) = result.diagram else {
            panic!("expected pie")
        };
        assert_eq!(pie.slices[0].label, "A");

        let src = "---\npie\n  \"A\": 1\n";
        let result = lower(src);
        assert_eq!(result.kind, Kind::Pie);
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(
            result.diagnostics[0].message,
            "unclosed frontmatter: expected a closing `---` line"
        );
        let Diagram::Pie(pie) = result.diagram else {
            panic!("expected pie")
        };
        assert_eq!(pie.slices[0].label, "A");

        let src = "flowchart TD\nA[\"%%{init: {'theme':'bogus'}}%%\"]\n%% %%{init: {'theme':'bogus'}}%%\n";
        let result = lower(src);
        assert_eq!(result.kind, Kind::Flowchart);
        assert_eq!(result.diagnostics, []);
        assert_eq!(result.theme, ThemeConfig::default());
        let Diagram::Graph(graph) = result.diagram else {
            panic!("expected graph")
        };
        assert_eq!(graph.nodes.len(), 1);
        assert_eq!(graph.nodes[0].id, "A");

        let multiline = "%%{init: {\n 'theme': 'dark'\n}}%%\npie\n\"A\": 1\n";
        let result = lower(multiline);
        assert_eq!(result.kind, Kind::Pie);
        assert_eq!(result.theme.name.unwrap().0, "dark");
        assert_eq!(result.diagnostics, []);
        // MTHEME-5: C4 directives are collected from its parser too.
        let c4 = lower("%%{init: {'theme':'dark'}}%%\nC4Context\nPerson(user, \"User\")\n");
        assert_eq!(c4.kind, Kind::C4);
        assert_eq!(c4.theme.name.unwrap().0, "dark");
        assert_eq!(c4.diagnostics, []);
        assert_eq!(
            Kind::of("leading text\n@startuml\nAlice -> Bob: hi\n@enduml\n"),
            Kind::PlantUml
        );
        assert_eq!(Kind::of_lang(src, Some(Lang::PlantUml)), Kind::PlantUml);
        assert_eq!(
            Kind::of_lang("@startuml\n", Some(Lang::Mermaid)),
            Kind::Flowchart
        );
    }

    #[test]
    fn diagnostics_are_ordered_before_cap() {
        let mut src = "%%{init: {'theme':'bogus'}}%%\npie\n".to_owned();
        for _ in 0..510 {
            src.push_str("?\n");
        }
        let result = lower(&src);
        assert_eq!(result.diagnostics.len(), MAX_DIAGNOSTICS + 1);
        assert_eq!(result.diagnostics[0].line_col(&src), (1, 20));
        assert_eq!(result.diagnostics[0].severity, Severity::Warning);
        assert!(
            result.diagnostics[0]
                .message
                .starts_with("`bogus` is not a Mermaid theme")
        );
        assert!(
            result
                .diagnostics
                .windows(2)
                .all(|w| w[0].range.start() <= w[1].range.start())
        );
        assert_eq!(
            result.diagnostics[MAX_DIAGNOSTICS].message,
            "11 more problems not shown"
        );
        assert_eq!(
            result.diagnostics[MAX_DIAGNOSTICS].severity,
            Severity::Error
        );
    }

    #[test]
    fn oversized_source_skips_normalization_and_theme_processing() {
        let src = "flowchart\r%%{init: broken}%%\nA";
        for lang in [
            None,
            Some(Lang::Mermaid),
            Some(Lang::Dot),
            Some(Lang::PlantUml),
        ] {
            let lowered = lower_with(src, lang, None, 5);
            assert_eq!(lowered.diagnostics.len(), 1);
            assert!(lowered.diagnostics[0].message.contains("limit of 5 bytes"));
            assert_eq!(lowered.theme, ThemeConfig::default());
        }
    }

    #[test]
    fn kinds() {
        assert_eq!(Kind::of("stateDiagram-v2\n  A --> B\n"), Kind::State);
        assert_eq!(Kind::of("stateDiagram\n"), Kind::State);
        assert_eq!(Kind::of("sequenceDiagram\n"), Kind::Sequence);
        assert_eq!(Kind::of("classDiagram\n"), Kind::Class);
        assert_eq!(Kind::of("classDiagram-v2\n"), Kind::Class);
        assert_eq!(Kind::of("erDiagram\n"), Kind::Er);
        assert_eq!(Kind::of("gitGraph\n"), Kind::Git);
        assert_eq!(Kind::of("gitGraph:\n"), Kind::Git);
        assert_eq!(Kind::of("gitGraph TB:\n"), Kind::Git);
        assert_eq!(Kind::of("timeline TD\n"), Kind::Timeline);
        assert_eq!(Kind::of("pie showData\n"), Kind::Pie);
        assert_eq!(Kind::of("gantt\n"), Kind::Gantt);
        assert_eq!(Kind::of("mindmap\n"), Kind::Mindmap);
        assert_eq!(Kind::of("journey\n"), Kind::Journey);
        assert_eq!(Kind::of("quadrantChart\n"), Kind::Quadrant);
        assert_eq!(Kind::of("xychart-beta\n"), Kind::XyChart);
        assert_eq!(Kind::of("xychart horizontal\n"), Kind::XyChart);
        assert_eq!(Kind::of("requirementDiagram\n"), Kind::Requirement);
        assert_eq!(Kind::of("kanban\n"), Kind::Kanban);
        assert_eq!(Kind::of("packet\n"), Kind::Packet);
        assert_eq!(Kind::of("packet-beta\n"), Kind::Packet);
        assert_eq!(Kind::of("radar-beta\n"), Kind::Radar);
        assert_eq!(Kind::of("sankey\n"), Kind::Sankey);
        assert_eq!(Kind::of("sankey-beta\n"), Kind::Sankey);
        assert_eq!(Kind::of("treemap-beta\n"), Kind::Treemap);
        assert_eq!(Kind::of("treemap\n"), Kind::Treemap);
        assert_eq!(Kind::of("block-beta\n"), Kind::Block);
        assert_eq!(Kind::of("block\n"), Kind::Block);
        assert_eq!(Kind::of("architecture-beta\n"), Kind::Architecture);
        assert_eq!(Kind::of("architecture\n"), Kind::Architecture);
        assert_eq!(Kind::of("C4Context\n"), Kind::C4);
        assert_eq!(Kind::of("C4Deployment\n"), Kind::C4);
        assert_eq!(Kind::of("zenuml\n"), Kind::ZenUml);
        assert_eq!(Kind::of("info showInfo\n"), Kind::Info);
        assert_eq!(Kind::of("ishikawa-beta\n"), Kind::Ishikawa);
        assert_eq!(Kind::of("ishikawa\n"), Kind::Ishikawa);
        assert_eq!(Kind::of("venn-beta\n"), Kind::Venn);
        assert_eq!(Kind::of("wardley-beta\n"), Kind::Wardley);
        assert_eq!(Kind::of("treeView-beta\n"), Kind::TreeView);
        assert_eq!(Kind::of("usecase-beta\n"), Kind::UseCase);
        assert_eq!(Kind::of("railroad-beta\n"), Kind::Railroad);
        assert_eq!(Kind::of("railroad-ebnf-beta\n"), Kind::Railroad);
        assert_eq!(Kind::of("railroad-abnf-beta\n"), Kind::Railroad);
        assert_eq!(Kind::of("railroad-peg-beta\n"), Kind::Railroad);
        assert_eq!(Kind::of("swimlane-beta LR\n"), Kind::Swimlane);
        assert_eq!(Kind::of("cynefin-beta\n"), Kind::Cynefin);
        assert_eq!(Kind::of("cynefin-beta:\n"), Kind::Cynefin);
        assert_eq!(Kind::of("eventmodeling\n"), Kind::EventModel);
        assert_eq!(Kind::of("agentflow-beta LR\n"), Kind::Agentflow);
        assert_eq!(
            Kind::of("---\ntitle: x\n---\n%% c\n%%{init: {}}%%\nstateDiagram-v2\n"),
            Kind::State
        );
        assert_eq!(Kind::of("flowchart LR\n"), Kind::Flowchart);
        assert_eq!(Kind::of("stateDiagramX\n"), Kind::Flowchart);
        assert_eq!(Kind::of(""), Kind::Flowchart);
        assert_eq!(Kind::of("---\nunclosed\n"), Kind::Flowchart);
    }

    /// `Lowered::kind` is the type the source was read as, with its language and name.
    #[test]
    fn lowered_kinds() {
        for (src, lang, kind, name) in [
            ("flowchart\nA\n", None, Kind::Flowchart, "flowchart"),
            (
                "sequenceDiagram\nA->>B: x\n",
                None,
                Kind::Sequence,
                "sequence diagram",
            ),
            (
                "swimlane-beta LR\n",
                None,
                Kind::Swimlane,
                "swimlane diagram",
            ),
            ("digraph { a -> b }\n", None, Kind::Dot, "DOT graph"),
            (
                "@startuml\nA -> B\n@enduml\n",
                None,
                Kind::PlantUml,
                "PlantUML diagram",
            ),
            ("pie\n\"a\" : 1\n", Some(Lang::Dot), Kind::Dot, "DOT graph"),
            (
                "graph { a }\n",
                Some(Lang::Mermaid),
                Kind::Flowchart,
                "flowchart",
            ),
        ] {
            let lowered = lower_as(src, lang);
            assert_eq!(lowered.kind, kind, "{src}");
            assert_eq!(kind.name(), name);
            assert_eq!(kind.lang(), lang.unwrap_or(kind.lang()));
        }
        assert_eq!(Kind::Dot.lang(), Lang::Dot);
        assert_eq!(Kind::PlantUml.lang(), Lang::PlantUml);
        assert_eq!(Kind::Latex.lang(), Lang::Latex);
        assert_eq!(Kind::Gantt.lang(), Lang::Mermaid);
        // A source that is not read is its language's type, and a flowchart without one.
        assert_eq!(lower_with("pie\n", None, None, 1).kind, Kind::Flowchart);
        for (lang, kind) in [
            (None, Kind::Flowchart),
            (Some(Lang::Mermaid), Kind::Flowchart),
            (Some(Lang::Dot), Kind::Dot),
            (Some(Lang::PlantUml), Kind::PlantUml),
            (Some(Lang::Latex), Kind::Latex),
            (Some(Lang::Visio), Kind::Visio),
        ] {
            assert_eq!(lower_with("digraph", lang, None, 1).kind, kind, "{lang:?}");
            let lowered = lower_bytes(b"\xff", lang);
            assert_eq!(lowered.kind, kind, "{lang:?}");
            assert_eq!(lowered.diagnostics.len(), 1, "{lang:?}");
        }
        // The messages are `source::text`'s.
        for (bytes, message) in [
            (
                &b"a\xff"[..],
                "the text is not UTF-8 (an invalid byte at offset 1)",
            ),
            (b"\xff\xfea\0", "the text is UTF-16; sirene reads UTF-8"),
        ] {
            assert_eq!(lower_bytes(bytes, None).diagnostics[0].message, message);
            let error = crate::source::text(bytes.to_vec()).unwrap_err();
            assert_eq!(error.to_string(), message);
        }
        // Every name is distinct.
        let names: std::collections::HashSet<_> = Kind::ALL.iter().map(|k| k.name()).collect();
        assert_eq!(names.len(), Kind::ALL.len());
    }

    #[test]
    fn forced_languages() {
        assert_eq!(Lang::of_path(Path::new("a/b.gv")), Some(Lang::Dot));
        assert_eq!(Lang::of_path(Path::new("b.DOT")), Some(Lang::Dot));
        assert_eq!(Lang::of_path(Path::new("b.Mermaid")), Some(Lang::Mermaid));
        assert_eq!(Lang::of_path(Path::new("b.mmd")), Some(Lang::Mermaid));
        assert_eq!(Lang::of_path(Path::new("b.txt")), None);
        assert_eq!(Lang::of_path(Path::new("-")), None);
        assert_eq!(Lang::of_info("graphviz"), Some(Lang::Dot));
        assert_eq!(Lang::of_info("mermaid"), Some(Lang::Mermaid));
        assert_eq!(Lang::of_info("Mermaid title"), Some(Lang::Mermaid));
        assert_eq!(Lang::of_info("{.PlantUML #id}"), Some(Lang::PlantUml));
        assert_eq!(Lang::of_info("dotnet"), None);
        assert_eq!(Lang::of_info(""), None);

        let dot = "digraph { a -> b }\n";
        assert_eq!(Kind::of_lang(dot, None), Kind::Dot);
        assert_eq!(Kind::of_lang(dot, Some(Lang::Mermaid)), Kind::Flowchart);
        assert_eq!(Kind::of_lang("pie\n", Some(Lang::Dot)), Kind::Dot);
        assert_eq!(Kind::of_lang("pie\n", Some(Lang::Mermaid)), Kind::Pie);
        assert_eq!(Lang::of_path(Path::new("a.PUML")), Some(Lang::PlantUml));
        assert_eq!(Kind::of_lang("pie\n", Some(Lang::PlantUml)), Kind::PlantUml);
        assert_eq!(Kind::of_lang("@startuml\n", None), Kind::PlantUml);
        assert_ne!(
            Kind::of_lang("@startuml\n", Some(Lang::Mermaid)),
            Kind::PlantUml
        );

        // A forced DOT source without a graph header is an error, not a Mermaid flowchart.
        let l = lower_as("a -> b\n", Some(Lang::Dot));
        assert!(
            l.diagnostics
                .iter()
                .any(|d| d.message.contains("`digraph`")),
            "{:?}",
            l.diagnostics
        );
        assert!(
            lower_as("flowchart LR\n  a --> b\n", Some(Lang::Mermaid))
                .diagnostics
                .is_empty()
        );
    }

    #[test]
    fn caps_diagnostics() {
        let mut src = String::from("pie\n");
        for _ in 0..MAX_DIAGNOSTICS + 9 {
            src.push_str("?\n");
        }
        let l = lower(&src);
        assert_eq!(l.diagnostics.len(), MAX_DIAGNOSTICS + 1);
        let last = l.diagnostics.last().unwrap();
        assert_eq!(last.message, "9 more problems not shown");
        assert_eq!(last.severity, Severity::Error);
        // At the first one left out: the header is line 1, so problem 501 is on line 502.
        assert_eq!(last.line_col(&src).0, MAX_DIAGNOSTICS + 2);
    }

    /// Every Mermaid 12.3 type has a parser: none is refused by its header.
    #[test]
    fn every_type_is_drawn() {
        for header in [
            "zenuml",
            "info",
            "venn-beta",
            "wardley-beta",
            "treeView-beta",
            "usecase-beta",
            "railroad-ebnf-beta",
            "swimlane-beta",
            "cynefin-beta",
            "eventmodeling",
            "agentflow-beta",
            "xychart-beta",
            "requirementDiagram",
            "kanban",
            "packet-beta",
            "radar-beta",
            "sankey-beta",
            "treemap-beta",
            "block-beta",
            "architecture-beta",
            "C4Container",
            "quadrantChart",
            "journey",
            "mindmap",
            "gantt",
            "pie",
            "stateDiagram-v2",
            "gitGraph",
            "sequenceDiagram",
            "flowchart",
        ] {
            let lowered = lower(&format!("{header}\n"));
            assert!(
                lowered
                    .diagnostics
                    .iter()
                    .all(|d| !d.message.contains("not supported")),
                "{header}"
            );
        }
    }
}
