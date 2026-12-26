//! A diagram file and its parsed contents (GUISHE-3, WYSIWY-3..5, WYSIWY-7).

use std::ops::Range;
use std::path::{Path, PathBuf};

use sirene_core::diagram::{self, Diagram, Kind, Lang};
use sirene_core::flowchart::Flowchart;
use sirene_core::items::Items;
use sirene_core::markdown::{Block, append_block, diagram_blocks, is_markdown};
use sirene_core::mindmap::Mindmap;
use sirene_core::plantuml::Included;
use sirene_core::scene::{Accessible, Scene, TextMetrics, Theme};
use sirene_core::sequence::Sequence;
use sirene_core::theme::ThemeConfig;
use sirene_core::timeline::Timeline;
use sirene_core::{Error, Result, Severity, plantuml};

/// Why a mindmap refuses the other drawing edits (WYSIWY-26).
pub const MINDMAP_EDITS: &str = "mindmaps take only adding, renaming, and deleting nodes";

/// Why a timeline refuses the other drawing edits (WYSIWY-27).
pub const TIMELINE_EDITS: &str =
    "timelines take only adding, renaming, and deleting time periods and events";

/// Why a sequence diagram refuses the other drawing edits (WYSIWY-21).
pub const SEQUENCE_EDITS: &str = "sequence diagrams take only adding, renaming, moving, and deleting participants and messages, and setting message arrows";

/// Why a state diagram refuses the other drawing edits (WYSIWY-22).
pub const STATE_EDITS: &str =
    "state diagrams take only adding, renaming, connecting, and deleting states and transitions";

/// Why a class diagram refuses the other drawing edits (WYSIWY-23).
pub const CLASS_EDITS: &str = "class diagrams take only adding, renaming, connecting, and deleting classes and relations, setting relation kinds, and adding and removing members";

/// Why an ER diagram refuses the other drawing edits (WYSIWY-24).
pub const ER_EDITS: &str = "ER diagrams take only adding, renaming, connecting, and deleting entities and relationships, and setting cardinalities";

/// Why a requirement diagram refuses the other drawing edits (WYSIWY-25).
pub const REQUIREMENT_EDITS: &str = "requirement diagrams take only adding, renaming, connecting, and deleting requirements and relationships, and setting relationship types";

/// Why a DOT graph refuses the other drawing edits (WYSIWY-29).
pub const DOT_EDITS: &str =
    "DOT graphs take only adding, renaming, connecting, and deleting nodes and edges";

/// Why a PlantUML use case, component, or deployment diagram refuses the other drawing edits
/// (WYSIWY-30).
pub const PLANTUML_EDITS: &str =
    "PlantUML diagrams take only adding, renaming, connecting, and deleting elements and links";

/// A diagram drawn from `Document::chart` that takes its own drawing edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Graph {
    /// A Mermaid state diagram (WYSIWY-22).
    State,
    /// A Mermaid class diagram (WYSIWY-23).
    Class,
    /// A Mermaid ER diagram (WYSIWY-24).
    Er,
    /// A Mermaid requirement diagram (WYSIWY-25).
    Requirement,
    /// A Graphviz DOT graph (WYSIWY-29).
    Dot,
    /// A PlantUML use case, component, or deployment diagram (WYSIWY-30).
    PlantUml,
}

/// The text of a new document (WYSIWY-7).
pub const STARTER: &str = "flowchart TD\n    A --> B\n";

/// A diagnostic located by byte range and by 1-based line and column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub range: Range<usize>,
    pub line: usize,
    pub column: usize,
    pub severity: Severity,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}: {}",
            self.line, self.column, self.severity, self.message
        )
    }
}

/// What a poll of the file found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disk {
    /// Nothing new.
    Unchanged,
    /// The document took the file's new text.
    Reloaded,
    /// The file changed under unsaved edits, which were kept.
    Conflict,
    /// A file the diagram includes changed, and the diagram was read again (PPRE-6).
    Included,
}

/// The current disk state requiring explicit confirmation before it may be overwritten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveConflict {
    path: PathBuf,
    resolved: Option<PathBuf>,
    #[cfg(unix)]
    identity: Option<(u64, u64)>,
    text: String,
    error: Option<String>,
    metadata: Option<(u64, Option<std::time::SystemTime>)>,
}

/// A Markdown file, edited one diagram block at a time (WYSIWY-20).
#[derive(Debug, Clone)]
pub struct Markdown {
    /// The whole file's text, with the edits made to its blocks.
    pub text: String,
    /// The diagram blocks of `text`.
    pub blocks: Vec<Block>,
    /// The block shown, an index into `blocks`.
    pub block: usize,
    /// The text before the block the editor appended to a file with none. That block's info
    /// string is detected from its code, so it follows the code as it is typed.
    pub appended: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Document {
    /// The file shown, if any.
    pub path: Option<PathBuf>,
    /// The diagram's text: the file's, or for a Markdown file the shown block's code.
    pub source: String,
    /// The text last read from or written to the file, or the text an Untitled document opened
    /// with.
    pub saved: String,
    /// The Markdown file around the diagram, for a `.md` or `.markdown` path.
    pub markdown: Option<Markdown>,
    /// The diagram as a graph: the one drawn, selected, and edited. Empty for the other types.
    pub chart: Flowchart,
    /// A diagram of a type not lowered to the graph model, drawn read-only (LANGS-2).
    pub other: Option<Diagram>,
    pub problems: Vec<Problem>,
    /// The diagram's own theme settings: Mermaid's frontmatter and directives, or DOT's
    /// `bgcolor`.
    pub theme: ThemeConfig,
    /// The diagram's `accTitle` and `accDescr`, for its SVG export (DISPLA-15).
    accessible: Accessible,
    /// The files the diagram includes (PPRE-6), for `poll`.
    included: Vec<Included>,
    /// Why the file could not be read, when it could not.
    pub read_error: Option<Error>,
    /// Why the last save failed, until the next save or reload.
    pub write_error: Option<Error>,
    /// The file changed on disk while the document had unsaved edits.
    pub disk_changed: bool,
    /// The file's metadata when it was last read, for `poll` to skip reading an unchanged file.
    stamp: Option<Stamp>,
    /// The file is a binary package (a Visio `.vsdx`): drawn read-only from its bytes, with its
    /// pages shown like a Markdown file's blocks, and never saved (VISIO-12).
    package: bool,
    /// A hash of the package's bytes, so `poll` can tell a rewrite of the same bytes.
    fingerprint: u64,
}

/// A file's size, modification time, and identity, taken just before reading it, and when.
#[derive(Debug, Clone, PartialEq)]
struct Stamp {
    len: u64,
    modified: std::time::SystemTime,
    /// Device, inode, and change time, so a replaced file or a permission change is noticed.
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
    taken: std::time::SystemTime,
}

/// How long after a file's modification time its stamp is trusted: within this, a change of the
/// same size may not have moved the time, so `poll` reads the file anyway (WYSIWY-5).
const RACY: std::time::Duration = std::time::Duration::from_secs(2);

impl Stamp {
    fn of(path: &Path) -> Option<Stamp> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Stamp {
            len: meta.len(),
            modified: meta.modified().ok()?,
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec())
            },
            taken: std::time::SystemTime::now(),
        })
    }

    /// Whether `now` describes the same file contents as this stamp: the metadata matches, and
    /// either this stamp was taken long enough after the file's modification time to tell, or
    /// the modification time is still far enough in the future that no write since this stamp
    /// can have landed on it.
    fn holds(&self, now: &Stamp) -> bool {
        #[cfg(unix)]
        let same = self.identity == now.identity;
        #[cfg(not(unix))]
        let same = true;
        let settled = self
            .modified
            .checked_add(RACY)
            .is_some_and(|settled| settled <= self.taken);
        let future = now
            .taken
            .checked_add(RACY)
            .is_some_and(|soon| soon < self.modified);
        same && self.len == now.len && self.modified == now.modified && (settled || future)
    }
}

impl Document {
    /// A new Untitled document with the starter text.
    pub fn untitled() -> Self {
        Self::from_source(None, STARTER.to_owned())
    }

    /// A new Untitled document with the text `starter` (File > New Diagram).
    pub fn starting(starter: &str) -> Self {
        Self::from_source(None, starter.to_owned())
    }

    /// The file name offered for a document without one, with its language's extension.
    pub fn suggested_name(&self) -> &'static str {
        match Kind::of(&self.source).lang() {
            Lang::Dot => "diagram.dot",
            Lang::PlantUml => "diagram.puml",
            _ => "diagram.mmd",
        }
    }

    /// A document showing `source`, which counts as saved. For a Markdown `path`, `source` is the
    /// file's text and the document shows its first diagram block.
    pub fn from_source(path: Option<PathBuf>, source: String) -> Self {
        let markdown = path
            .as_deref()
            .filter(|p| is_markdown(p))
            .map(|_| Markdown {
                blocks: diagram_blocks(&source),
                text: source.clone(),
                block: 0,
                appended: None,
            });
        let code = match &markdown {
            Some(md) => (md.blocks.first()).map_or_else(String::new, |b| b.code.clone()),
            None => source.clone(),
        };
        let mut doc = Self {
            path,
            saved: source,
            source: code,
            markdown,
            chart: Flowchart::default(),
            other: None,
            problems: Vec::new(),
            theme: ThemeConfig::default(),
            accessible: Accessible::default(),
            included: Vec::new(),
            read_error: None,
            write_error: None,
            disk_changed: false,
            stamp: None,
            package: false,
            fingerprint: 0,
        };
        doc.lower();
        doc
    }

    /// Reads the diagram again from its text and the files it includes: the graph (empty for other
    /// types), any other diagram, the problems, and its theme settings.
    fn lower(&mut self) {
        let lang = self.lang();
        let lowered = match self.path.as_deref().and_then(Path::parent) {
            Some(dir) => diagram::lower_in(&self.source, lang, dir),
            None => diagram::lower_as(&self.source, lang),
        };
        let lines = sirene_core::diagnostic::LineIndex::new(&self.source);
        self.problems = (lowered.diagnostics.iter())
            .map(|d| {
                let (line, column) = lines.line_col(d);
                Problem {
                    range: d.range.into(),
                    line,
                    column,
                    severity: d.severity,
                    message: d.message.clone(),
                }
            })
            .collect();
        (self.chart, self.other) = match lowered.diagram {
            Diagram::Graph(chart) => (chart, None),
            other => (Flowchart::default(), Some(other)),
        };
        self.theme = lowered.theme;
        self.accessible = lowered.accessible;
        self.included = lowered.files;
    }

    /// The language the shown diagram is read as: its Markdown block's, or its file extension's,
    /// and otherwise detected from the source (DOT-5).
    pub fn lang(&self) -> Option<Lang> {
        match &self.markdown {
            Some(md) => md.blocks.get(md.block).map(|b| b.lang),
            None => self.path.as_deref().and_then(Lang::of_path),
        }
    }

    /// Why drawing edits are off for this diagram's type, when they are (LANGS-5).
    pub fn read_only(&self) -> Option<&'static str> {
        if self.package {
            return Some(PACKAGE_READ_ONLY);
        }
        let kind = Kind::of_lang(&self.source, self.lang());
        // Lists of items (WYSIWY-28).
        if let Some(list) = Items::of(kind) {
            return Some(list.refusal());
        }
        match kind {
            Kind::Flowchart => None,
            // Edited through `sequence` instead (WYSIWY-21).
            Kind::Sequence => Some(SEQUENCE_EDITS),
            // Edited through `state` instead (WYSIWY-22).
            Kind::State => Some(STATE_EDITS),
            Kind::Class => Some(CLASS_EDITS),
            Kind::Er => Some(ER_EDITS),
            // Answered above.
            Kind::Pie
            | Kind::Quadrant
            | Kind::Journey
            | Kind::Gantt
            | Kind::Kanban
            | Kind::Packet => None,
            Kind::Git => Some("drawing edits are not supported for git graphs yet"),
            Kind::Timeline => Some(TIMELINE_EDITS),
            Kind::Mindmap => Some(MINDMAP_EDITS),
            Kind::XyChart => Some("drawing edits are not supported for XY charts yet"),
            Kind::Radar => Some("drawing edits are not supported for radar charts yet"),
            Kind::Sankey => Some("drawing edits are not supported for sankey diagrams yet"),
            Kind::Treemap => Some("drawing edits are not supported for treemaps yet"),
            Kind::Block => Some("drawing edits are not supported for block diagrams yet"),
            Kind::Architecture => {
                Some("drawing edits are not supported for architecture diagrams yet")
            }
            Kind::C4 => Some("drawing edits are not supported for C4 diagrams yet"),
            Kind::Info => Some("info diagrams have nothing to edit"),
            Kind::Ishikawa => Some("drawing edits are not supported for ishikawa diagrams yet"),
            Kind::Venn => Some("drawing edits are not supported for venn diagrams yet"),
            Kind::Wardley => Some("drawing edits are not supported for Wardley maps yet"),
            Kind::TreeView => Some("drawing edits are not supported for tree views yet"),
            Kind::UseCase => Some("drawing edits are not supported for use case diagrams yet"),
            Kind::Railroad => Some("drawing edits are not supported for railroad diagrams yet"),
            Kind::Swimlane => Some("drawing edits are not supported for swimlane diagrams yet"),
            Kind::Cynefin => Some("drawing edits are not supported for Cynefin diagrams yet"),
            Kind::EventModel => {
                Some("drawing edits are not supported for event modeling diagrams yet")
            }
            Kind::Agentflow => Some("drawing edits are not supported for agentflow diagrams yet"),
            Kind::ZenUml => Some("drawing edits are not supported for ZenUML diagrams yet"),
            Kind::Latex => Some("a formula has nothing to edit in the drawing"),
            Kind::Visio => Some("a Visio drawing is read-only"),
            Kind::Dot => Some(DOT_EDITS),
            Kind::PlantUml if plantuml::edit::editable(&self.source) => Some(PLANTUML_EDITS),
            Kind::PlantUml => Some("drawing edits are not supported for PlantUML yet"),
            Kind::Requirement => Some(REQUIREMENT_EDITS),
            _ => Some("drawing edits are not supported for this diagram type yet"),
        }
    }

    /// The Mermaid sequence diagram the document holds, which takes its own drawing edits:
    /// adding, renaming, and deleting participants and messages (WYSIWY-21).
    pub fn sequence(&self) -> Option<&Sequence> {
        match &self.other {
            Some(Diagram::Sequence(s))
                if Kind::of_lang(&self.source, self.lang()) == Kind::Sequence =>
            {
                Some(s)
            }
            _ => None,
        }
    }

    /// The Mermaid mindmap the document holds, which takes its own drawing edits: adding,
    /// renaming, and deleting nodes (WYSIWY-26).
    pub fn mindmap(&self) -> Option<&Mindmap> {
        match &self.other {
            Some(Diagram::Mindmap(m))
                if Kind::of_lang(&self.source, self.lang()) == Kind::Mindmap =>
            {
                Some(m)
            }
            _ => None,
        }
    }

    /// The Mermaid timeline the document holds, which takes its own drawing edits: adding,
    /// renaming, and deleting periods and events (WYSIWY-27).
    pub fn timeline(&self) -> Option<&Timeline> {
        match &self.other {
            Some(Diagram::Timeline(t))
                if Kind::of_lang(&self.source, self.lang()) == Kind::Timeline =>
            {
                Some(t)
            }
            _ => None,
        }
    }

    /// The list of items the document holds, when it is drawn from `other` and its drawing
    /// edits are adding, renaming, and deleting items (WYSIWY-28).
    pub fn items(&self) -> Option<Items> {
        self.other.as_ref()?;
        Items::of(Kind::of_lang(&self.source, self.lang()))
    }

    /// Whether the document holds a diagram drawn from `other` that takes its own drawing
    /// edits: a sequence diagram (WYSIWY-21), a mindmap (WYSIWY-26), a timeline (WYSIWY-27), or
    /// a list of items (WYSIWY-28).
    pub fn scene_edits(&self) -> bool {
        self.sequence().is_some()
            || self.mindmap().is_some()
            || self.timeline().is_some()
            || self.items().is_some()
    }

    /// The kind of graph the document holds when it is drawn from `chart` and takes its own
    /// drawing edits: adding, renaming, connecting, and deleting nodes and edges (WYSIWY-22,
    /// WYSIWY-23, WYSIWY-24, WYSIWY-25).
    pub fn graph(&self) -> Option<Graph> {
        if self.other.is_some() {
            return None;
        }
        match Kind::of_lang(&self.source, self.lang()) {
            Kind::State => Some(Graph::State),
            Kind::Class => Some(Graph::Class),
            Kind::Er => Some(Graph::Er),
            Kind::Requirement => Some(Graph::Requirement),
            Kind::Dot => Some(Graph::Dot),
            Kind::PlantUml if plantuml::edit::editable(&self.source) => Some(Graph::PlantUml),
            _ => None,
        }
    }

    /// Whether the document holds a Mermaid state diagram (WYSIWY-22).
    #[cfg(test)]
    pub fn is_state(&self) -> bool {
        self.graph() == Some(Graph::State)
    }

    /// Whether the document holds a Mermaid class diagram (WYSIWY-23).
    #[cfg(test)]
    pub fn is_class(&self) -> bool {
        self.graph() == Some(Graph::Class)
    }

    /// Whether drawing edits go through a diagram's own edit module rather than
    /// `flowchart::edit` (WYSIWY-21 to WYSIWY-24).
    pub fn own_edits(&self) -> bool {
        self.scene_edits() || self.graph().is_some()
    }

    /// The drawing of whichever diagram the document holds.
    pub fn scene(&self, metrics: &impl TextMetrics, theme: &Theme) -> Result<Scene> {
        // The diagram's own theme settings win over the app's (MTHEME-1).
        let theme = &self.theme.apply(theme);
        let mut scene = match &self.other {
            Some(d) => d.scene(metrics, theme),
            None => sirene_core::scene::flowchart(&self.chart, metrics, theme),
        }?;
        scene.accessible = self.accessible.clone();
        Ok(scene)
    }

    /// The text a save writes: the diagram's, or the whole Markdown file's.
    pub fn text(&self) -> &str {
        match &self.markdown {
            Some(md) => &md.text,
            None => &self.source,
        }
    }

    /// Shows diagram block `i` of a Markdown file. Returns whether the shown block changed.
    pub fn show_block(&mut self, i: usize) -> bool {
        if self.package {
            // The pages of a Visio drawing.
            let Some(Diagram::Visio(v)) = &self.other else {
                return false;
            };
            if i == v.page() {
                return false;
            }
            let Some(next) = v.with_page(i) else {
                return false;
            };
            self.other = Some(Diagram::Visio(next));
            return true;
        }
        let Some(md) = &mut self.markdown else {
            return false;
        };
        let Some(block) = md.blocks.get(i) else {
            return false;
        };
        if i == md.block {
            return false;
        }
        md.block = i;
        self.source = block.code.clone();
        self.lower();
        true
    }

    /// For a Markdown file: the shown block (from 1), the number of blocks, and the shown
    /// block's first line in the file.
    pub fn block_info(&self) -> Option<(usize, usize, usize)> {
        if self.package {
            // For a Visio drawing: the page shown (from 1) and the page count; line 0.
            return match &self.other {
                Some(Diagram::Visio(v)) => Some((v.page() + 1, v.page_count(), 0)),
                _ => None,
            };
        }
        let md = self.markdown.as_ref()?;
        let block = md.blocks.get(md.block)?;
        Some((md.block + 1, md.blocks.len(), block.line))
    }

    /// Reads and parses `path`. A file that cannot be read gives an empty document that
    /// records the error.
    pub fn open(path: &Path) -> Self {
        let doc = Self::read(path);
        match &doc.read_error {
            Some(e) => log::warn!("{}", e.report()),
            None => log::debug!(
                "opened {}: {} bytes, {} problems",
                path.display(),
                doc.source.len(),
                doc.problems.len()
            ),
        }
        doc
    }

    fn read(path: &Path) -> Self {
        // Taken first, so a change during the read moves the stamp the next poll sees.
        let stamp = Stamp::of(path);
        if is_package(path) {
            return Self::read_package(path, stamp, Self::read_bytes(path));
        }
        let (text, error) = Self::read_text(path);
        Self {
            read_error: error,
            stamp,
            ..Self::from_source(Some(path.to_owned()), text)
        }
    }

    /// The bytes of a package file, with an error naming it.
    fn read_bytes(path: &Path) -> Result<Vec<u8>> {
        let context = || format!("cannot read {}", path.display());
        std::fs::File::open(path)
            .map_err(|e| Error::with_source(context(), e))
            .and_then(|f| sirene_core::source::read_bytes(f).map_err(|e| e.context(context())))
    }

    /// A Visio `.vsdx` file's `bytes` drawn read-only; a file that could not be read gives an
    /// empty document that records the error.
    fn read_package(path: &Path, stamp: Option<Stamp>, bytes: Result<Vec<u8>>) -> Self {
        let mut doc = Self::from_source(Some(path.to_owned()), String::new());
        doc.package = true;
        doc.stamp = stamp;
        match bytes {
            Ok(bytes) => {
                doc.fingerprint = fingerprint(&bytes);
                let lowered = diagram::lower_bytes(&bytes, Some(Lang::Visio));
                let lines = sirene_core::diagnostic::LineIndex::new("");
                doc.problems = lowered
                    .diagnostics
                    .iter()
                    .map(|d| {
                        let (line, column) = lines.line_col(d);
                        Problem {
                            range: d.range.into(),
                            line,
                            column,
                            severity: d.severity,
                            message: d.message.clone(),
                        }
                    })
                    .collect();
                doc.other = Some(lowered.diagram);
            }
            Err(e) => doc.read_error = Some(e),
        }
        doc
    }

    /// The file's text, or an empty text and the read error. A file over
    /// `source::MAX_INPUT` bytes is not read.
    fn read_text(path: &Path) -> (String, Option<Error>) {
        match sirene_core::source::read(path) {
            Ok(text) => (text, None),
            Err(e) => (String::new(), Some(e)),
        }
    }

    /// Replaces the text and re-parses it, returning whether it changed.
    pub fn set_source(&mut self, source: String) -> bool {
        if self.package || source == self.source {
            return false;
        }
        if let Some(md) = &mut self.markdown {
            // The code goes back in its block; a file with no block gets one at the end, whose
            // language is detected again on each edit.
            md.text = match (&md.appended, md.blocks.get(md.block)) {
                (Some(before), _) => append_block(before, fence_info(&source, None), &source),
                (None, Some(block)) => block.replace_code(&md.text, &source),
                (None, None) => {
                    let text = append_block(&md.text, fence_info(&source, None), &source);
                    md.appended = Some(std::mem::take(&mut md.text));
                    text
                }
            };
            md.blocks = diagram_blocks(&md.text);
            md.block = md.block.min(md.blocks.len().saturating_sub(1));
        }
        // Parsed after the block is placed, so a changed info string changes the language.
        self.source = source;
        self.lower();
        true
    }

    /// Whether the text differs from the saved text (WYSIWY-3).
    pub fn is_edited(&self) -> bool {
        self.text() != self.saved
    }

    /// Checks the file for changes (WYSIWY-5): an unedited document takes the new text, an
    /// edited one keeps its text and records the conflict.
    pub fn poll(&mut self) -> Disk {
        match self.poll_file() {
            Disk::Unchanged if self.included.iter().any(Included::changed) => {
                self.lower();
                Disk::Included
            }
            disk => disk,
        }
    }

    fn poll_file(&mut self) -> Disk {
        let Some(path) = &self.path else {
            return Disk::Unchanged;
        };
        // This runs every 500ms: skip reading a file whose metadata has not moved, and compare
        // the text before parsing it.
        let stamp = Stamp::of(path);
        // After a conflict, the disk text is read again once the edits are undone, to take it.
        let undone = self.disk_changed && !self.is_edited();
        if let (Some(old), Some(new)) = (&self.stamp, &stamp)
            && old.holds(new)
            && !undone
        {
            return Disk::Unchanged;
        }
        if self.package {
            // Nothing is edited, so changed bytes are always taken. The bytes are compared
            // before they are lowered.
            let bytes = Self::read_bytes(path);
            let same = match &bytes {
                Ok(bytes) => self.read_error.is_none() && fingerprint(bytes) == self.fingerprint,
                Err(e) => self.read_error.as_ref().map(Error::report) == Some(e.report()),
            };
            if same {
                self.stamp = stamp;
                return Disk::Unchanged;
            }
            let next = Self::read_package(&path.clone(), stamp, bytes);
            self.replace(next);
            return Disk::Reloaded;
        }
        let (text, error) = Self::read_text(path);
        if text == self.saved
            && error.as_ref().map(Error::report) == self.read_error.as_ref().map(Error::report)
        {
            // The file is back to the saved text: no conflict remains.
            self.stamp = stamp;
            self.disk_changed = false;
            return Disk::Unchanged;
        }
        if !self.is_edited() {
            let next = Self {
                read_error: error,
                stamp,
                ..Self::from_source(Some(path.clone()), text)
            };
            log::debug!(
                "{} changed on disk; took the new text ({} bytes){}",
                path.display(),
                next.source.len(),
                next.read_error
                    .as_ref()
                    .map_or_else(String::new, |e| format!(": {}", e.report()))
            );
            self.replace(next);
            return Disk::Reloaded;
        }
        // The text seen on disk is recorded, so later polls read the file only when it moves
        // again (or the edits are undone).
        self.stamp = stamp;
        if self.disk_changed {
            return Disk::Unchanged;
        }
        log::debug!(
            "{} changed on disk under unsaved edits; keeping the edits",
            path.display()
        );
        self.disk_changed = true;
        Disk::Conflict
    }

    /// Re-reads the file, dropping unsaved edits. Returns whether the text changed.
    pub fn reload(&mut self) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        log::debug!("reloading {}", path.display());
        let next = Self::open(path);
        let before = self.source.clone();
        self.replace(next);
        self.source != before
    }

    /// Becomes `next`, a new reading of the same file, still showing the same Markdown block.
    fn replace(&mut self, next: Self) {
        let block = self.markdown.as_ref().map_or(0, |md| md.block);
        *self = next;
        self.show_block(block);
    }

    /// Returns the disk state requiring confirmation when saving to this path. This never
    /// reloads the document. Confirmations apply only to the exact observed disk state.
    pub fn save_conflict(&self, path: &Path) -> Option<SaveConflict> {
        if self.package {
            return None;
        }
        let original = self.path.as_deref()?;
        if !same_path(original, path) {
            return None;
        }
        let (text, error) = Self::read_text(path);
        let current_error = error.as_ref().map(Error::report);
        let baseline_error = self.read_error.as_ref().map(Error::report);
        // A missing file can be created, provided no directory entry has appeared since.
        let missing = self.read_error.as_ref().is_some_and(|e| {
            use std::error::Error as _;
            e.source()
                .and_then(|e| e.downcast_ref::<std::io::Error>())
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        }) && matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        if missing {
            return None;
        }
        if baseline_error.is_some() || text != self.saved || current_error != baseline_error {
            Some(SaveConflict {
                path: path.to_owned(),
                resolved: std::fs::canonicalize(path).ok(),
                #[cfg(unix)]
                identity: {
                    use std::os::unix::fs::MetadataExt;
                    std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
                },
                text,
                error: current_error,
                metadata: std::fs::metadata(path)
                    .ok()
                    .map(|m| (m.len(), m.modified().ok())),
            })
        } else {
            None
        }
    }

    fn ensure_save_allowed(&self, path: &Path, approved: Option<&SaveConflict>) -> Result<()> {
        let conflict = self.save_conflict(path);
        if conflict.as_ref() != approved {
            return Err(Error::new(format!(
                "{} changed on disk or could not be read; confirm before overwriting",
                path.display()
            )));
        }
        Ok(())
    }

    /// Writes the text to the file through a temporary file in the same directory
    /// (WYSIWY-4). On failure the document stays edited and records the error.
    #[cfg(test)]
    pub fn save(&mut self) -> Result<()> {
        self.save_confirmed(None)
    }

    /// Saves after approving the exact disk state returned by `save_conflict`.
    pub fn save_confirmed(&mut self, approved: Option<&SaveConflict>) -> Result<()> {
        if self.package {
            let e = Error::new(PACKAGE_READ_ONLY);
            self.write_error = Some(e.clone());
            return Err(e);
        }
        if let Some(path) = &self.path
            && let Err(e) = self.ensure_save_allowed(path, approved)
        {
            self.write_error = Some(e.clone());
            return Err(e);
        }
        self.save_unchecked()
    }

    fn save_unchecked(&mut self) -> Result<()> {
        let result = match &self.path {
            Some(path) => write_atomic(path, self.text().as_bytes())
                .map_err(|e| Error::with_source(format!("cannot write {}", path.display()), e)),
            None => Err(Error::new("no file to save to")),
        };
        match &result {
            Ok(()) => log::debug!("saved {} bytes to {}", self.text().len(), self.name()),
            Err(e) => log::error!("save failed: {}", e.report()),
        }
        match &result {
            Ok(()) => {
                self.saved = self.text().to_owned();
                self.read_error = None;
                self.write_error = None;
                self.disk_changed = false;
            }
            Err(e) => self.write_error = Some(e.clone()),
        }
        result
    }

    /// Saves to `path`, which the document then shows. Saving a diagram as Markdown writes it in
    /// a block named for its language; saving a Markdown file's block as a diagram writes the
    /// block alone. On failure the document keeps its file and records the error.
    #[cfg(test)]
    pub fn save_as(&mut self, path: PathBuf) -> Result<()> {
        self.save_as_confirmed(path, None)
    }

    /// Saves as `path` after approving the exact disk state returned by `save_conflict`.
    pub fn save_as_confirmed(
        &mut self,
        path: PathBuf,
        approved: Option<&SaveConflict>,
    ) -> Result<()> {
        if self.package {
            let e = Error::new(PACKAGE_READ_ONLY);
            self.write_error = Some(e.clone());
            return Err(e);
        }
        if let Err(e) = self.ensure_save_allowed(&path, approved) {
            self.write_error = Some(e.clone());
            return Err(e);
        }
        let markdown = match (&self.markdown, is_markdown(&path)) {
            (Some(_), false) => None,
            (None, true) => {
                let info = fence_info(&self.source, self.lang());
                let text = append_block("", info, &self.source);
                Some(Markdown {
                    blocks: diagram_blocks(&text),
                    text,
                    block: 0,
                    appended: None,
                })
            }
            (markdown, _) => markdown.clone(),
        };
        let lang = self.lang();
        let mut next = Self {
            path: Some(path),
            markdown,
            ..self.clone()
        };
        let result = next.save_unchecked();
        match &result {
            Ok(()) => {
                // The new file's extension may read the diagram as another language, and its
                // directory has other files to include.
                let dir = |d: &Self| d.path.as_deref().and_then(Path::parent).map(Path::to_owned);
                if next.lang() != lang || dir(&next) != dir(self) {
                    next.lower();
                }
                *self = next;
            }
            Err(e) => self.write_error = Some(e.clone()),
        }
        result
    }

    /// Whether saving as `path` drops unsaved edits: a Markdown file's block saved as a diagram
    /// leaves the rest of the Markdown file behind.
    pub fn save_as_drops_edits(&self, path: &Path) -> bool {
        self.markdown.is_some() && !is_markdown(path) && self.is_edited()
    }

    /// The file name, or `Untitled`.
    pub fn name(&self) -> String {
        self.path.as_deref().and_then(Path::file_name).map_or_else(
            || "Untitled".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    /// The window title: the name, marked when edited.
    pub fn title(&self) -> String {
        if self.is_edited() {
            format!("{} (edited)", self.name())
        } else {
            self.name()
        }
    }

    /// One line for the status bar: a write error, a change on disk, a read error, the first
    /// diagnostic (errors first) and a count, or else the title.
    pub fn status(&self) -> String {
        if let Some(e) = &self.write_error {
            return e.report();
        }
        if self.disk_changed {
            return format!(
                "{} changed on disk; Reload discards your edits",
                self.name()
            );
        }
        if let Some(e) = &self.read_error {
            return e.report();
        }
        if self.has_no_blocks() {
            return format!(
                "{} has no diagram blocks; editing adds one at the end",
                self.name()
            );
        }
        match self.status_problem() {
            None => self.title(),
            Some(p) if self.problems.len() == 1 => p.to_string(),
            Some(p) => format!("{p} (+{} more)", self.problems.len() - 1),
        }
    }

    /// The problem `status` shows, when it shows one: the first error, else the first warning.
    pub fn status_problem(&self) -> Option<&Problem> {
        if self.write_error.is_some()
            || self.disk_changed
            || self.read_error.is_some()
            || self.has_no_blocks()
        {
            return None;
        }
        self.problems
            .iter()
            .find(|p| p.severity == Severity::Error)
            .or(self.problems.first())
    }

    /// Whether this is a Markdown file without diagram blocks.
    fn has_no_blocks(&self) -> bool {
        self.markdown
            .as_ref()
            .is_some_and(|md| md.blocks.is_empty())
    }

    /// Whether the document is a binary package (a Visio drawing), whose source pane is
    /// read-only (VISIO-12).
    pub fn is_package(&self) -> bool {
        self.package
    }

    /// Whether the diagram's nodes take shapes, as a Mermaid flowchart's do (WYSIWY-15).
    pub fn takes_shapes(&self) -> bool {
        !self.package && Kind::of_lang(&self.source, self.lang()) == Kind::Flowchart
    }
}

/// Whether two paths identify the same file, including hard links on Unix.
pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    if a == b
        || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
    {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a), Ok(b)) = (std::fs::metadata(a), std::fs::metadata(b)) {
            return (a.dev(), a.ino()) == (b.dev(), b.ino());
        }
    }
    false
}

/// Why a Visio drawing cannot be edited or saved.
const PACKAGE_READ_ONLY: &str = "a Visio drawing is read-only";

/// Whether `path` is read as a Visio package: a `.vsdx`, or a file whose name is not another
/// language's and whose bytes start with the ZIP magic (VISIO-12).
fn is_package(path: &Path) -> bool {
    match Lang::of_path(path) {
        Some(lang) => lang == Lang::Visio,
        None => !is_markdown(path) && starts_with_zip_magic(path),
    }
}

/// Whether the file at `path` starts with `PK\x03\x04`. A file that cannot be read does not.
fn starts_with_zip_magic(path: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::with_capacity(4);
    std::fs::File::open(path)
        .and_then(|f| f.take(4).read_to_end(&mut head))
        .is_ok_and(|_| head == b"PK\x03\x04")
}

/// A hash of a package's bytes, so `poll` can tell a rewrite of the same bytes without lowering
/// them.
fn fingerprint(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

/// The info string of a Markdown block holding `source`, read as `lang` when given: `dot`,
/// `plantuml`, or `mermaid` (MARKDO-1).
fn fence_info(source: &str, lang: Option<Lang>) -> &'static str {
    match Kind::of_lang(source, lang) {
        Kind::Dot => "dot",
        Kind::PlantUml => "plantuml",
        _ => "mermaid",
    }
}

/// Writes `text` to a temporary file beside `path`, then renames it over `path`. A symlink is
/// followed, so the link stays and its target changes; the file keeps its permissions, owner, and
/// group; and the text is on disk before the rename. A read-only file is refused. When the owner
/// cannot be kept (another user's file), the file is written in place instead.
pub(crate) fn write_atomic(path: &Path, text: &[u8]) -> std::io::Result<()> {
    write_atomic_with(path, text, keep_owner)
}

/// Gives `file` the owner and group in `meta`, when they differ.
#[cfg(unix)]
fn keep_owner(file: &std::fs::File, meta: &std::fs::Metadata) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;

    let own = file.metadata()?;
    if (own.uid(), own.gid()) == (meta.uid(), meta.gid()) {
        return Ok(());
    }
    std::os::unix::fs::fchown(file, Some(meta.uid()), Some(meta.gid()))
}

#[cfg(not(unix))]
fn keep_owner(_: &std::fs::File, _: &std::fs::Metadata) -> std::io::Result<()> {
    Ok(())
}

fn write_atomic_with(
    path: &Path,
    text: &[u8],
    keep_owner: impl Fn(&std::fs::File, &std::fs::Metadata) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::io::Write;

    let path = match std::fs::canonicalize(path) {
        Ok(path) => path,
        Err(error) => {
            // A dangling or otherwise unresolvable link must never be replaced by a save.
            if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(error);
            }
            path.to_owned()
        }
    };
    log::debug!("writing {}", path.display());
    let meta = std::fs::metadata(&path).ok();
    if meta.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "the file is read-only",
        ));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut builder = tempfile::Builder::new();
    builder.prefix(".sirene-");
    #[cfg(unix)]
    if meta.is_none() {
        use std::os::unix::fs::PermissionsExt;
        // Match ordinary creation, including the caller's umask.
        builder.permissions(std::fs::Permissions::from_mode(0o666));
    }
    let mut file = match builder.tempfile_in(parent) {
        Ok(file) => file,
        // A writable file in a directory that is not: write the file itself.
        Err(e) if meta.is_some() && e.kind() == std::io::ErrorKind::PermissionDenied => {
            log::debug!(
                "cannot create a file beside {}; writing in place",
                path.display()
            );
            return write_in_place(&path, text);
        }
        Err(e) => return Err(e),
    };
    if let Some(meta) = &meta {
        file.as_file().set_permissions(meta.permissions())?;
        if keep_owner(file.as_file(), meta).is_err() {
            log::debug!("cannot keep the file's owner; writing in place");
            drop(file);
            return write_in_place(&path, text);
        }
    }
    file.write_all(text)?;
    file.as_file().sync_all()?;
    file.persist(&path).map_err(|e| e.error)?;
    Ok(())
}

/// Overwrites `path` itself, keeping its inode and so its owner.
fn write_in_place(path: &Path, text: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)?;
    file.write_all(text)?;
    file.sync_all()
}

/// A visible failure placeholder used only at the viewer's reporting boundary.
pub(crate) fn error_scene(error: &Error, theme: &Theme) -> Scene {
    use sirene_core::scene::{Element, Owner, Primitive, Pt};
    let text = error.report();
    let width = (text.chars().count() as f32 * theme.font_size).max(240.0);
    let center = Pt::new(width / 2.0, theme.line_height * 1.5);
    let text = Primitive::text(text, center, theme.font_size, theme.text);
    let elements = vec![Element::new(Owner::Diagram, text)];
    Scene::new(width, theme.line_height * 3.0, theme.background, elements)
}

/// The test-only `.vsdx` package writer, shared with `sirene-core`'s tests.
#[cfg(test)]
#[path = "../../sirene-core/src/visio/testpkg.rs"]
pub(crate) mod testpkg;

#[cfg(test)]
mod tests {
    use super::*;

    /// DISPLA-15: the window's drawing has the document's accessible title and description, as
    /// its SVG exports do, and they follow an edit.
    #[test]
    fn accessible_text_is_exported() {
        let mut d = Document::untitled();
        let draw = |d: &Document| {
            let scene = d.scene(&sirene_core::scene::Approx, &Theme::LIGHT).unwrap();
            sirene_core::scene::svg::write(&scene)
        };
        d.set_source(
            "flowchart LR\naccTitle: Sign in\naccDescr: From form to session\na --> b\n".into(),
        );
        let svg = draw(&d);
        assert!(svg.contains(">Sign in</title>"), "{svg}");
        assert!(svg.contains(">From form to session</desc>"), "{svg}");
        d.set_source("pie\naccTitle: Share\n\"a\" : 1\n".into());
        let svg = draw(&d);
        assert!(
            svg.contains(">Share</title>") && !svg.contains("<desc"),
            "{svg}"
        );
        d.set_source("pie\n\"a\" : 1\n".into());
        assert!(!draw(&d).contains("<title"));
    }

    /// VISIO-12: a `.vsdx` opens as a read-only drawing of its pages; it is never saved over.
    #[test]
    fn a_vsdx_opens_read_only_with_pages() {
        use crate::document::testpkg::{Builder, rect_geometry, shape, xform};
        let sh = shape(
            1,
            "",
            &format!("{}{}", xform(1.0, 1.0, 2.0, 1.0), rect_geometry(2.0, 1.0)),
        );
        let bytes = Builder::new()
            .page(6.0, 4.0, &sh)
            .page(3.0, 2.0, &sh)
            .build();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.vsdx");
        std::fs::write(&path, &bytes).unwrap();
        let mut d = Document::open(&path);
        assert!(d.read_error.is_none() && d.problems.is_empty());
        assert_eq!(d.read_only(), Some("a Visio drawing is read-only"));
        assert_eq!(d.block_info(), Some((1, 2, 0)));
        let scene = d.scene(&sirene_core::scene::Approx, &Theme::LIGHT).unwrap();
        assert_eq!((scene.width, scene.height), (576.0, 384.0));
        assert!(!d.show_block(0) && d.show_block(1) && !d.show_block(2));
        assert_eq!(d.block_info(), Some((2, 2, 0)));
        let scene = d.scene(&sirene_core::scene::Approx, &Theme::LIGHT).unwrap();
        assert_eq!(scene.width, 288.0);
        // Never edited or saved.
        assert!(!d.set_source("x".into()) && !d.is_edited());
        assert!(d.save().is_err() && d.save_as(dir.path().join("b.mmd")).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(!dir.path().join("b.mmd").exists());
        assert_eq!(d.poll(), Disk::Unchanged);
        // A changed file is taken, back on its first page.
        let one = Builder::new().page(6.0, 4.0, &sh).build();
        std::fs::write(&path, &one).unwrap();
        assert_eq!(d.poll(), Disk::Reloaded);
        assert_eq!(d.block_info(), Some((1, 1, 0)));
        // A package that cannot be read is a problem, not a panic.
        std::fs::write(&path, b"PK\x03\x04 junk").unwrap();
        let bad = Document::open(&path);
        assert!(
            bad.problems
                .iter()
                .any(|p| p.severity == sirene_core::Severity::Error)
        );
    }

    /// ERRORH-2: presentation does not discard typed filesystem or UTF-8 causes.
    #[test]
    fn read_and_save_errors_retain_sources() {
        use std::error::Error as _;
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::open(&dir.path().join("missing.mmd"));
        let error = doc.read_error.as_ref().unwrap();
        assert_eq!(
            error
                .source()
                .unwrap()
                .downcast_ref::<std::io::Error>()
                .unwrap()
                .kind(),
            std::io::ErrorKind::NotFound
        );
        assert!(doc.status().contains("missing.mmd"));
        let invalid = dir.path().join("invalid.mmd");
        std::fs::write(&invalid, [0xff]).unwrap();
        let doc_utf8 = Document::open(&invalid);
        let error = doc_utf8.read_error.as_ref().unwrap();
        let encoding = error.source().unwrap().downcast_ref::<Error>().unwrap();
        assert!(
            encoding
                .source()
                .unwrap()
                .is::<std::string::FromUtf8Error>()
        );
        assert!(
            doc_utf8.status().contains("offset 0"),
            "{}",
            doc_utf8.status()
        );
        doc.path = Some(dir.path().join("missing-dir/output.mmd"));
        let error = doc.save().unwrap_err();
        assert_eq!(
            error
                .source()
                .unwrap()
                .downcast_ref::<std::io::Error>()
                .unwrap()
                .kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(doc.status(), error.report());
    }

    #[test]
    fn untitled_document() {
        let d = Document::untitled();
        assert_eq!(d.name(), "Untitled");
        assert_eq!(d.title(), "Untitled");
        assert_eq!(d.chart.nodes.len(), 2);
        assert!(!d.is_edited());
        assert_eq!(d.status(), "Untitled");
        let mut d = d;
        assert_eq!(d.poll(), Disk::Unchanged);
        assert!(!d.reload());
        assert_eq!(d.save().unwrap_err().report(), "no file to save to");
        assert_eq!(d.status(), "no file to save to");
    }

    #[test]
    fn empty_text_has_an_error() {
        let d = Document::from_source(None, String::new());
        assert!(d.chart.nodes.is_empty());
        assert_eq!(
            d.status(),
            "1:1: error: there is no diagram; one starts with its type, such as `flowchart LR`"
        );
        assert_eq!(d.problems[0].range, 0..0);
    }

    /// The drawing takes the diagram's own theme: DOT's `bgcolor` as well as Mermaid's settings,
    /// and an edit re-reads it.
    #[test]
    fn scene_uses_the_diagram_theme() {
        use sirene_core::scene::{Approx, Color};
        let mut d = Document::from_source(None, "digraph { bgcolor=red; a }".into());
        let light = Theme::LIGHT;
        assert_eq!(
            d.scene(&Approx, &light).unwrap().background,
            Color::rgb(0xff0000)
        );
        d.set_source("digraph { a }".into());
        assert_eq!(
            d.scene(&Approx, &light).unwrap().background,
            light.background
        );
        d.set_source(
            "%%{init: {'themeVariables': {'background': '#00ff00'}}}%%\nflowchart\nA\n".into(),
        );
        assert_eq!(
            d.scene(&Approx, &light).unwrap().background,
            Color::rgb(0x00ff00)
        );
    }

    #[test]
    fn edits_reparse_and_mark_the_document() {
        let mut d = Document::untitled();
        assert!(!d.set_source(STARTER.into()));
        assert!(d.set_source("flowchart TD\nA --> B --> C\n".into()));
        assert_eq!(d.chart.nodes.len(), 3);
        assert!(d.is_edited());
        assert_eq!(d.title(), "Untitled (edited)");
        assert_eq!(d.status(), "Untitled (edited)");
        assert!(d.set_source(STARTER.into()));
        assert!(!d.is_edited());
    }

    #[test]
    fn opens_and_polls() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        std::fs::write(&path, "flowchart LR\nA --> B\n").unwrap();
        let mut d = Document::open(&path);
        assert_eq!(d.name(), "a.mmd");
        assert_eq!(d.chart.nodes.len(), 2);
        assert_eq!(d.status(), "a.mmd");
        assert_eq!(d.poll(), Disk::Unchanged);

        std::fs::write(&path, "flowchart LR\nA --> B --> C\n").unwrap();
        assert_eq!(d.poll(), Disk::Reloaded);
        assert_eq!(d.chart.nodes.len(), 3);

        std::fs::remove_file(&path).unwrap();
        assert_eq!(d.poll(), Disk::Reloaded);
        assert!(d.read_error.is_some());
        assert!(d.status().starts_with("cannot read "));
        assert_eq!(d.poll(), Disk::Unchanged);

        // A huge file is refused, not read.
        let big = std::fs::File::create(&path).unwrap();
        big.set_len(sirene_core::source::MAX_INPUT + 1).unwrap();
        let d = Document::open(&path);
        assert!(d.source.is_empty());
        assert!(
            d.status().ends_with("the text is over 64 MiB"),
            "{}",
            d.status()
        );
    }

    /// The files a PlantUML document includes are read from its directory, again when they change,
    /// also under unsaved edits, and from the new directory after Save As (PPRE-6).
    #[test]
    fn included_files_are_polled() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.puml");
        std::fs::write(&path, "@startuml\n!include b.puml\nnode A\n@enduml\n").unwrap();
        let mut d = Document::open(&path);
        let nodes = |d: &Document| {
            d.chart
                .nodes
                .iter()
                .map(|n| n.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(nodes(&d), ["A"]);
        assert_eq!(d.problems[0].message, "cannot read `b.puml`: no such file");
        assert_eq!(d.poll(), Disk::Unchanged);

        std::fs::write(tmp.path().join("b.puml"), "node B\n").unwrap();
        assert_eq!(d.poll(), Disk::Included);
        assert_eq!(nodes(&d), ["B", "A"]);
        assert!(d.problems.is_empty());
        assert_eq!(d.poll(), Disk::Unchanged);

        let edited = d.source.replace("node A", "node Z");
        assert!(d.set_source(edited));
        std::fs::write(tmp.path().join("b.puml"), "node Bee\n").unwrap();
        assert_eq!(d.poll(), Disk::Included);
        assert_eq!(nodes(&d), ["Bee", "Z"]);
        assert!(d.is_edited());

        let other = tmp.path().join("other");
        std::fs::create_dir(&other).unwrap();
        d.save_as(other.join("a.puml")).unwrap();
        assert_eq!(nodes(&d), ["Z"]);
    }

    #[test]
    fn polls_skip_reading_a_file_whose_metadata_held() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        let write = |text: &str, modified| {
            let f = std::fs::File::create(&path).unwrap();
            std::io::Write::write_all(&mut &f, text.as_bytes()).unwrap();
            f.set_modified(modified).unwrap();
        };
        write("flowchart LR\nA --> B\n", old);
        let mut d = Document::open(&path);
        assert_eq!(d.chart.nodes.len(), 2);

        // Same size and time: not read, so the change is not seen.
        write("flowchart LR\nA --> C\n", old);
        #[cfg(unix)]
        {
            // Rewriting moved the change time; put the stamp back to match it.
            d.stamp = Stamp::of(&path);
        }
        assert_eq!(d.poll(), Disk::Unchanged);
        assert_eq!(d.source, "flowchart LR\nA --> B\n");

        // A new modification time is read.
        write("flowchart LR\nA --> C\n", std::time::SystemTime::now());
        assert_eq!(d.poll(), Disk::Reloaded);
        assert_eq!(d.source, "flowchart LR\nA --> C\n");

        // Within `RACY` of the modification time, the file is read on every poll.
        let racy = Stamp::of(&path).unwrap();
        assert!(!racy.holds(&racy));
    }

    #[test]
    fn disk_changes_under_edits_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        std::fs::write(&path, "flowchart LR\nA\n").unwrap();
        let mut d = Document::open(&path);
        d.set_source("flowchart LR\nA --> Mine\n".into());
        std::fs::write(&path, "flowchart LR\nA --> Theirs\n").unwrap();
        assert_eq!(d.poll(), Disk::Conflict);
        assert_eq!(d.source, "flowchart LR\nA --> Mine\n");
        assert_eq!(
            d.status(),
            "a.mmd changed on disk; Reload discards your edits"
        );
        assert_eq!(d.poll(), Disk::Unchanged);

        assert!(d.reload());
        assert_eq!(d.source, "flowchart LR\nA --> Theirs\n");
        assert!(!d.disk_changed);
        assert!(!d.is_edited());
        assert!(!d.reload());
    }

    /// Under unsaved edits, a conflict records the stamp of the text seen on disk, so later polls
    /// do not read the file again; undoing the edits takes the disk text, and a file put back to
    /// the saved text clears the conflict.
    #[test]
    fn conflicts_read_the_file_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        let write = |text: &str, ago: u64| {
            let f = std::fs::File::create(&path).unwrap();
            std::io::Write::write_all(&mut &f, text.as_bytes()).unwrap();
            let modified = std::time::SystemTime::now() - std::time::Duration::from_secs(ago);
            f.set_modified(modified).unwrap();
        };
        write("flowchart LR\nA\n", 60);
        let mut d = Document::open(&path);
        d.set_source("flowchart LR\nA --> Mine\n".into());
        write("flowchart LR\nA --> Theirs\n", 50);
        assert_eq!(d.poll(), Disk::Conflict);
        // The stamp now describes the file, so the next poll does not read it.
        let now = Stamp::of(&path).unwrap();
        assert!(d.stamp.as_ref().is_some_and(|s| s.holds(&now)));
        assert_eq!(d.poll(), Disk::Unchanged);
        assert_eq!(d.source, "flowchart LR\nA --> Mine\n");

        // Undoing the edits takes the disk text.
        d.set_source("flowchart LR\nA\n".into());
        assert_eq!(d.poll(), Disk::Reloaded);
        assert_eq!(d.source, "flowchart LR\nA --> Theirs\n");
        assert!(!d.disk_changed && !d.is_edited());

        // A file put back to the saved text clears the conflict and its status.
        d.set_source("flowchart LR\nA --> Mine\n".into());
        write("flowchart LR\nA --> Other\n", 40);
        assert_eq!(d.poll(), Disk::Conflict);
        write("flowchart LR\nA --> Theirs\n", 30);
        assert_eq!(d.poll(), Disk::Unchanged);
        assert!(!d.disk_changed);
        assert_eq!(d.status(), "a.mmd (edited)");
        assert!(d.save_conflict(&path).is_none());
    }

    /// A modification time in the future is trusted while it stays far enough ahead, so polls
    /// do not read the file every time.
    #[test]
    fn future_modification_times_are_not_reread() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        let ahead = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        let write = |text: &str| {
            let f = std::fs::File::create(&path).unwrap();
            std::io::Write::write_all(&mut &f, text.as_bytes()).unwrap();
            f.set_modified(ahead).unwrap();
        };
        write("flowchart LR\nA --> B\n");
        let mut d = Document::open(&path);
        assert_eq!(d.poll(), Disk::Unchanged);
        // Same size and time: not read, so the change is not seen.
        write("flowchart LR\nA --> C\n");
        #[cfg(unix)]
        {
            // Rewriting moved the change time; put the stamp back to match it.
            d.stamp = Stamp::of(&path);
        }
        assert_eq!(d.poll(), Disk::Unchanged);
        assert_eq!(d.source, "flowchart LR\nA --> B\n");
        // A time just ahead of now is not trusted.
        let soon = Stamp {
            modified: std::time::SystemTime::now() + RACY / 2,
            ..Stamp::of(&path).unwrap()
        };
        assert!(!soon.holds(&soon));
    }

    /// VISIO-12: a file whose name is not another language's and whose bytes start with the ZIP
    /// magic is read as a Visio drawing; a Markdown file is not.
    #[test]
    fn zip_magic_files_open_as_packages() {
        use crate::document::testpkg::{Builder, rect_geometry, shape, xform};
        let sh = shape(
            1,
            "",
            &format!("{}{}", xform(1.0, 1.0, 2.0, 1.0), rect_geometry(2.0, 1.0)),
        );
        let bytes = Builder::new().page(6.0, 4.0, &sh).build();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drawing");
        std::fs::write(&path, &bytes).unwrap();
        let mut d = Document::open(&path);
        assert!(
            d.read_error.is_none() && d.problems.is_empty(),
            "{:?}",
            d.problems
        );
        assert!(d.is_package());
        assert_eq!(d.read_only(), Some("a Visio drawing is read-only"));
        assert_eq!(d.block_info(), Some((1, 1, 0)));
        assert_eq!(d.poll(), Disk::Unchanged);
        // Rewriting the same bytes is not a change.
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(d.poll(), Disk::Unchanged);
        // Text files are not packages.
        let text = dir.path().join("notes");
        std::fs::write(&text, "flowchart\nA\n").unwrap();
        assert!(!Document::open(&text).is_package());
        let md = dir.path().join("notes.md");
        std::fs::write(&md, &bytes).unwrap();
        assert!(!Document::open(&md).is_package());
        let mmd = dir.path().join("a.mmd");
        std::fs::write(&mmd, &bytes).unwrap();
        assert!(!Document::open(&mmd).is_package());
    }

    #[test]
    fn saves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        std::fs::write(&path, "flowchart LR\nA\n").unwrap();
        let mut d = Document::open(&path);
        d.set_source("flowchart LR\nA --> B\n".into());
        std::fs::write(&path, "flowchart LR\nX\n").unwrap();
        assert_eq!(d.poll(), Disk::Conflict);
        let conflict = d.save_conflict(&path).unwrap();
        d.save_confirmed(Some(&conflict)).unwrap();
        assert!(!d.is_edited());
        assert!(!d.disk_changed);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "flowchart LR\nA --> B\n"
        );
        assert_eq!(d.poll(), Disk::Unchanged);
        let leftovers = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(leftovers, 1);

        let mut d = Document::untitled();
        let other = dir.path().join("b.mmd");
        d.save_as(other.clone()).unwrap();
        assert_eq!(d.name(), "b.mmd");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), STARTER);
    }

    /// A save keeps the file's mode, writes through a symlink, and never writes through
    /// whatever sits at the temporary name.
    #[cfg(unix)]
    #[test]
    fn saves_keep_modes_and_links() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("real.mmd");
        std::fs::write(&target, "flowchart LR\nA\n").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.path().join("link.mmd");
        symlink(&target, &link).unwrap();
        // The old temporary name is unrelated and must not be touched.
        let victim = dir.path().join("victim");
        std::fs::write(&victim, "keep").unwrap();
        symlink(&victim, dir.path().join(".real.mmd.sirene-save")).unwrap();

        let mut d = Document::open(&link);
        d.set_source("flowchart LR\nA --> B\n".into());
        d.save().unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "flowchart LR\nA --> B\n"
        );
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        let mut names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [".real.mmd.sirene-save", "link.mmd", "real.mmd", "victim"]
        );
        assert_eq!(d.poll(), Disk::Unchanged);
    }

    #[test]
    fn save_preserves_file_at_old_temporary_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        let existing = dir.path().join(".a.mmd.sirene-save");
        std::fs::write(&path, "old").unwrap();
        std::fs::write(&existing, "unrelated").unwrap();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(existing).unwrap(), "unrelated");
    }

    #[cfg(unix)]
    #[test]
    fn new_file_uses_normal_creation_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let normal = dir.path().join("normal");
        let saved = dir.path().join("saved");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&normal)
            .unwrap();
        write_atomic(&saved, b"new").unwrap();
        assert_eq!(
            std::fs::metadata(normal).unwrap().permissions().mode() & 0o777,
            std::fs::metadata(saved).unwrap().permissions().mode() & 0o777
        );
    }

    #[cfg(unix)]
    #[test]
    fn save_does_not_replace_dangling_symlink() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("link.mmd");
        symlink("missing.mmd", &link).unwrap();
        assert!(write_atomic(&link, b"new").is_err());
        assert_eq!(std::fs::read_link(&link).unwrap(), Path::new("missing.mmd"));
        assert!(!dir.path().join("missing.mmd").exists());
    }

    #[test]
    fn simultaneous_saves_do_not_share_staging_files() {
        use std::sync::{Arc, Barrier};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        std::fs::write(&path, "old").unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let workers: Vec<_> = [b"first".as_slice(), b"second".as_slice()]
            .into_iter()
            .map(|data| {
                let path = path.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    write_atomic_with(&path, data, |_, _| {
                        barrier.wait();
                        Ok(())
                    })
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap().unwrap();
        }
        let saved = std::fs::read(&path).unwrap();
        assert!(saved == b"first" || saved == b"second");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// A read-only file is refused and left alone.
    #[test]
    fn read_only_files_are_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        std::fs::write(&path, "flowchart LR\nA\n").unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms).unwrap();
        let mut d = Document::open(&path);
        d.set_source("flowchart LR\nA --> B\n".into());
        let err = d.save().unwrap_err();
        assert_eq!(
            err.report(),
            format!("cannot write {}: the file is read-only", path.display())
        );
        assert!(d.is_edited());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "flowchart LR\nA\n");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// When the owner cannot be kept, the file is overwritten in place: same inode, so same
    /// owner, and no temporary file left.
    #[cfg(unix)]
    #[test]
    fn saves_in_place_when_the_owner_cannot_be_kept() {
        use std::os::unix::fs::MetadataExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mmd");
        std::fs::write(&path, "flowchart LR\nA --> B --> C\n").unwrap();
        let inode = std::fs::metadata(&path).unwrap().ino();
        let refuse = |_: &std::fs::File, _: &std::fs::Metadata| {
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
        };
        write_atomic_with(&path, b"flowchart LR\nA\n", refuse).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "flowchart LR\nA\n");
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), inode);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        // A normal save replaces the inode, keeping the owner.
        write_atomic(&path, b"flowchart LR\nB\n").unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        assert_ne!(meta.ino(), inode);
        let dir_meta = std::fs::metadata(dir.path()).unwrap();
        assert_eq!((meta.uid(), meta.gid()), (dir_meta.uid(), dir_meta.gid()));

        // The in-place write's own failure is reported.
        let gone = dir.path().join("gone").join("a.mmd");
        assert!(write_in_place(&gone, b"x").is_err());
    }

    /// A writable file in a directory that is not is saved in place.
    #[cfg(unix)]
    #[test]
    fn saves_in_place_in_a_read_only_directory() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("shared");
        std::fs::create_dir(&sub).unwrap();
        let path = sub.join("a.mmd");
        std::fs::write(&path, "flowchart LR\nA\n").unwrap();
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Root may create files anywhere, so the directory would not refuse.
        let refused = tempfile::tempfile_in(&sub).is_err();
        let mut d = Document::open(&path);
        d.set_source("flowchart LR\nA --> B\n".into());
        let saved = d.save();
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).unwrap();
        saved.unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "flowchart LR\nA --> B\n"
        );
        if refused {
            assert_eq!(std::fs::read_dir(&sub).unwrap().count(), 1);
        }
    }

    /// The block added to a Markdown file with none takes its language from the code typed so
    /// far, not from the first keystroke.
    #[test]
    fn appended_block_follows_the_typed_language() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.md");
        std::fs::write(&path, "# Notes\n").unwrap();
        let mut d = Document::open(&path);
        let typed = "digraph { a -> b }\n";
        for end in 1..=typed.len() {
            d.set_source(typed[..end].to_owned());
        }
        assert_eq!(d.lang(), Some(Lang::Dot));
        assert!(d.problems.is_empty(), "{:?}", d.problems);
        let md = d.markdown.as_ref().unwrap();
        assert_eq!(md.blocks.len(), 1);
        assert!(md.text.starts_with("# Notes\n"), "{}", md.text);
        assert!(
            md.text.contains("```dot\ndigraph { a -> b }\n```"),
            "{}",
            md.text
        );
    }

    #[test]
    fn failed_saves_keep_the_edits() {
        let dir = tempfile::tempdir().unwrap();
        let mut d = Document::untitled();
        d.set_source("flowchart LR\nA --> B\n".into());
        let path = dir.path().join("missing").join("a.mmd");
        let err = d.save_as(path).unwrap_err();
        assert!(err.report().starts_with("cannot write "), "{err}");
        assert!(d.is_edited());
        assert_eq!(d.status(), err.report());
        // The document keeps its file (none), so a poll finds nothing.
        assert_eq!(d.title(), "Untitled (edited)");
        assert_eq!(d.poll(), Disk::Unchanged);
        assert_eq!(d.source, "flowchart LR\nA --> B\n");
    }

    #[test]
    fn status_prefers_errors() {
        let d = Document::from_source(
            None,
            "flowchart\nclick Z cb\nlinkStyle 9 color:red\n".into(),
        );
        let status = d.status();
        assert!(status.starts_with("3:"), "{status}");
        assert!(status.ends_with("(+1 more)"), "{status}");
        let d = Document::from_source(None, "flowchart\nclick Z cb\n".into());
        assert_eq!(
            d.status(),
            "2:7: warning: `click` refers to unknown node `Z`"
        );
        assert_eq!(d.problems[0].range, 16..17);
    }
}
