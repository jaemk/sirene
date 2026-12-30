//! Lowers a DOT syntax tree to the graph model (DOT-2, DOT-3).

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use rowan::TextRange;

use super::parser;
use super::x11::X11;
use crate::diagnostic::Diagnostic;
use crate::flowchart::formula;
use crate::flowchart::text::decode_html_entities;
use crate::flowchart::{
    Align, Arrow, Click, Compass, Delim, Direction, Edge, EdgeOrder, Field as RecordField,
    Flowchart, Label, Node, Note, NoteSide, RankEnd, Record, Row, Shape, Span, Stroke, Style,
    Subgraph,
};
use crate::scene::{Color, Theme, parse_color};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{SyntaxNode, SyntaxToken};

/// A lowered DOT graph: the graph model, the problems found, and the graph's `bgcolor`.
pub(crate) struct Output {
    pub flowchart: Flowchart,
    pub diagnostics: Vec<Diagnostic>,
    pub background: Option<Color>,
}

pub(crate) fn lower(root: &SyntaxNode) -> Output {
    let mut l = Lowerer {
        src: root.text().to_string(),
        ..Lowerer::default()
    };
    let mut graphs = root.children().filter(|n| n.kind() == DOT_GRAPH);
    if let Some(g) = graphs.next() {
        l.graph(&g);
    }
    for extra in graphs {
        l.warning(
            extra.text_range(),
            "only the first graph in a file is drawn",
        );
    }
    l.finish()
}

/// An attribute value: the text of a quoted string, name, or numeral, or of an HTML string
/// without its outer `<` and `>`. The text is shared: defaults are copied to every node, edge,
/// and cluster they apply to (DOT-6).
#[derive(Debug, Clone)]
struct Value {
    text: Rc<str>,
    html: bool,
}

#[derive(Debug, Clone)]
struct Attr {
    key: String,
    value: Value,
    range: TextRange,
}

/// The last value of `key` among `attrs`.
fn get<'a>(attrs: &'a [Attr], key: &str) -> Option<&'a Attr> {
    attrs.iter().rev().find(|a| a.key == key)
}

fn get_text<'a>(attrs: &'a [Attr], key: &str) -> Option<&'a str> {
    get(attrs, key).map(|a| &*a.value.text)
}

/// Attributes ignored without a warning (DOT-3), as a drawing without them has the same content:
/// the links of an edge's ends, names for other tools, output pages and resolution, the positions
/// a layout run writes into its output, fonts, sizes, and what tunes Graphviz's layouts.
const QUIET_ATTRS: &[&str] = &[
    "Damping",
    "K",
    "TBbalance",
    "_background",
    "area",
    "arrowsize",
    "bb",
    "beautify",
    "center",
    "charset",
    "class",
    "comment",
    "concentrate",
    "decorate",
    "defaultdist",
    "dim",
    "dimen",
    "diredgeconstraints",
    "dpi",
    "edgeURL",
    "edgehref",
    "edgetarget",
    "edgetooltip",
    "epsilon",
    "esep",
    "fixedsize",
    "fontname",
    "fontnames",
    "fontpath",
    "fontsize",
    "forcelabels",
    "gradientangle",
    "headURL",
    "head_lp",
    "headclip",
    "headhref",
    "headtarget",
    "headtooltip",
    "height",
    "id",
    "imagepath",
    "imagepos",
    "imagescale",
    "inputscale",
    "labelURL",
    "labelangle",
    "labeldistance",
    "labelfloat",
    "labelfontname",
    "labelfontsize",
    "labelhref",
    "labeljust",
    "labelloc",
    "labeltarget",
    "labeltooltip",
    "layout",
    "len",
    "levels",
    "levelsgap",
    "lheight",
    "linelength",
    "lp",
    "lwidth",
    "margin",
    "maxiter",
    "mclimit",
    "mindist",
    "mode",
    "model",
    "newrank",
    "nodesep",
    "nojustify",
    "normalize",
    "notranslate",
    "nslimit",
    "nslimit1",
    "oneblock",
    "outputorder",
    "overlap",
    "overlap_scaling",
    "overlap_shrink",
    "pack",
    "packmode",
    "pad",
    "page",
    "pagedir",
    "pin",
    "pos",
    "quadtree",
    "quantum",
    "radius",
    "ranksep",
    "ratio",
    "rects",
    "regular",
    "remincross",
    "repulsiveforce",
    "resolution",
    "root",
    "samehead",
    "sametail",
    "samplepoints",
    "scale",
    "searchsize",
    "sep",
    "showboxes",
    "size",
    "smoothing",
    "sortv",
    "splines",
    "start",
    "stylesheet",
    "tailURL",
    "tail_lp",
    "tailclip",
    "tailhref",
    "tailtarget",
    "tailtooltip",
    "truecolor",
    "vertices",
    "viewport",
    "voro_margin",
    "weight",
    "width",
    "xdotversion",
    "xlp",
    "z",
];

/// Whether `key` is one of [`QUIET_ATTRS`] or an `xdot` drawing (`_draw_`, `_ldraw_`, ...).
fn is_quiet(key: &str) -> bool {
    QUIET_ATTRS.contains(&key) || key.starts_with('_') && key.ends_with("draw_")
}

/// Whether a `target` reads attribute `key`: a scope passes on only these as defaults. A
/// cluster also reads `penwidth`.
fn is_read(target: Target, key: &str) -> bool {
    match target {
        Target::Graph => GRAPH_ATTRS.contains(&key) || key == "penwidth",
        Target::Node => NODE_ATTRS.contains(&key),
        Target::Edge => EDGE_ATTRS.contains(&key),
    }
}

/// Sets a default in a scope's list: a later value replaces an earlier one and attributes
/// nothing reads are dropped, so a list holds a few shared values however often it is set.
fn set_default(list: &mut Vec<Attr>, attr: Attr, target: Target) {
    if !is_read(target, &attr.key) {
        return;
    }
    match list.iter_mut().find(|a| a.key == attr.key) {
        Some(slot) => *slot = attr,
        None => list.push(attr),
    }
}

/// What a statement's attributes apply to, for knowing which are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Graph,
    Node,
    Edge,
}

pub(crate) const GRAPH_ATTRS: &[&str] = &[
    "rankdir",
    "label",
    "bgcolor",
    "color",
    "fillcolor",
    "pencolor",
    "fontcolor",
    "style",
    "compound",
    "ordering",
    "peripheries",
    "cluster",
    "URL",
    "href",
    "target",
    "tooltip",
];
pub(crate) const NODE_ATTRS: &[&str] = &[
    "label",
    "xlabel",
    "shape",
    "sides",
    "style",
    "color",
    "fillcolor",
    "fontcolor",
    "penwidth",
    "ordering",
    "group",
    "peripheries",
    "URL",
    "href",
    "target",
    "tooltip",
];
pub(crate) const EDGE_ATTRS: &[&str] = &[
    "label",
    "xlabel",
    "headlabel",
    "taillabel",
    "style",
    "color",
    "fontcolor",
    "penwidth",
    "arrowhead",
    "arrowtail",
    "dir",
    "minlen",
    "constraint",
    "lhead",
    "ltail",
    "headport",
    "tailport",
    "URL",
    "href",
    "target",
    "tooltip",
    "edgeURL",
    "edgehref",
    "edgetarget",
    "edgetooltip",
    "labelURL",
    "labelhref",
    "labeltarget",
    "labeltooltip",
];

/// The attributes of a link: its URL under two names, the first one winning, where it opens, and
/// its tooltip.
type LinkAttrs = [&'static str; 4];

const LINK: LinkAttrs = ["href", "URL", "target", "tooltip"];
/// The links an edge may have, of which it is drawn with the first: its own, its line's, and its
/// label's.
const EDGE_LINKS: [LinkAttrs; 3] = [
    LINK,
    ["edgehref", "edgeURL", "edgetarget", "edgetooltip"],
    ["labelhref", "labelURL", "labeltarget", "labeltooltip"],
];

/// Whether `x` is a compass point, `c` and `_` (the center) included.
fn is_compass(x: &str) -> bool {
    Compass::parse(x).is_some() || matches!(x, "c" | "C" | "_")
}

/// A Graphviz boolean: `true`, `yes`, `false`, `no` in any case, or an integer, nonzero for true.
fn boolean(text: &str) -> Option<bool> {
    let t = text.trim().to_ascii_lowercase();
    match t.as_str() {
        "true" | "yes" => Some(true),
        "false" | "no" => Some(false),
        _ => t.parse::<i64>().ok().map(|n| n != 0),
    }
}

/// The defaults in effect in a graph or subgraph (DOT-2).
#[derive(Debug, Clone, Default)]
struct Scope {
    node: Vec<Attr>,
    edge: Vec<Attr>,
    /// Graph attributes set here and in the enclosing scopes, which new clusters start with.
    graph: Vec<Attr>,
    /// The innermost cluster, whose members the nodes mentioned here become.
    cluster: Option<usize>,
    /// Whether this scope is the root graph or a cluster, whose graph attributes are drawn.
    drawn: bool,
    /// This subgraph's own `rank`, which applies to every node mentioned in it.
    rank: Option<Attr>,
}

struct Cluster {
    /// The subgraph's name as written, which `\G` in its label is; `id` may be renamed apart
    /// from a node's.
    name: String,
    id: String,
    parent: Option<usize>,
    attrs: Vec<Attr>,
    range: TextRange,
}

/// A port written on an edge end: `a:x` or `a:port:x`, read once the node's record fields
/// are known.
#[derive(Clone)]
struct Port {
    parts: Vec<String>,
    range: TextRange,
}

struct PendingEdge {
    from: usize,
    to: usize,
    /// The ports written on the tail and head (`a:n -> b:p:s`).
    ports: [Option<Port>; 2],
    attrs: Vec<Attr>,
    /// Where the edge's own `[...]` attributes start in `attrs`, after the scope's defaults.
    own: usize,
    range: TextRange,
}

/// Limits apply to pending edges before strict graphs merge duplicates.
const MAX_EDGES: usize = 100_000;
const MAX_EDGE_COPY_BYTES: usize = 64 * 1024 * 1024;

/// Heap bytes replicated with one pending edge, including vector elements and string payloads.
fn edge_copy_bytes(attrs: &[Attr], ports: [&Option<Port>; 2]) -> usize {
    let attrs = attrs.iter().fold(0usize, |total, attr| {
        total
            .saturating_add(std::mem::size_of::<Attr>())
            .saturating_add(attr.key.len())
            .saturating_add(attr.value.text.len())
    });
    ports.into_iter().flatten().fold(attrs, |total, port| {
        port.parts.iter().fold(
            total.saturating_add(std::mem::size_of::<Port>()),
            |n, part| {
                n.saturating_add(std::mem::size_of::<String>())
                    .saturating_add(part.len())
            },
        )
    })
}

/// Upper bound on intermediate edge-label expansions. Scan each attribute once per statement.
#[derive(Default)]
struct EdgeLabelExpansion {
    base: usize,
    graph: usize,
    tail: usize,
    head: usize,
    edge: usize,
}

impl EdgeLabelExpansion {
    fn new(attrs: &[Attr]) -> Self {
        let mut size = Self::default();
        let labels = ["label", "xlabel", "taillabel", "headlabel"];
        for key in labels.into_iter().chain(EDGE_LINKS.into_iter().flatten()) {
            let Some(attr) = get(attrs, key) else {
                continue;
            };
            if attr.value.html {
                size.base = size.base.saturating_add(html_bound(&attr.value.text));
                continue;
            }
            size.base = size.base.saturating_add(attr.value.text.len());
            let mut chars = attr.value.text.chars();
            while let Some(c) = chars.next() {
                if c != '\\' {
                    continue;
                }
                match chars.next() {
                    Some('G') => size.graph = size.graph.saturating_add(1),
                    Some('T') => size.tail = size.tail.saturating_add(1),
                    Some('H') => size.head = size.head.saturating_add(1),
                    Some('E') => size.edge = size.edge.saturating_add(1),
                    _ => {}
                }
            }
        }
        size
    }

    fn bytes(&self, graph: usize, tail: usize, head: usize) -> usize {
        self.base
            .saturating_add(self.graph.saturating_mul(graph))
            .saturating_add(self.tail.saturating_mul(tail))
            .saturating_add(self.head.saturating_mul(head))
            .saturating_add(
                self.edge
                    .saturating_mul(tail.saturating_add(head).saturating_add(2)),
            )
    }
}

/// The graph's, nodes', and clusters' labels once their names are put in, together.
const MAX_LABEL_BYTES: usize = 64 * 1024 * 1024;

/// An upper bound on a node, cluster, or graph label's size once `\N` is put in as a name of
/// `node` bytes and `\G` as one of `graph` bytes. Other escapes and entities do not lengthen
/// it, and an HTML label is counted as [`html_bound`].
fn label_bound(v: &Value, graph: usize, node: usize) -> usize {
    let len = v.text.len();
    if v.html {
        return html_bound(&v.text);
    }
    let (mut n, mut g) = (0usize, 0usize);
    for pair in v.text.as_bytes().windows(2) {
        match pair {
            [b'\\', b'N'] => n += 1,
            [b'\\', b'G'] => g += 1,
            _ => {}
        }
    }
    len.saturating_add(n.saturating_mul(node))
        .saturating_add(g.saturating_mul(graph))
}

/// The nodes a named subgraph has over all its bodies, in order.
#[derive(Default)]
struct Members {
    order: Vec<usize>,
    set: HashSet<usize>,
}

/// The nodes of a `rank` group: listed, or the first `len` of a named subgraph's, so a
/// subgraph reopened many times holds one group.
enum RankNodes {
    Nodes(Vec<usize>),
    Named(String, usize),
}

/// An edge operand: the nodes written in it, and the named subgraph whose nodes it stands for.
struct Operand {
    nodes: Vec<usize>,
    named: Option<String>,
    port: Option<Port>,
    range: TextRange,
}

/// The count that fits, and whether each budget independently limits this product.
fn edge_allowance(pairs: usize, used: usize, bytes: usize, cost: usize) -> (usize, bool, bool) {
    let available_edges = MAX_EDGES.saturating_sub(used);
    let available_bytes = MAX_EDGE_COPY_BYTES.saturating_sub(bytes);
    let by_bytes = available_bytes.checked_div(cost).unwrap_or(usize::MAX);
    let keep = pairs.min(available_edges).min(by_bytes);
    (
        keep,
        keep < pairs && available_edges <= by_bytes,
        keep < pairs && by_bytes <= available_edges,
    )
}

#[derive(Default)]
struct Lowerer {
    diagnostics: Vec<Diagnostic>,
    directed: bool,
    strict: bool,
    name: String,
    root_attrs: Vec<Attr>,
    ids: Vec<String>,
    node_index: HashMap<String, usize>,
    node_attrs: Vec<Vec<Attr>>,
    node_cluster: Vec<Option<usize>>,
    mentions: Vec<Vec<TextRange>>,
    /// Each node's port names and the record field or table row of each (`Edge::rows`), once it
    /// is lowered.
    record_ports: Vec<HashMap<String, usize>>,
    /// The nodes whose ports are rows of an HTML table.
    tables: HashSet<usize>,
    edges: Vec<PendingEdge>,
    edge_copy_bytes: usize,
    edge_limit_reached: bool,
    clusters: Vec<Cluster>,
    cluster_index: HashMap<String, usize>,
    /// The nodes of each named subgraph over all its bodies.
    subgraph_nodes: HashMap<String, Members>,
    /// Nodes of each subgraph with a `rank`, its end (none for `same`), and the range of its
    /// `rank`.
    rank_groups: Vec<(Option<RankEnd>, RankNodes, TextRange)>,
    /// The group in `rank_groups` of each named subgraph and rank end.
    named_ranks: HashMap<(String, Option<RankEnd>), usize>,
    /// Bytes of expanded labels so far, against `MAX_LABEL_BYTES`.
    label_bytes: usize,
    label_limit_reached: bool,
    /// The root graph's `compound`, which lets `lhead` and `ltail` end edges at clusters.
    compound: bool,
    /// Whether `rankdir` is LR or RL, where a table's ports are drawn.
    horizontal: bool,
    /// Names already warned about, so each is reported once per file.
    warned: HashSet<String>,
    /// The source text, to find each formula in as written.
    src: String,
    /// The `label` attributes (by range) whose formulas are queued, so a default that applies to
    /// many nodes is checked once.
    checked: HashSet<TextRange>,
    /// Each queued label's lines, with the attribute they are written in.
    formulas: Vec<(Vec<String>, TextRange)>,
    /// The nodes' `xlabel`s.
    notes: Vec<Note>,
}

/// A DOT label: `$$...$$` is a formula, set as written (a sirene extension, LEMB-1).
fn label_of(text: impl Into<String>) -> Label {
    Label {
        text: text.into(),
        markdown: false,
        delim: Delim::DollarRaw,
        ..Label::default()
    }
}

/// An HTML label: its text, with its runs when some have a style. One with a formula is drawn
/// without its styles.
fn html_label(lines: Vec<Vec<Span>>) -> Label {
    let mut label = label_of(text_of(&lines));
    if has_style(&lines) && !label.has_formula() {
        label.rich = lines;
    }
    label
}

/// Whether some run is more than text.
fn has_style(lines: &[Vec<Span>]) -> bool {
    (lines.iter().flatten()).any(|s| !s.same_style(&Span::default()))
}

fn text_of(lines: &[Vec<Span>]) -> String {
    let lines: Vec<String> = (lines.iter())
        .map(|l| l.iter().map(|s| s.text.as_str()).collect())
        .collect();
    lines.join("\n")
}

fn tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.children_with_tokens().filter_map(|e| e.into_token())
}

fn keyword(node: &SyntaxNode) -> Option<String> {
    tokens(node)
        .find(|t| t.kind() == DOT_KW)
        .map(|t| t.text().to_ascii_lowercase())
}

fn ids(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
    node.children().filter(|n| n.kind() == DOT_ID)
}

/// The text of a quoted string: without its quotes, `\"` as `"`, and a backslash before a
/// line break joining the lines. Other escapes stay for the label (DOT-2).
fn unquote(s: &str) -> String {
    let inner = s.strip_prefix('"').unwrap_or(s);
    // An unclosed string runs to the end of the source, which may end in an escaped quote.
    let inner = match parser::string_len(s) {
        Some(n) if n == s.len() => inner.strip_suffix('"').unwrap_or(inner),
        _ => inner,
    };
    // One left-to-right scan, so an escaped backslash before a line break is not a join.
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.peek().copied() {
                Some('\\') => {
                    chars.next();
                    out.push_str("\\\\");
                }
                Some('"') => {
                    chars.next();
                    out.push('"');
                }
                Some('\n') => {
                    chars.next();
                }
                Some('\r') => {
                    let mut ahead = chars.clone();
                    ahead.next();
                    if ahead.peek() == Some(&'\n') {
                        chars.next();
                        chars.next();
                    } else {
                        out.push('\\');
                    }
                }
                _ => out.push('\\'),
            },
            // A raw CRLF in a string is one line break.
            '\r' if chars.peek() == Some(&'\n') => {}
            c => out.push(c),
        }
    }
    out
}

/// The text of a `DOT_ID`: a name, numeral, or the unquoted string.
pub(crate) fn id_text(id: &SyntaxNode) -> String {
    text_and_html(id).0
}

fn value(id: &SyntaxNode) -> Value {
    let (text, html) = text_and_html(id);
    Value {
        text: text.into(),
        html,
    }
}

fn text_and_html(id: &SyntaxNode) -> (String, bool) {
    let mut text = String::new();
    let mut html = false;
    for t in tokens(id) {
        match t.kind() {
            STRING => text.push_str(&unquote(t.text())),
            HTML_STRING => {
                html = true;
                let s = t.text();
                let inner = s.strip_prefix('<').unwrap_or(s);
                // An unclosed HTML string keeps its last character.
                let inner = match parser::html_len(s) {
                    Some(n) if n == s.len() => inner.strip_suffix('>').unwrap_or(inner),
                    _ => inner,
                };
                text.push_str(inner);
            }
            IDENT | NUMBER => text.push_str(t.text()),
            _ => {}
        }
    }
    (text, html)
}

/// A label's escapes: `\n`, `\l`, and `\r` break lines, `\N` is the node's name, `\G` the
/// graph's, `\E` the edge's, `\T` and `\H` its tail and head, and `\x` is `x`. A name's own
/// escapes are read too, as Graphviz does: the node `"a\nb"` is labeled on two lines. HTML
/// entities are decoded after the names are put in and before the line breaks are read.
///
/// A `$$...$$` formula (a sirene extension, LEMB-1) is kept as written: no escape in it is read,
/// so `\frac` and `\neq` are TeX, not a break or a dropped backslash.
fn escape(text: &str, names: &Names) -> String {
    escape_lines(text, names).0
}

/// [`escape`], and how each line is aligned: `\l` ends a line on the left, `\r` one on the right,
/// and `\n`, a line break, or the end of the label a centered one.
fn escape_lines(text: &str, names: &Names) -> (String, Vec<Align>) {
    let mut align = Vec::new();
    let mut out = if has_formula(text) {
        let mut out = String::new();
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                out.push('\n');
                align.push(Align::Center);
            }
            let mut from = 0;
            for r in Delim::DollarRaw.ranges(line) {
                out.push_str(&escape_text(&line[from..r.start], names, &mut align));
                out.push_str(&line[r.clone()]);
                from = r.end;
            }
            out.push_str(&escape_text(&line[from..], names, &mut align));
        }
        out
    } else {
        escape_text(text, names, &mut align)
    };
    // A final `\l` or `\n` ends the last line rather than starting another.
    if out.ends_with('\n') {
        out.pop();
    }
    (out, align)
}

/// Whether `text` has a `$$...$$` formula.
fn has_formula(text: &str) -> bool {
    text.split('\n')
        .any(|l| !Delim::DollarRaw.ranges(l).is_empty())
}

/// [`escape_lines`] for text outside a formula, without its last-line rule: pushes how the line
/// before each line break is aligned to `align`.
fn escape_text(text: &str, names: &Names, align: &mut Vec<Align>) -> String {
    let mut named = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            named.push(c);
            continue;
        }
        match chars.next() {
            Some('N') => named.push_str(names.node),
            Some('G') => named.push_str(names.graph),
            Some('E') => named.push_str(&names.edge()),
            Some('T') => named.push_str(names.tail),
            Some('H') => named.push_str(names.head),
            Some(c) => {
                named.push('\\');
                named.push(c);
            }
            None => named.push('\\'),
        }
    }
    let named = decode_html_entities(&named);
    let mut out = String::new();
    let mut chars = named.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            if c == '\n' {
                align.push(Align::Center);
            }
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(e @ ('n' | 'l' | 'r')) => {
                align.push(match e {
                    'l' => Align::Left,
                    'r' => Align::Right,
                    _ => Align::Center,
                });
                out.push('\n');
            }
            Some(c) => out.push(c),
            None => out.push('\\'),
        }
    }
    out
}

/// The names a label's escapes refer to.
struct Names<'a> {
    graph: &'a str,
    node: &'a str,
    tail: &'a str,
    head: &'a str,
    directed: bool,
}

impl Names<'_> {
    fn edge(&self) -> String {
        let op = if self.directed { "->" } else { "--" };
        format!("{}{op}{}", self.tail, self.head)
    }
}

/// An HTML label's text ([`html_runs`]).
fn html_text(s: &str) -> String {
    text_of(&html_runs(s))
}

/// Graphviz's default text size, in points, which a `POINT-SIZE` is relative to.
const POINTS: f32 = 14.0;

/// The lines of an HTML label as runs of text in the styles of `<B>`, `<I>`, `<U>`, `<S>`, and
/// `<FONT>` (`COLOR` and `POINT-SIZE`): other tags are dropped, a line per `<br/>` and per table
/// row with a space between its cells, and the common entities decoded. Line breaks in the source
/// are not text, as in Graphviz. No lines without text.
fn html_runs(s: &str) -> Vec<Vec<Span>> {
    fn push(line: &mut Vec<Span>, text: &str, style: &Span) {
        match line.last_mut() {
            Some(s) if s.same_style(style) => s.text.push_str(text),
            _ => line.push(style.like(text)),
        }
    }
    let mut lines: Vec<Vec<Span>> = Vec::new();
    let mut line: Vec<Span> = Vec::new();
    // The style of the text here, and the style outside each style tag still open.
    let mut style = Span::default();
    let mut open: Vec<(String, Span)> = Vec::new();
    let mut rest = s;
    loop {
        let i = rest.find('<').unwrap_or(rest.len());
        let text: String = rest[..i].chars().filter(|c| !c.is_control()).collect();
        if !text.is_empty() {
            push(&mut line, &text, &style);
        }
        if i == rest.len() {
            break;
        }
        let (tag, after) = match rest[i..].find('>') {
            Some(j) => (&rest[i + 1..i + j], i + j + 1),
            None => (&rest[i + 1..], rest.len()),
        };
        rest = &rest[after..];
        let tag = tag.trim();
        let whole = tag.trim_end_matches('/');
        let name = whole.split_whitespace().next().unwrap_or("");
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "br" => lines.push(std::mem::take(&mut line)),
            // Nested tables end several rows at once.
            "/tr" if lines.is_empty() || line.iter().any(|s| s.text.contains(|c| c != ' ')) => {
                lines.push(std::mem::take(&mut line));
            }
            "/td" => push(&mut line, " ", &style),
            "b" | "i" | "u" | "s" | "font" if whole.len() == tag.len() => {
                let outer = style.clone();
                match name.as_str() {
                    "b" => style.bold = true,
                    "i" => style.italic = true,
                    "u" => style.underline = true,
                    "s" => style.strike = true,
                    _ => {
                        let given = tag_attr(tag, "color").and_then(|c| color(&c));
                        style.color = given.or(style.color);
                        let points = tag_attr(tag, "point-size").and_then(|p| p.parse().ok());
                        if let Some(p) = points.filter(|p: &f32| p.is_finite() && *p > 0.0) {
                            let default = Theme::LIGHT.font_size;
                            let size = (p * default / POINTS).round().clamp(1.0, 200.0);
                            style.size = (size != default).then_some(size as u32);
                        }
                    }
                }
                open.push((name, outer));
            }
            // A closing tag that closes nothing is dropped.
            closing => {
                if let Some(name) = closing.strip_prefix('/')
                    && let Some((_, outer)) = open.pop_if(|(n, _)| n == name)
                {
                    style = outer;
                }
            }
        }
    }
    lines.push(line);
    // Source indentation is not text, but `&nbsp;` padding is.
    for line in &mut lines {
        trim(line);
    }
    let first = (lines.iter().position(|l| !l.is_empty())).unwrap_or(lines.len());
    lines.drain(..first);
    lines.truncate((lines.iter().rposition(|l| !l.is_empty())).map_or(0, |i| i + 1));
    // An entity may be a line break.
    let mut out = Vec::new();
    for line in lines {
        let mut decoded = Vec::new();
        for s in line {
            for (k, part) in decode_html_entities(&s.text).split('\n').enumerate() {
                if k > 0 {
                    out.push(std::mem::take(&mut decoded));
                }
                decoded.push(s.like(part));
            }
        }
        decoded.shrink_to_fit();
        out.push(decoded);
    }
    out
}

/// About the most memory the text of an HTML label takes, for the label budgets: its source, and
/// with styles a run for each tag and for each entity that may be a line break.
fn html_bound(s: &str) -> usize {
    if !["b", "i", "u", "s", "font"].iter().any(|t| has_tag(s, t)) {
        return s.len();
    }
    let runs = s.matches('<').count() + s.matches("&#").count() + 1;
    (runs.saturating_mul(std::mem::size_of::<Span>())).saturating_add(s.len())
}

/// Drops the ASCII white space at the ends of a line.
fn trim(line: &mut Vec<Span>) {
    let blank = |c: char| c.is_ascii_whitespace();
    let first = line.iter().position(|s| s.text.contains(|c| !blank(c)));
    let last = line.iter().rposition(|s| s.text.contains(|c| !blank(c)));
    let (Some(first), Some(last)) = (first, last) else {
        line.clear();
        return;
    };
    line.truncate(last + 1);
    line.drain(..first);
    let end = line.len() - 1;
    line[0].text = line[0].text.trim_start_matches(blank).to_owned();
    line[end].text = line[end].text.trim_end_matches(blank).to_owned();
}

/// Lines of runs one after another on one line, a space between two.
fn one_line(lines: Vec<Vec<Span>>) -> Vec<Span> {
    let mut out = Vec::new();
    for (k, line) in lines.into_iter().enumerate() {
        if k > 0 {
            out.push(Span::plain(" "));
        }
        out.extend(line);
    }
    out
}

/// Whether the HTML label `s` has a `<name>` tag.
fn has_tag(s: &str, name: &str) -> bool {
    s.match_indices('<').any(|(i, _)| {
        let tag = &s[i + 1..];
        tag.get(..name.len())
            .is_some_and(|t| t.eq_ignore_ascii_case(name))
            && !tag[name.len()..].starts_with(|c: char| c.is_ascii_alphanumeric())
    })
}

/// A cell of an HTML table: its lines and its `PORT`.
type Cell = (Vec<Vec<Span>>, Option<String>);

/// The value of attribute `key` in a tag's text (`td port="p"`), in any case.
fn tag_attr(tag: &str, key: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(k) = lower[from..].find(key) {
        let at = from + k;
        from = at + key.len();
        let before = lower[..at].chars().next_back();
        if before.is_some_and(|c| !c.is_whitespace()) {
            continue;
        }
        let rest = tag[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let value = match rest.chars().next() {
            Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or(""),
            _ => rest.split(char::is_whitespace).next().unwrap_or(""),
        };
        return Some(value.trim_end_matches('/').to_owned());
    }
    None
}

/// The outermost table of an HTML label as sections of rows of cells: each `<TR>` a row,
/// each `<TD>` a cell whose content is drawn as text (a nested table too), and `<HR/>` between
/// rows a new section (DOT-3). `None` when the label is not one table with all its text in cells.
fn html_table(s: &str) -> Option<Vec<Vec<Vec<Cell>>>> {
    let mut sections: Vec<Vec<Vec<Cell>>> = vec![Vec::new()];
    let mut outside = String::new();
    let mut depth = 0usize;
    let mut tables = 0;
    let mut cell: Option<(usize, Option<String>)> = None;
    let mut at = 0;
    while let Some(i) = s[at..].find('<') {
        let start = at + i;
        if cell.is_none() {
            outside.push_str(&s[at..start]);
        }
        let j = s[start..].find('>')?;
        let (tag, end) = (&s[start + 1..start + j], start + j + 1);
        let name = tag
            .trim()
            .trim_end_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match name.as_str() {
            "table" => {
                depth += 1;
                if depth == 1 {
                    tables += 1;
                }
            }
            "/table" => depth = depth.checked_sub(1)?,
            "tr" if depth == 1 => sections.last_mut()?.push(Vec::new()),
            "hr" if depth == 1 => sections.push(Vec::new()),
            "td" if depth == 1 => cell = Some((end, tag_attr(tag, "port"))),
            "/td" if depth == 1 => {
                if let Some((from, port)) = cell.take() {
                    let text = html_runs(&s[from..start]);
                    let row = sections.last_mut()?;
                    if row.is_empty() {
                        row.push(Vec::new());
                    }
                    row.last_mut()?.push((text, port.filter(|p| !p.is_empty())));
                }
            }
            _ => {}
        }
        at = end;
    }
    outside.push_str(&s[at..]);
    sections.retain_mut(|rows| {
        rows.retain(|r| !r.is_empty());
        !rows.is_empty()
    });
    let text = html_text(&outside);
    (tables == 1 && depth == 0 && text.is_empty() && !sections.is_empty()).then_some(sections)
}

/// A field of a record label: text and its `<port>` name, or a group of fields in braces
/// (DOT-3).
#[derive(Debug, Clone, PartialEq)]
enum Field {
    Text(String, Option<String>),
    Group(Vec<Field>),
}

/// How deep a record label's groups nest; a brace past that is text.
const MAX_RECORD_DEPTH: usize = 16;

/// The fields of a record label: `|` separates them, braces group them, and a `<port>` names
/// one. `\{`, `\}`, `\|`, `\<`, `\>`, and `\ ` are literal.
fn record_fields(s: &str) -> Vec<Field> {
    fn group(chars: &mut std::str::Chars, depth: usize) -> Vec<Field> {
        let mut fields = Vec::new();
        let mut text = String::new();
        let mut port: Option<String> = None;
        let mut nested: Option<Vec<Field>> = None;
        let push = |fields: &mut Vec<Field>,
                    text: &mut String,
                    port: &mut Option<String>,
                    nested: &mut Option<Vec<Field>>| {
            match nested.take() {
                Some(g) => fields.push(Field::Group(g)),
                None => fields.push(Field::Text(
                    std::mem::take(text).trim().to_owned(),
                    port.take(),
                )),
            }
            text.clear();
            port.take();
        };
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some(e @ ('{' | '}' | '|' | '<' | '>' | ' ')) => text.push(e),
                    Some(e) => {
                        text.push('\\');
                        text.push(e);
                    }
                    None => {}
                },
                '{' if depth < MAX_RECORD_DEPTH => nested = Some(group(chars, depth + 1)),
                '}' if depth > 0 => break,
                '|' => push(&mut fields, &mut text, &mut port, &mut nested),
                '<' => {
                    let mut name = String::new();
                    for p in chars.by_ref() {
                        if p == '>' {
                            break;
                        }
                        name.push(p);
                    }
                    let name = name.trim();
                    if !name.is_empty() {
                        port = Some(name.to_owned());
                    }
                }
                _ => text.push(c),
            }
        }
        push(&mut fields, &mut text, &mut port, &mut nested);
        fields
    }
    group(&mut s.chars(), 0)
}

/// Where the text of a record label's first field is in the label, without the space around it.
pub(crate) fn first_field(s: &str) -> std::ops::Range<usize> {
    let mut at = 0;
    let mut depth = 0;
    loop {
        at += s[at..].len() - s[at..].trim_start().len();
        let rest = &s[at..];
        if rest.starts_with('{') && depth < MAX_RECORD_DEPTH {
            depth += 1;
            at += 1;
        } else if rest.starts_with('<') {
            at += rest.find('>').map_or(rest.len(), |i| i + 1);
        } else {
            break;
        }
    }
    let mut end = s.len();
    let mut chars = s[at..].char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '|' | '<' | '{' => {
                end = at + i;
                break;
            }
            '}' if depth > 0 => {
                end = at + i;
                break;
            }
            _ => {}
        }
    }
    at..at + s[at..end].trim_end().len()
}

/// The fields as a record node draws them, their escapes read; `ports` names each text field a
/// port names, counted by `count`.
fn drawn_fields(
    fields: &[Field],
    names: &Names,
    ports: &mut HashMap<String, usize>,
    count: &mut usize,
) -> Vec<RecordField> {
    fields
        .iter()
        .map(|f| match f {
            Field::Text(t, port) => {
                if let Some(p) = port {
                    ports.entry(p.clone()).or_insert(*count);
                }
                *count += 1;
                let (text, align) = escape_lines(t, names);
                RecordField::Text {
                    label: label_of(text),
                    align,
                }
            }
            Field::Group(g) => RecordField::Group(drawn_fields(g, names, ports, count)),
        })
        .collect()
}

/// The texts in a field and their port names, in order.
#[cfg(test)]
fn leaves(field: &Field, out: &mut Vec<(String, Option<String>)>) {
    match field {
        Field::Text(t, port) => out.push((t.clone(), port.clone())),
        Field::Group(g) => g.iter().for_each(|f| leaves(f, out)),
    }
}

/// A Graphviz color: an X11 name, `#rrggbb`, `#rrggbbaa`, an `H,S,V` triple of fractions, or
/// the first color of a list such as `red:blue` (DOT-3).
pub(crate) fn color(value: &str) -> Option<Color> {
    let first = value.split(':').next().unwrap_or("");
    let first = first.split(';').next().unwrap_or("").trim();
    let v = first.to_ascii_lowercase();
    // SVG's `green`, `gray`, `maroon`, and `purple` are not X11's.
    if let Some(name) = v.strip_prefix("/svg/") {
        return parse_color(name).filter(|_| name.bytes().all(|b| b.is_ascii_lowercase()));
    }
    let v = match v.strip_prefix('/') {
        Some(scheme) => {
            let (scheme, name) = scheme.split_once('/')?;
            if !matches!(scheme, "" | "x11") {
                return None;
            }
            name.to_owned()
        }
        None => v,
    };
    if v.starts_with('#') {
        return parse_color(&v);
    }
    let hsv: Vec<f32> = v
        .split([',', ' '])
        .filter(|s| !s.is_empty())
        .map_while(|s| s.parse().ok())
        .collect();
    if let [h, s, b] = hsv[..] {
        return Some(hsv_color(h, s, b));
    }
    if let Ok(i) = X11.binary_search_by(|(n, _)| (*n).cmp(v.as_str())) {
        return Some(Color::rgb(X11[i].1));
    }
    parse_color(&v).filter(|_| !v.starts_with("rgb"))
}

fn hsv_color(h: f32, s: f32, v: f32) -> Color {
    let (h, s, v) = (
        h.clamp(0.0, 1.0) * 6.0,
        s.clamp(0.0, 1.0),
        v.clamp(0.0, 1.0),
    );
    let i = h.floor().min(5.0);
    let f = h - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i as u8 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let c = |x: f32| (x * 255.0).round() as u8;
    Color {
        r: c(r),
        g: c(g),
        b: c(b),
        a: 255,
    }
}

pub(crate) fn hex(c: Color) -> String {
    if c.a == 255 {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a)
    }
}

fn style(property: &str, value: impl Into<String>) -> Style {
    Style {
        property: property.into(),
        value: value.into(),
    }
}

/// A node shape, or `None` for one sirene does not draw (DOT-3).
pub(crate) fn shape(name: &str) -> Option<Shape> {
    Some(match name {
        "box" | "rect" | "rectangle" | "square" | "msquare" | "record" => Shape::Rect,
        "mrecord" => Shape::Rounded,
        "ellipse" | "oval" | "egg" => Shape::Ellipse,
        "circle" | "mcircle" => Shape::Circle,
        "doublecircle" => Shape::DoubleCircle,
        "point" => Shape::FilledCircle,
        "diamond" | "mdiamond" => Shape::Diamond,
        "plaintext" | "plain" | "none" | "underline" => Shape::Text,
        "cylinder" => Shape::Cylinder,
        "hexagon" | "octagon" | "doubleoctagon" | "tripleoctagon" | "septagon" | "pentagon" => {
            Shape::Hexagon
        }
        "parallelogram" => Shape::LeanRight,
        "trapezium" | "trapezoid" | "house" => Shape::TrapezoidBottom,
        "invtrapezium" | "invtrapezoid" | "invhouse" => Shape::TrapezoidTop,
        "triangle" => Shape::Triangle,
        "invtriangle" => Shape::FlippedTriangle,
        "note" => Shape::Note,
        "tab" | "folder" => Shape::Folder,
        "box3d" => Shape::StackedRect,
        "component" => Shape::LinedRect,
        "cds" => Shape::Flag,
        "star" => Shape::Bang,
        "polygon" => Shape::Rect,
        _ => return None,
    })
}

/// The shape of a `polygon` with a `sides` attribute.
fn polygon(sides: &str) -> Shape {
    match sides.trim().parse::<u32>() {
        Ok(0..=2) => Shape::Ellipse,
        Ok(3) => Shape::Triangle,
        Ok(5..) => Shape::Hexagon,
        _ => Shape::Rect,
    }
}

/// The most outlines drawn around a node.
const MAX_PERIPHERIES: u32 = 8;

/// How many outlines `peripheries` asks for.
fn peripheries(attrs: &[Attr]) -> Option<u32> {
    get_text(attrs, "peripheries")?.trim().parse().ok()
}

/// The line width of `penwidth`, else of the older `style="setlinewidth(N)"`.
fn pen_width(attrs: &[Attr]) -> Option<f32> {
    let number = |s: &str| {
        let n = s.trim().parse::<f32>().ok()?;
        (n.is_finite() && n >= 0.0).then_some(n)
    };
    get_text(attrs, "penwidth").and_then(number).or_else(|| {
        get_text(attrs, "style")?.split(',').rev().find_map(|w| {
            let arg = w.trim().strip_prefix("setlinewidth(")?.strip_suffix(')')?;
            number(arg)
        })
    })
}

/// The marker an arrow name draws, `Some(None)` for `none`, or `None` for an unknown name.
/// A name may stack several shapes (`invdot`); the first is drawn.
pub(crate) fn arrow(name: &str) -> Option<Option<Arrow>> {
    let name = match name {
        "empty" => "onormal",
        "invempty" => "oinv",
        "ediamond" => "odiamond",
        "open" => "vee",
        "halfopen" => "lvee",
        n => n,
    };
    // Modifiers: `o` for an open shape, then `l` or `r` for half of one.
    let mut s = name;
    let open = s.starts_with('o');
    if open {
        s = &s[1..];
    }
    if s.starts_with(['l', 'r']) {
        s = &s[1..];
    }
    const SHAPES: &[&str] = &[
        "normal", "inv", "vee", "curve", "icurve", "diamond", "dot", "box", "tee", "crow", "none",
    ];
    let first = SHAPES.iter().find(|sh| s.starts_with(**sh))?;
    Some(match *first {
        "none" => None,
        "normal" if open => Some(Arrow::Triangle),
        "inv" if open => Some(Arrow::HollowInverted),
        "inv" => Some(Arrow::Inverted),
        "normal" | "vee" | "curve" | "icurve" => Some(Arrow::Point),
        "diamond" if open => Some(Arrow::HollowDiamond),
        "diamond" => Some(Arrow::Diamond),
        "dot" if open => Some(Arrow::HollowCircle),
        "dot" => Some(Arrow::Circle),
        "box" if open => Some(Arrow::HollowSquare),
        "box" => Some(Arrow::Square),
        "tee" => Some(Arrow::Tee),
        "crow" if open => Some(Arrow::ZeroMany),
        "crow" => Some(Arrow::OneMany),
        _ => return None,
    })
}

impl Lowerer {
    fn warning(&mut self, range: TextRange, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::warning(range, message));
    }

    /// Queues the formulas of a label's `lines`, written in the attribute at `at`, to be checked
    /// when the graph is lowered. An attribute is queued once.
    fn queue_formulas<'a>(&mut self, lines: impl IntoIterator<Item = &'a str>, at: TextRange) {
        if self.checked.contains(&at) {
            return;
        }
        let lines: Vec<String> = lines
            .into_iter()
            .flat_map(|t| t.split('\n'))
            .map(crate::flowchart::clean)
            .collect();
        if lines.iter().any(|l| formula::has(l, Delim::DollarRaw)) && self.checked.insert(at) {
            self.formulas.push((lines, at));
        }
    }

    /// A diagnostic for each queued formula that does not typeset (and without the `math` feature,
    /// for each formula), on its body as written.
    fn check_formulas(&mut self) {
        let mut used = HashSet::new();
        for (lines, at) in std::mem::take(&mut self.formulas) {
            let found =
                formula::errors_among(&self.src, lines, &[at], &mut used, at, Delim::DollarRaw);
            self.diagnostics.extend(found);
        }
    }

    /// Warns once per file under `key`.
    fn warn_once(&mut self, key: &str, range: TextRange, message: impl Into<String>) {
        if self.warned.insert(key.to_owned()) {
            self.warning(range, message);
        }
    }

    fn graph(&mut self, g: &SyntaxNode) {
        for t in tokens(g).filter(|t| t.kind() == DOT_KW) {
            match t.text().to_ascii_lowercase().as_str() {
                "strict" => self.strict = true,
                "digraph" => self.directed = true,
                _ => {}
            }
        }
        if let Some(id) = ids(g).next() {
            self.name = id_text(&id);
        }
        let mut scope = Scope {
            drawn: true,
            ..Scope::default()
        };
        self.stmts(g, &mut scope);
    }

    /// The attributes in a statement's `[...]` lists, each checked against what `target`
    /// draws.
    fn attr_lists(&mut self, stmt: &SyntaxNode, target: Target) -> Vec<Attr> {
        let mut out = Vec::new();
        for list in stmt.children().filter(|n| n.kind() == DOT_ATTR_LIST) {
            for a in list.children().filter(|n| n.kind() == ATTR) {
                let mut it = ids(&a);
                let (Some(k), Some(v)) = (it.next(), it.next()) else {
                    continue;
                };
                let attr = Attr {
                    key: id_text(&k),
                    value: value(&v),
                    range: a.text_range(),
                };
                self.check(&attr, target);
                out.push(attr);
            }
        }
        out
    }

    /// Warns, once per name, about an attribute `target` does not draw (DOT-3, DOT-4).
    fn check(&mut self, attr: &Attr, target: Target) {
        let known = match target {
            Target::Graph => GRAPH_ATTRS,
            Target::Node => NODE_ATTRS,
            Target::Edge => EDGE_ATTRS,
        };
        if known.contains(&attr.key.as_str()) {
            if attr.value.html && attr.key.ends_with("label") {
                let html = &attr.value.text;
                if has_tag(html, "img") {
                    self.warn_once(
                        "<img>",
                        attr.range,
                        "the images in HTML labels are not drawn",
                    );
                }
                // A node's table label is drawn as compartments.
                let node = target == Target::Node && attr.key == "label";
                if has_tag(html, "table") && !(node && html_table(html).is_some()) {
                    self.warn_once(
                        "<table>",
                        attr.range,
                        "a table is drawn as its text, unless it is all of a node's `label` and has \
                         its text in cells",
                    );
                }
            }
            return;
        }
        if is_quiet(&attr.key) {
            return;
        }
        let what = match target {
            Target::Graph => "graph",
            Target::Node => "node",
            Target::Edge => "edge",
        };
        let key = attr.key.clone();
        self.warn_once(
            &format!("{what}:{key}"),
            attr.range,
            format!("the {what} attribute `{key}` is not supported; ignored"),
        );
    }

    /// The statements in a graph or subgraph body. Returns the nodes they mention.
    fn stmts(&mut self, body: &SyntaxNode, scope: &mut Scope) -> Vec<usize> {
        let mut mentioned = Vec::new();
        for stmt in body.children() {
            match stmt.kind() {
                DOT_ASSIGN => {
                    let mut it = ids(&stmt);
                    if let (Some(k), Some(v)) = (it.next(), it.next()) {
                        let attr = Attr {
                            key: id_text(&k),
                            value: value(&v),
                            range: stmt.text_range(),
                        };
                        self.graph_attr(attr, scope);
                    }
                }
                DOT_ATTR_STMT => match keyword(&stmt).as_deref() {
                    Some("node") => {
                        for attr in self.attr_lists(&stmt, Target::Node) {
                            set_default(&mut scope.node, attr, Target::Node);
                        }
                    }
                    Some("edge") => {
                        for attr in self.attr_lists(&stmt, Target::Edge) {
                            set_default(&mut scope.edge, attr, Target::Edge);
                        }
                    }
                    _ => {
                        for attr in self.attr_lists_unchecked(&stmt) {
                            self.graph_attr(attr, scope);
                        }
                    }
                },
                DOT_NODE_STMT => {
                    let Some(n) = stmt.children().find(|n| n.kind() == NODE) else {
                        continue;
                    };
                    // A port on a node statement means nothing; Graphviz ignores it too.
                    let (i, _) = self.node_ref(&n, scope);
                    let attrs = self.attr_lists(&stmt, Target::Node);
                    self.node_attrs[i].extend(attrs);
                    mentioned.push(i);
                }
                DOT_EDGE_STMT => mentioned.extend(self.edge_stmt(&stmt, scope)),
                SUBGRAPH => mentioned.extend(self.subgraph(&stmt, scope).0),
                _ => {}
            }
        }
        mentioned
    }

    fn attr_lists_unchecked(&mut self, stmt: &SyntaxNode) -> Vec<Attr> {
        stmt.children()
            .filter(|n| n.kind() == DOT_ATTR_LIST)
            .flat_map(|list| list.children().filter(|n| n.kind() == ATTR))
            .filter_map(|a| {
                let mut it = ids(&a);
                let (k, v) = (it.next()?, it.next()?);
                Some(Attr {
                    key: id_text(&k),
                    value: value(&v),
                    range: a.text_range(),
                })
            })
            .collect()
    }

    /// A graph attribute: the root graph's or a cluster's; a plain subgraph's draw nothing.
    /// Either way it is a default for the clusters created later in the scope, as in Graphviz.
    fn graph_attr(&mut self, attr: Attr, scope: &mut Scope) {
        if attr.key == "rank" {
            if scope.drawn && scope.cluster.is_none() {
                self.warn_once(
                    "graph:rank",
                    attr.range,
                    "`rank` applies to subgraphs; ignored on the graph",
                );
            } else {
                scope.rank = Some(attr);
            }
            return;
        }
        self.check(&attr, Target::Graph);
        set_default(&mut scope.graph, attr.clone(), Target::Graph);
        if !scope.drawn {
            return;
        }
        match scope.cluster {
            Some(c) => self.clusters[c].attrs.push(attr),
            None => self.root_attrs.push(attr),
        }
    }

    /// The node a `NODE` names, created with the scope's defaults if new, and the port
    /// written after it (`a:n`, `a:port:n`).
    fn node_ref(&mut self, n: &SyntaxNode, scope: &Scope) -> (usize, Option<Port>) {
        let mut it = ids(n);
        let Some(id) = it.next() else {
            return (self.node("", n.text_range(), scope), None);
        };
        let parts: Vec<String> = it.map(|p| id_text(&p)).collect();
        let port = (!parts.is_empty()).then(|| Port {
            parts,
            range: n.text_range(),
        });
        let name = id_text(&id);
        (self.node(&name, id.text_range(), scope), port)
    }

    /// The record field (or table row) and compass point of `port` on `node`: `x` is a record port of the
    /// node, else a compass point; `p:x` a record port and a compass point. An unknown
    /// record port is a warning and joins the node.
    fn port(&mut self, node: usize, port: &Port) -> (Option<usize>, Option<Compass>) {
        let range = port.range;
        let (name, compass) = match port.parts.as_slice() {
            [] => (None, None),
            [x] if !self.record_ports[node].contains_key(x) && is_compass(x) => (None, Some(x)),
            [x] => (Some(x), None),
            [p, x, ..] => (Some(p), Some(x)),
        };
        let row = name.and_then(|p| {
            let row = self.record_ports[node].get(p).copied();
            if row.is_none() {
                let id = self.ids[node].clone();
                self.warn_once(
                    &format!("port@{range:?}"),
                    range,
                    format!("`{id}` has no record port `{p}`; the edge joins the node"),
                );
            }
            row
        });
        let compass = compass.cloned().and_then(|x| self.compass(&x, range));
        (row, compass)
    }

    /// A compass point; an unknown one is a warning.
    fn compass(&mut self, x: &str, range: TextRange) -> Option<Compass> {
        if !is_compass(x) {
            self.warn_once(
                &format!("compass@{range:?}"),
                range,
                format!(
                    "unknown compass point `{x}`: expected n, ne, e, se, s, sw, w, nw, c, or _"
                ),
            );
        }
        Compass::parse(x)
    }

    fn node(&mut self, id: &str, range: TextRange, scope: &Scope) -> usize {
        let i = match self.node_index.get(id) {
            Some(&i) => {
                // The innermost cluster of those a node is mentioned in holds it.
                let inner = match self.node_cluster[i] {
                    None => true,
                    Some(held) => self.encloses(held, scope.cluster),
                };
                if inner {
                    self.node_cluster[i] = scope.cluster;
                }
                i
            }
            None => {
                let i = self.ids.len();
                self.ids.push(id.to_owned());
                self.node_index.insert(id.to_owned(), i);
                self.node_attrs.push(scope.node.clone());
                self.node_cluster.push(scope.cluster);
                self.mentions.push(Vec::new());
                self.record_ports.push(HashMap::new());
                i
            }
        };
        self.mentions[i].push(range);
        i
    }

    /// Whether the cluster `outer` holds the cluster `inner`, at any depth.
    fn encloses(&self, outer: usize, inner: Option<usize>) -> bool {
        let mut at = inner.and_then(|c| self.clusters[c].parent);
        while let Some(c) = at {
            if c == outer {
                return true;
            }
            at = self.clusters[c].parent;
        }
        false
    }

    /// `a -> b -> {c d} [attrs]`: an edge from every node of each operand to every node of
    /// the next. Returns the nodes mentioned: those written in it, and every node of an
    /// operand an edge is made from or to (a named subgraph's from its other bodies too).
    fn edge_stmt(&mut self, stmt: &SyntaxNode, scope: &mut Scope) -> Vec<usize> {
        let mut operands: Vec<Operand> = Vec::new();
        for n in stmt.children() {
            let range = n.text_range();
            let (nodes, named, port) = match n.kind() {
                NODE => {
                    let (i, port) = self.node_ref(&n, scope);
                    (vec![i], None, port)
                }
                SUBGRAPH => {
                    let (nodes, named) = self.subgraph(&n, scope);
                    (nodes, named, None)
                }
                // A subgraph nested too deep to read: no nodes, and no edge across it.
                ERROR => (Vec::new(), None, None),
                _ => continue,
            };
            operands.push(Operand {
                nodes,
                named,
                port,
                range,
            });
        }
        let own_attrs = self.attr_lists(stmt, Target::Edge);
        // Each operand's nodes over all its bodies, read only for a product that makes edges,
        // so reopening a large subgraph is not a copy of it.
        let mut full: Vec<Option<Vec<usize>>> = vec![None; operands.len()];
        if !self.edge_limit_reached {
            self.edge_products(&operands, &mut full, scope, own_attrs);
        }
        operands
            .into_iter()
            .zip(full)
            .flat_map(|(op, full)| full.unwrap_or(op.nodes))
            .collect()
    }

    /// The nodes an operand stands for: a named subgraph's over all its bodies.
    fn operand_nodes<'a>(&'a self, op: &'a Operand) -> &'a [usize] {
        op.named
            .as_ref()
            .and_then(|name| self.subgraph_nodes.get(name))
            .map_or(&op.nodes, |m| &m.order)
    }

    /// The pending edges of an edge statement's `operands`, filling in `full` for each
    /// operand of a product that is not empty.
    fn edge_products(
        &mut self,
        operands: &[Operand],
        full: &mut [Option<Vec<usize>>],
        scope: &Scope,
        own_attrs: Vec<Attr>,
    ) {
        let mut attrs = scope.edge.clone();
        let own = attrs.len();
        attrs.extend(own_attrs);
        let label_expansion = EdgeLabelExpansion::new(&attrs);
        for (k, pair) in operands.windows(2).enumerate() {
            let [a, b] = pair else {
                continue;
            };
            if self.edge_limit_reached {
                break;
            }
            if self.operand_nodes(a).is_empty() || self.operand_nodes(b).is_empty() {
                continue;
            }
            for (j, op) in [(k, a), (k + 1, b)] {
                if let Some(slot) = full.get_mut(j)
                    && slot.is_none()
                {
                    *slot = Some(self.operand_nodes(op).to_vec());
                }
            }
            let (Some(Some(from)), Some(Some(to))) = (full.get(k), full.get(k + 1)) else {
                continue;
            };
            let (tail, head) = (&a.port, &b.port);
            let range = a.range.cover(b.range);
            let base_cost = edge_copy_bytes(&attrs, [tail, head]);
            for &f in from {
                for &t in to {
                    // Lowering copies both endpoint IDs into every resulting edge, so count
                    // their actual lengths, which can vary within a product.
                    // Strict undirected duplicates retain the first edge's orientation, which
                    // may be the reverse of this occurrence.
                    let (mut tail_len, mut head_len) = (self.ids[f].len(), self.ids[t].len());
                    if self.strict && !self.directed {
                        tail_len = tail_len.max(head_len);
                        head_len = tail_len;
                    }
                    let cost = base_cost
                        .saturating_add(self.ids[f].len())
                        .saturating_add(self.ids[t].len())
                        .saturating_add(label_expansion.bytes(self.name.len(), tail_len, head_len));
                    let (keep, edge_cap, copy_cap) =
                        edge_allowance(1, self.edges.len(), self.edge_copy_bytes, cost);
                    if keep == 0 {
                        self.edge_limit_reached = true;
                        if edge_cap {
                            self.warning(range, format!("a DOT graph has at most {MAX_EDGES} pending edges; leaving out the rest"));
                        }
                        if copy_cap {
                            self.warning(range, "DOT edge copies and expanded labels exceed 64 MiB; leaving out the rest");
                        }
                        break;
                    }
                    self.edge_copy_bytes = self.edge_copy_bytes.saturating_add(cost);
                    self.edges.push(PendingEdge {
                        from: f,
                        to: t,
                        ports: [tail.clone(), head.clone()],
                        attrs: attrs.clone(),
                        own,
                        range,
                    });
                }
                if self.edge_limit_reached {
                    break;
                }
            }
        }
    }

    /// Whether the body of a subgraph sets `cluster=true`, which makes it a cluster whatever its
    /// name.
    fn says_cluster(&mut self, sub: &SyntaxNode) -> bool {
        let lists: Vec<Attr> = (sub.children())
            .filter(|n| n.kind() == DOT_ATTR_STMT && keyword(n).as_deref() == Some("graph"))
            .flat_map(|n| self.attr_lists_unchecked(&n))
            .collect();
        let assigned = (sub.children())
            .filter(|n| n.kind() == DOT_ASSIGN)
            .filter_map(|n| {
                let mut it = ids(&n);
                let (k, v) = (it.next()?, it.next()?);
                (id_text(&k) == "cluster").then(|| id_text(&v))
            });
        assigned
            .chain(get_text(&lists, "cluster").map(str::to_owned))
            .any(|v| boolean(&v) == Some(true))
    }

    /// A subgraph: a cluster when its name starts with `cluster`, or its body says so; its
    /// defaults are scoped to it. Returns the nodes mentioned in this body, and the subgraph's name, under which
    /// [`Self::operand_nodes`] finds the nodes of all its bodies.
    fn subgraph(&mut self, sub: &SyntaxNode, parent: &Scope) -> (Vec<usize>, Option<String>) {
        let name = ids(sub).next().map(|id| id_text(&id));
        let key = name.clone();
        let cluster = name.as_ref().is_some_and(|n| {
            n.get(..7)
                .is_some_and(|p| p.eq_ignore_ascii_case("cluster"))
        }) || self.says_cluster(sub);
        let mut scope = Scope {
            node: parent.node.clone(),
            edge: parent.edge.clone(),
            graph: parent.graph.clone(),
            cluster: parent.cluster,
            drawn: cluster,
            rank: None,
        };
        if cluster {
            // One without a name gets a name no node or subgraph is likely to have.
            let id = name.unwrap_or_else(|| format!("%{}", self.clusters.len()));
            let c = match self.cluster_index.get(&id) {
                Some(&c) => c,
                None => {
                    let c = self.clusters.len();
                    self.cluster_index.insert(id.clone(), c);
                    // A new cluster starts with the graph attributes set around it so far.
                    self.clusters.push(Cluster {
                        name: id.clone(),
                        id,
                        parent: parent.cluster,
                        attrs: parent.graph.clone(),
                        range: sub.text_range(),
                    });
                    c
                }
            };
            scope.cluster = Some(c);
        }
        let nodes = self.stmts(sub, &mut scope);
        // A named subgraph keeps the nodes of every body it has had.
        let mut known_len = 0;
        if let Some(key) = &key {
            let known = self.subgraph_nodes.entry(key.clone()).or_default();
            for &n in &nodes {
                if known.set.insert(n) {
                    known.order.push(n);
                }
            }
            known_len = known.order.len();
        }
        if let Some(rank) = scope.rank.take() {
            let group = match &key {
                Some(key) => RankNodes::Named(key.clone(), known_len),
                None => RankNodes::Nodes(nodes.clone()),
            };
            self.rank(&rank, group);
        }
        (nodes, key)
    }

    /// A subgraph's `rank`: `same` puts its nodes in one rank, and `min`, `max`, `source`, and
    /// `sink` in the first or last (DOT-2). A named subgraph has one group per end, of its
    /// nodes so far.
    fn rank(&mut self, attr: &Attr, nodes: RankNodes) {
        let value = attr.value.text.trim().to_ascii_lowercase();
        let end = match value.as_str() {
            "same" => None,
            "min" => Some(RankEnd::Min),
            "max" => Some(RankEnd::Max),
            "source" => Some(RankEnd::Source),
            "sink" => Some(RankEnd::Sink),
            _ => {
                self.warn_once(
                    &format!("rank@{:?}", attr.range),
                    attr.range,
                    format!("unknown `rank` `{value}`: expected same, min, max, source, or sink"),
                );
                return;
            }
        };
        if let RankNodes::Named(key, _) = &nodes {
            match self.named_ranks.entry((key.clone(), end)) {
                // A later body's group holds the earlier one's nodes.
                Entry::Occupied(at) => {
                    if let Some(group) = self.rank_groups.get_mut(*at.get()) {
                        *group = (end, nodes, attr.range);
                    }
                    return;
                }
                Entry::Vacant(at) => {
                    at.insert(self.rank_groups.len());
                }
            }
        }
        self.rank_groups.push((end, nodes, attr.range));
    }

    /// A rank group's nodes, sorted and without repeats; `None` when there are too few to
    /// rank.
    fn rank_group(&self, end: Option<RankEnd>, nodes: RankNodes) -> Option<Vec<usize>> {
        let mut group = match nodes {
            RankNodes::Nodes(nodes) => nodes,
            RankNodes::Named(key, len) => self
                .subgraph_nodes
                .get(&key)
                .and_then(|m| m.order.get(..len))
                .unwrap_or_default()
                .to_vec(),
        };
        group.sort_unstable();
        group.dedup();
        (group.len() > 1 || end.is_some() && !group.is_empty()).then_some(group)
    }

    fn finish(mut self) -> Output {
        let mut chart = Flowchart::default();
        let graph = self.name.clone();
        let root = std::mem::take(&mut self.root_attrs);
        if let Some(a) = get(&root, "rankdir") {
            match a.value.text.to_ascii_uppercase().as_str() {
                "TB" => chart.direction = Direction::TopBottom,
                "LR" => chart.direction = Direction::LeftRight,
                "BT" => chart.direction = Direction::BottomTop,
                "RL" => chart.direction = Direction::RightLeft,
                v => {
                    let range = a.range;
                    self.warning(
                        range,
                        format!("unknown `rankdir` `{v}`: expected TB, LR, BT, or RL"),
                    );
                }
            }
        }
        self.horizontal = matches!(chart.direction, Direction::LeftRight | Direction::RightLeft);
        if let Some(a) = get(&root, "label") {
            // The title has one style.
            let title = self.budgeted_label(&a.value, &graph, "", a.range).text;
            self.queue_formulas([title.as_str()], a.range);
            chart.title = Some(title).filter(|t| !t.trim().is_empty());
        }
        // The graph's `label` reads `$$` as a node's does.
        chart.title_delim = Delim::DollarRaw;
        chart.title_math = true;
        let background = get(&root, "bgcolor")
            .cloned()
            .and_then(|a| self.color_of(&a));

        self.compound =
            get(&root, "compound").is_some_and(|a| boolean(&a.value.text) == Some(true));
        self.name_clusters();
        let graph_order = get(&root, "ordering").cloned();
        let mut groups: HashMap<String, usize> = HashMap::new();
        for i in 0..self.ids.len() {
            if let Some(name) = get_text(&self.node_attrs[i], "group").filter(|g| !g.is_empty()) {
                let g = *groups.entry(name.to_owned()).or_insert_with(|| {
                    chart.groups.push(Vec::new());
                    chart.groups.len() - 1
                });
                chart.groups[g].push(self.ids[i].clone());
            }
            // A node's own `ordering`, else the graph's.
            let own = get(&self.node_attrs[i], "ordering").cloned();
            if let Some(order) = own
                .or_else(|| graph_order.clone())
                .and_then(|a| self.ordering(&a))
            {
                chart.ordering.push((self.ids[i].clone(), order));
            }
            let node = self.lower_node(i, &graph);
            chart.nodes.push(node);
        }
        chart.notes = std::mem::take(&mut self.notes);
        let edges = self.merge_edges();
        for e in edges {
            let edge = self.lower_edge(&e, &graph);
            chart.edges.push(edge);
        }
        // Each cluster's members: its nodes in order, then the clusters directly inside it.
        let mut members = vec![Vec::new(); self.clusters.len()];
        for (i, c) in self.node_cluster.iter().enumerate() {
            if let Some(c) = *c {
                members[c].push(self.ids[i].clone());
            }
        }
        for k in &self.clusters {
            if let Some(p) = k.parent {
                members[p].push(k.id.clone());
            }
        }
        for (c, members) in members.into_iter().enumerate() {
            let sub = self.lower_cluster(c, members);
            chart.subgraphs.push(sub);
        }
        for (end, nodes, range) in std::mem::take(&mut self.rank_groups) {
            let Some(group) = self.rank_group(end, nodes) else {
                continue;
            };
            // Only the nodes in one cluster share a rank, as in Graphviz.
            let cluster = group.first().and_then(|&i| self.node_cluster[i]);
            if group.iter().any(|&i| self.node_cluster[i] != cluster) {
                let value = match end {
                    None => "same",
                    Some(RankEnd::Min) => "min",
                    Some(RankEnd::Max) => "max",
                    Some(RankEnd::Source) => "source",
                    Some(RankEnd::Sink) => "sink",
                };
                self.warn_once(
                    &format!("rank-clusters@{range:?}"),
                    range,
                    format!("`rank={value}` nodes in different clusters do not share a rank"),
                );
            }
            let ids = group.into_iter().map(|i| self.ids[i].clone()).collect();
            match end {
                None => chart.same_rank.push(ids),
                Some(end) => chart.end_ranks.push((end, ids)),
            }
        }
        self.check_formulas();
        Output {
            flowchart: chart,
            diagnostics: self.diagnostics,
            background,
        }
    }

    /// Renames each cluster that shares a node's name: Graphviz names nodes and subgraphs
    /// apart, and the graph model does not.
    fn name_clusters(&mut self) {
        for c in 0..self.clusters.len() {
            if !self.node_index.contains_key(&self.clusters[c].id) {
                continue;
            }
            let mut id = self.clusters[c].id.clone();
            while self.node_index.contains_key(&id) || self.cluster_index.contains_key(&id) {
                id.push('_');
            }
            self.cluster_index.insert(id.clone(), c);
            self.clusters[c].id = id;
        }
    }

    /// A strict graph's repeated edges as one, with their attributes combined (DOT-2).
    fn merge_edges(&mut self) -> Vec<PendingEdge> {
        let edges = std::mem::take(&mut self.edges);
        if !self.strict {
            return edges;
        }
        let mut out: Vec<PendingEdge> = Vec::new();
        let mut seen: HashMap<(usize, usize), usize> = HashMap::new();
        for e in edges {
            let key = if self.directed || e.from <= e.to {
                (e.from, e.to)
            } else {
                (e.to, e.from)
            };
            match seen.get(&key) {
                // A repeat adds only its own attributes: defaults apply when an edge is made.
                Some(&k) => out[k].attrs.extend(e.attrs.into_iter().skip(e.own)),
                None => {
                    seen.insert(key, out.len());
                    out.push(e);
                }
            }
        }
        out
    }

    fn label(&self, text: &str, html: bool, graph: &str, node: &str) -> Label {
        if html {
            return html_label(html_runs(text));
        }
        let names = Names {
            graph,
            node,
            tail: "",
            head: "",
            directed: self.directed,
        };
        label_of(escape(text, &names))
    }

    /// Charges a label of at most `bytes` once expanded to the label budget (DOT-6). False when
    /// it does not fit: it and every later label are left out, with one warning at `at`.
    fn charge_label(&mut self, bytes: usize, at: TextRange) -> bool {
        if self.label_limit_reached {
            return false;
        }
        match self.label_bytes.checked_add(bytes) {
            Some(total) if total <= MAX_LABEL_BYTES => {
                self.label_bytes = total;
                true
            }
            _ => {
                self.label_limit_reached = true;
                self.warning(
                    at,
                    "DOT node, cluster, and graph labels exceed 64 MiB when expanded; leaving out the rest",
                );
                false
            }
        }
    }

    /// A label beside a node, or of a cluster or the graph, empty when the label budget is spent.
    fn budgeted_label(&mut self, v: &Value, graph: &str, node: &str, at: TextRange) -> Label {
        if self.charge_label(label_bound(v, graph.len(), node.len()), at) {
            self.label(&v.text, v.html, graph, node)
        } else {
            label_of("")
        }
    }

    /// The link and tooltip that `attrs` give an item (DOT-7): those of the first of `links` with
    /// a URL. For a node or cluster, `budget` is where its label is, and the text is charged to
    /// the label budget; an edge's is charged with its labels.
    fn link(
        &mut self,
        attrs: &[Attr],
        names: &Names,
        links: &[LinkAttrs],
        budget: Option<TextRange>,
    ) -> (Option<Click>, Option<String>) {
        let given = |key: &str| get(attrs, key).filter(|a| !a.value.text.trim().is_empty());
        let Some((url, [_, _, target, tooltip])) = (links.iter())
            .find_map(|keys| Some((given(keys[0]).or_else(|| given(keys[1]))?, keys)))
        else {
            return (None, None);
        };
        let target = given(target).or_else(|| given(LINK[2]));
        let tooltip = given(tooltip).or_else(|| given(LINK[3]));
        if let Some(at) = budget {
            let bytes = [Some(url), target, tooltip]
                .into_iter()
                .flatten()
                .map(|a| label_bound(&a.value, names.graph.len(), names.node.len()))
                .fold(0, usize::saturating_add);
            if !self.charge_label(bytes, at) {
                return (None, None);
            }
        }
        let text = |a: &Attr| {
            if a.value.html {
                html_text(&a.value.text)
            } else {
                escape(&a.value.text, names)
            }
        };
        let click = Click::Link {
            url: text(url).trim().to_owned(),
            target: target.map(|a| text(a).trim().to_owned()),
        };
        let tooltip = tooltip.map(text);
        if let Some(problem) = click.problem() {
            self.warn_once(&format!("url@{:?}", url.range), url.range, problem);
        }
        (Some(click), tooltip)
    }

    /// The color `a` names. An unknown one is a warning, once however many nodes or edges
    /// the attribute applies to.
    fn color_of(&mut self, a: &Attr) -> Option<Color> {
        let c = color(&a.value.text);
        if c.is_none() {
            let v = a.value.text.clone();
            self.warn_once(
                &format!("color@{:?}", a.range),
                a.range,
                format!("unknown color `{v}`; ignored"),
            );
        }
        c
    }

    /// The `style` attribute's words, lowercase.
    fn styles_of(attrs: &[Attr]) -> Vec<String> {
        get_text(attrs, "style")
            .map(|s| {
                s.split(',')
                    .map(|w| {
                        // `setlinewidth(2)` and the like take an argument.
                        let w = w.split('(').next().unwrap_or("");
                        w.trim().to_ascii_lowercase()
                    })
                    .filter(|w| !w.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Warns about each style word not in `known`.
    fn check_styles(&mut self, attrs: &[Attr], words: &[String], known: &[&str]) {
        let Some(a) = get(attrs, "style") else {
            return;
        };
        let range = a.range;
        for w in words {
            if !known.contains(&w.as_str()) && w != "setlinewidth" {
                self.warn_once(
                    &format!("style:{w}"),
                    range,
                    format!("the style `{w}` is not supported; ignored"),
                );
            }
        }
    }

    fn lower_node(&mut self, i: usize, graph: &str) -> Node {
        let attrs = std::mem::take(&mut self.node_attrs[i]);
        let id = self.ids[i].clone();
        let shape_name = get_text(&attrs, "shape").map(str::to_ascii_lowercase);
        let mut shape = match shape_name.as_deref() {
            None => Shape::Ellipse,
            Some(name) => match shape(name) {
                Some(s) => s,
                None => {
                    let range = get(&attrs, "shape").map_or_else(TextRange::default, |a| a.range);
                    self.warn_once(
                        &format!("shape:{name}"),
                        range,
                        format!("the shape `{name}` is not supported; drawn as an ellipse"),
                    );
                    Shape::Ellipse
                }
            },
        };
        if shape_name.as_deref() == Some("polygon")
            && let Some(sides) = get_text(&attrs, "sides")
        {
            shape = polygon(sides);
        }
        // The outlines given, else those the shape has of its own.
        let given = peripheries(&attrs);
        let outlines = given.unwrap_or(match shape_name.as_deref() {
            Some("doublecircle" | "doubleoctagon") => 2,
            Some("tripleoctagon") => 3,
            _ => 1,
        });
        let mut rings = outlines.clamp(1, MAX_PERIPHERIES) as u8;
        match shape {
            Shape::Circle | Shape::DoubleCircle if rings == 2 => {
                (shape, rings) = (Shape::DoubleCircle, 1);
            }
            Shape::DoubleCircle => shape = Shape::Circle,
            // A point in a circle.
            Shape::FilledCircle => {
                if rings > 1 {
                    shape = Shape::FramedCircle;
                }
                rings = 1;
            }
            // Text has no outline unless it is given one.
            Shape::Text => {
                let boxed = shape_name.as_deref() != Some("underline");
                if boxed && given.is_some_and(|n| n > 0) {
                    shape = Shape::Rect;
                } else {
                    rings = 1;
                }
            }
            _ => {}
        }
        let record = matches!(shape_name.as_deref(), Some("record" | "mrecord"));
        let raw = get(&attrs, "label")
            .map(|a| a.value.clone())
            .unwrap_or(Value {
                text: "\\N".into(),
                html: false,
            });
        // A record's fields and a table's cells are parts of the label, so the bound covers them.
        let drawn = !matches!(shape, Shape::FilledCircle | Shape::FramedCircle) && {
            let at = get(&attrs, "label")
                .map(|a| a.range)
                .or_else(|| self.mentions[i].first().copied())
                .unwrap_or_default();
            self.charge_label(label_bound(&raw, graph.len(), id.len()), at)
        };
        let mut sections = Vec::new();
        let mut node_record = None;
        let label = if !drawn {
            label_of("")
        } else if record && !raw.html {
            let names = Names {
                graph,
                node: &id,
                tail: "",
                head: "",
                directed: self.directed,
            };
            let mut ports = HashMap::new();
            let mut count = 0;
            let fields = drawn_fields(&record_fields(&raw.text), &names, &mut ports, &mut count);
            let found = Record {
                fields,
                across: !self.horizontal,
            };
            let texts = found.texts();
            let title = texts
                .first()
                .map(|(l, _)| l.text.clone())
                .unwrap_or_default();
            // One centered field is an ordinary label.
            let aligned = texts
                .iter()
                .any(|(_, a)| a.iter().any(|a| *a != Align::Center));
            if texts.len() > 1 || aligned {
                node_record = Some(found);
                self.record_ports[i] = ports;
            } else {
                self.record_ports[i] = ports.into_keys().map(|p| (p, 0)).collect();
            }
            label_of(title)
        } else if raw.html
            && let Some(mut table) = html_table(&raw.text)
        {
            // The first row is the title, its cells a space apart, unless it is empty; the
            // other rows are compartment rows, one cell per column (LANGS-3).
            if shape == Shape::Text {
                shape = Shape::Rect;
            }
            let blank = table[0][0].iter().all(|(t, _)| t.is_empty());
            let first = if blank {
                Vec::new()
            } else {
                table[0].remove(0)
            };
            let mut ports = HashMap::new();
            let mut title: Vec<Vec<Span>> = Vec::new();
            for (text, port) in first {
                if let Some(p) = port {
                    ports.entry(p).or_insert(0);
                }
                let mut text = text.into_iter();
                // A cell goes on from the last line of the one before it.
                if let Some(last) = title.last_mut()
                    && let Some(next) = text.next()
                {
                    last.push(Span::plain(" "));
                    last.extend(next);
                }
                title.extend(text);
            }
            let mut row = title.len();
            for rows in table.into_iter().filter(|rows| !rows.is_empty()) {
                let mut lines = Vec::new();
                for cells in rows {
                    for (_, port) in &cells {
                        if let Some(p) = port {
                            ports.entry(p.clone()).or_insert(row);
                        }
                    }
                    let cells: Vec<Label> = (cells.into_iter())
                        .map(|(t, _)| html_label(vec![one_line(t)]))
                        .collect();
                    // The runs of each cell, when some cell has styles.
                    let styled = cells.iter().any(|c| !c.rich.is_empty());
                    let rich = |c: &Label| c.rich.first().cloned().unwrap_or_default();
                    lines.push(Row {
                        rich: if styled {
                            cells.iter().map(rich).collect()
                        } else {
                            Vec::new()
                        },
                        cells: cells.into_iter().map(|c| c.text).collect(),
                        ..Row::default()
                    });
                    row += 1;
                }
                sections.push(lines);
            }
            self.record_ports[i] = ports;
            self.tables.insert(i);
            html_label(title)
        } else if !raw.html && matches!(shape, Shape::Rect | Shape::Rounded) {
            // A box whose lines end in `\l` or `\r` is a record of one field, to keep them on
            // that side.
            let names = Names {
                graph,
                node: &id,
                tail: "",
                head: "",
                directed: self.directed,
            };
            let (text, align) = escape_lines(&raw.text, &names);
            if align.iter().any(|a| *a != Align::Center) {
                node_record = Some(Record {
                    fields: vec![RecordField::Text {
                        label: label_of(text.clone()),
                        align,
                    }],
                    across: true,
                });
            }
            label_of(text)
        } else {
            self.label(&raw.text, raw.html, graph, &id)
        };

        let words = Self::styles_of(&attrs);
        self.check_styles(
            &attrs,
            &words,
            &[
                "filled", "rounded", "dashed", "dotted", "bold", "solid", "invis",
            ],
        );
        if words.iter().any(|w| w == "rounded") && shape == Shape::Rect {
            shape = Shape::Rounded;
        }
        let styles = self.shape_styles(&attrs, &words, false);
        if let Some(at) = get(&attrs, "label").map(|a| a.range) {
            let cells = sections.iter().flatten().flat_map(|r| &r.cells);
            // A record's first field is the node's label too.
            let fields = node_record
                .iter()
                .flat_map(|r| r.texts().into_iter().skip(1));
            self.queue_formulas(
                std::iter::once(label.text.as_str())
                    .chain(cells.map(String::as_str))
                    .chain(fields.map(|(l, _)| l.text.as_str())),
                at,
            );
        }
        let names = Names {
            graph,
            node: &id,
            tail: "",
            head: "",
            directed: self.directed,
        };
        let at = self.mentions[i].first().copied().unwrap_or_default();
        let (click, tooltip) = self.link(&attrs, &names, &[LINK], Some(at));
        if let Some(a) = get(&attrs, "xlabel").filter(|_| !words.iter().any(|w| w == "invis")) {
            let beside = self.budgeted_label(&a.value, graph, &id, a.range);
            if !beside.text.trim().is_empty() {
                self.queue_formulas([beside.text.as_str()], a.range);
                self.notes.push(Note {
                    bare: true,
                    target: id.clone(),
                    side: NoteSide::After,
                    label: beside,
                    styles: (styles.iter().filter(|s| s.property == "color").cloned()).collect(),
                    range: a.range,
                });
            }
        }
        Node {
            id,
            label,
            shape,
            peripheries: rings,
            sections,
            record: node_record,
            classes: Vec::new(),
            styles,
            click,
            tooltip,
            metadata: Vec::new(),
            mentions: std::mem::take(&mut self.mentions[i]),
        }
    }

    /// The fill, stroke, text color, width, and dashes of a node or cluster. A cluster also
    /// has `pencolor` for its border and `bgcolor` for its fill.
    fn shape_styles(&mut self, attrs: &[Attr], words: &[String], cluster: bool) -> Vec<Style> {
        let has = |w: &str| words.iter().any(|x| x == w);
        let mut out = Vec::new();
        let mut color_at = |key: &str| get(attrs, key).cloned().and_then(|a| self.color_of(&a));
        let line = color_at("color");
        let stroke = cluster.then(|| color_at("pencolor")).flatten().or(line);
        let fill = color_at("fillcolor");
        let bg = cluster.then(|| color_at("bgcolor")).flatten();
        if has("filled") {
            let c = fill.or(line).or(bg).unwrap_or(Color::rgb(0xd3d3d3));
            out.push(style("fill", hex(c)));
        } else if let Some(c) = bg {
            out.push(style("fill", hex(c)));
        }
        if peripheries(attrs) == Some(0) {
            out.push(style("stroke", "none"));
        } else if let Some(c) = stroke {
            out.push(style("stroke", hex(c)));
        }
        if let Some(c) = color_at("fontcolor") {
            out.push(style("color", hex(c)));
        }
        if let Some(w) = pen_width(attrs) {
            out.push(style("stroke-width", format!("{w}px")));
        } else if has("bold") {
            out.push(style("stroke-width", "2px"));
        }
        if has("dashed") {
            out.push(style("stroke-dasharray", "5 5"));
        } else if has("dotted") {
            out.push(style("stroke-dasharray", "2 3"));
        }
        if has("invis") {
            out.push(style("fill", "none"));
            out.push(style("stroke", "none"));
            out.push(style("color", "none"));
        }
        out
    }

    fn arrow_attr(&mut self, attrs: &[Attr], key: &str) -> Option<Arrow> {
        let Some(a) = get(attrs, key) else {
            return Some(Arrow::Point);
        };
        let name = a.value.text.trim().to_ascii_lowercase();
        match arrow(&name) {
            Some(m) => m,
            None => {
                let range = a.range;
                self.warn_once(
                    &format!("arrow:{name}"),
                    range,
                    format!("unknown arrow `{name}`; drawn as `normal`"),
                );
                Some(Arrow::Point)
            }
        }
    }

    /// An `ordering` value: `out`, `in`, or empty for none (DOT-3).
    fn ordering(&mut self, a: &Attr) -> Option<EdgeOrder> {
        let v = a.value.text.trim().to_ascii_lowercase();
        match v.as_str() {
            "out" => Some(EdgeOrder::Out),
            "in" => Some(EdgeOrder::In),
            "" => None,
            _ => {
                self.warn_once(
                    &format!("ordering@{:?}", a.range),
                    a.range,
                    format!("unknown `ordering` `{v}`: expected out or in"),
                );
                None
            }
        }
    }

    /// The cluster that `key` (`lhead` or `ltail`) names, when `compound` is set and the cluster
    /// holds the edge's `end` node and not its `other` (DOT-3).
    fn clip(&mut self, attrs: &[Attr], key: &str, end: usize, other: usize) -> Option<String> {
        let a = get(attrs, key)?;
        let (range, name) = (a.range, a.value.text.clone());
        if !self.compound {
            self.warn_once(
                &format!("{key}:compound"),
                range,
                format!("`{key}` needs `compound=true` on the graph; ignored"),
            );
            return None;
        }
        let Some(&c) = self.cluster_index.get(&*name) else {
            self.warn_once(
                &format!("{key}@{range:?}"),
                range,
                format!("`{key}` `{name}` is not a cluster; ignored"),
            );
            return None;
        };
        let inside = |n: usize| {
            let mut k = self.node_cluster[n];
            while let Some(x) = k {
                if x == c {
                    return true;
                }
                k = self.clusters[x].parent;
            }
            false
        };
        if !inside(end) || inside(other) {
            let side = if key == "lhead" { "head" } else { "tail" };
            self.warn_once(
                &format!("{key}@{range:?}"),
                range,
                format!("`{key}` `{name}` does not hold the edge's {side} alone; ignored"),
            );
            return None;
        }
        Some(self.clusters[c].id.clone())
    }

    fn lower_edge(&mut self, e: &PendingEdge, graph: &str) -> Edge {
        let attrs = &e.attrs;
        let (tail, head) = (self.ids[e.from].clone(), self.ids[e.to].clone());
        let from = self.clip(attrs, "ltail", e.from, e.to);
        let to = self.clip(attrs, "lhead", e.to, e.from);
        // A port written on the node, else `tailport` or `headport` (`port:compass`, `port`,
        // or `compass`).
        let mut ports = [None; 2];
        let mut rows = [None; 2];
        for (k, key) in ["tailport", "headport"].into_iter().enumerate() {
            let port = e.ports[k].clone().or_else(|| {
                get(attrs, key).map(|a| Port {
                    parts: match a.value.text.rsplit_once(':') {
                        Some((p, x)) => vec![p.to_owned(), x.to_owned()],
                        None => vec![a.value.text.to_string()],
                    },
                    range: a.range,
                })
            });
            if let Some(port) = port {
                let node = if k == 0 { e.from } else { e.to };
                (rows[k], ports[k]) = self.port(node, &port);
            }
        }
        // An end clipped to a cluster joins its border, not a record field.
        if from.is_some() {
            rows[0] = None;
        }
        if to.is_some() {
            rows[1] = None;
        }
        let table = |k: usize, node| rows[k].is_some() && self.tables.contains(&node);
        if !self.horizontal && (table(0, e.from) || table(1, e.to)) {
            self.warn_once(
                "<rows>",
                e.range,
                "table ports are drawn only when `rankdir` is LR or RL; the edge joins the node",
            );
        }
        let dir = match get(attrs, "dir") {
            None => (if self.directed { "forward" } else { "none" }).to_owned(),
            Some(a) => {
                let d = a.value.text.trim().to_ascii_lowercase();
                if matches!(d.as_str(), "forward" | "back" | "both" | "none") {
                    d
                } else {
                    let range = a.range;
                    self.warn_once(
                        &format!("dir@{range:?}"),
                        range,
                        format!("unknown `dir` `{d}`: expected forward, back, both, or none"),
                    );
                    (if self.directed { "forward" } else { "none" }).to_owned()
                }
            }
        };
        let end = matches!(dir.as_str(), "forward" | "both")
            .then(|| self.arrow_attr(attrs, "arrowhead"))
            .flatten();
        let start = matches!(dir.as_str(), "back" | "both")
            .then(|| self.arrow_attr(attrs, "arrowtail"))
            .flatten();

        let names = Names {
            graph,
            node: "",
            tail: &tail,
            head: &head,
            directed: self.directed,
        };
        let label = |key: &str| {
            get(attrs, key).map(|a| {
                let label = if a.value.html {
                    html_label(html_runs(&a.value.text))
                } else {
                    label_of(escape(&a.value.text, &names))
                };
                (label, a.range)
            })
        };
        // The label drawn off the line in Graphviz, which its orthogonal edges need.
        let (own, beside) = (label("label"), label("xlabel"));
        if own.is_some()
            && let Some((_, at)) = beside
        {
            self.warn_once(
                "edge:label+xlabel",
                at,
                "an edge with a `label` is drawn without its `xlabel`",
            );
        }
        let labels = [own.or(beside), label("taillabel"), label("headlabel")];
        for (l, at) in labels.iter().flatten() {
            self.queue_formulas([l.text.as_str()], *at);
        }
        let [label, start_label, end_label] = labels.map(|l| l.map(|(l, _)| l));

        let (click, tooltip) = self.link(attrs, &names, &EDGE_LINKS, None);

        let words = Self::styles_of(attrs);
        self.check_styles(
            attrs,
            &words,
            &["dashed", "dotted", "bold", "solid", "invis"],
        );
        let has = |w: &str| words.iter().any(|x| x == w);
        let stroke = if has("invis") {
            Stroke::Invisible
        } else if has("dashed") || has("dotted") {
            Stroke::Dotted
        } else if has("bold") {
            Stroke::Thick
        } else {
            Stroke::Normal
        };
        let mut styles = Vec::new();
        if let Some(c) = get(attrs, "color").cloned().and_then(|a| self.color_of(&a)) {
            styles.push(style("stroke", hex(c)));
        }
        if let Some(c) = get(attrs, "fontcolor")
            .cloned()
            .and_then(|a| self.color_of(&a))
        {
            styles.push(style("color", hex(c)));
        }
        if let Some(w) = pen_width(attrs) {
            styles.push(style("stroke-width", format!("{w}px")));
        }
        let length = get_text(attrs, "minlen")
            .and_then(|m| m.trim().parse::<f32>().ok())
            .filter(|m| !m.is_nan())
            .map_or(1, |m| m.round().clamp(0.0, 10.0) as u8);
        let constraint = match get(attrs, "constraint") {
            None => true,
            Some(a) => boolean(&a.value.text).unwrap_or_else(|| {
                let range = a.range;
                self.warn_once(
                    &format!("constraint@{range:?}"),
                    range,
                    format!(
                        "`constraint` `{}` is not a boolean; read as true",
                        a.value.text
                    ),
                );
                true
            }),
        };
        Edge {
            id: None,
            from: from.unwrap_or(tail),
            to: to.unwrap_or(head),
            stroke,
            start,
            end,
            length,
            constraint,
            ports,
            rows,
            label,
            start_label,
            end_label,
            classes: Vec::new(),
            styles,
            curve: None,
            animate: false,
            animation: None,
            click,
            tooltip,
            metadata: Vec::new(),
            range: e.range,
        }
    }

    /// Cluster `c` with its member nodes and clusters.
    fn lower_cluster(&mut self, c: usize, members: Vec<String>) -> Subgraph {
        let attrs = std::mem::take(&mut self.clusters[c].attrs);
        let name = self.clusters[c].name.clone();
        let title = get(&attrs, "label")
            .map(|a| (a.value.clone(), a.range))
            .map(|(v, at)| (self.budgeted_label(&v, &name, "", at), at))
            .map(|(t, at)| {
                self.queue_formulas([t.text.as_str()], at);
                t
            })
            .unwrap_or_else(|| label_of(""));
        let words = Self::styles_of(&attrs);
        self.check_styles(
            &attrs,
            &words,
            &[
                "filled", "rounded", "dashed", "dotted", "bold", "solid", "invis",
            ],
        );
        let mut styles = self.shape_styles(&attrs, &words, true);
        if words.iter().any(|w| w == "rounded") {
            // Graphviz's radius: 12 points at 96 pixels an inch.
            styles.push(Style {
                property: "border-radius".to_owned(),
                value: "16px".to_owned(),
            });
        }
        let names = Names {
            graph: &name,
            node: "",
            tail: "",
            head: "",
            directed: self.directed,
        };
        let range = self.clusters[c].range;
        let (click, tooltip) = self.link(&attrs, &names, &[LINK], Some(range));
        Subgraph {
            id: self.clusters[c].id.clone(),
            title,
            direction: None,
            members,
            classes: Vec::new(),
            styles,
            click,
            tooltip,
            metadata: Vec::new(),
            range,
            region: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_budget_arithmetic_saturates() {
        assert_eq!(
            edge_allowance(usize::MAX, 0, 0, 0),
            (MAX_EDGES, true, false)
        );
        assert_eq!(edge_allowance(10, usize::MAX, 0, 0), (0, true, false));
        assert_eq!(
            edge_allowance(10, 0, usize::MAX, usize::MAX),
            (0, false, true)
        );
        assert_eq!(
            edge_allowance(2, 0, MAX_EDGE_COPY_BYTES - 1, 1),
            (1, false, true)
        );
        assert_eq!(
            edge_allowance(1, MAX_EDGES - 1, MAX_EDGE_COPY_BYTES - 1, 1),
            (1, false, false)
        );
        assert_eq!(
            edge_allowance(2, MAX_EDGES - 1, MAX_EDGE_COPY_BYTES - 1, 1),
            (1, true, true)
        );
    }

    /// A lowerer that has read `src`'s first graph, before `finish`.
    fn read(src: &str) -> Lowerer {
        let root = crate::dot::parse(src).syntax();
        let mut l = Lowerer {
            src: root.text().to_string(),
            ..Lowerer::default()
        };
        if let Some(g) = root.children().find(|n| n.kind() == DOT_GRAPH) {
            l.graph(&g);
        }
        l
    }

    fn subgraph_reopened(k: usize, m: usize, body: &str) -> String {
        let nodes = (0..k).map(|i| format!("a{i}")).collect::<Vec<_>>();
        let mut src = format!("digraph {{ subgraph s {{ {} }}\n", nodes.join(" "));
        for _ in 0..m {
            src.push_str(&format!("subgraph s {{ {body} }}\n"));
        }
        src.push('}');
        src
    }

    #[test]
    fn reopened_named_subgraph_is_not_copied_per_body() {
        let src = subgraph_reopened(500, 500, "rank=same");
        let root = crate::dot::parse(&src).syntax();
        let mut l = Lowerer::default();
        let g = root.children().find(|n| n.kind() == DOT_GRAPH).unwrap();
        let mentioned = l.stmts(&g, &mut Scope::default());
        // Each body hands its parent only the nodes written in it.
        assert_eq!(mentioned.len(), 500);
        assert_eq!(l.subgraph_nodes["s"].order.len(), 500);
        // One group for every `rank=same` body of `s`, of all its nodes.
        assert_eq!(l.rank_groups.len(), 1);
        let out = l.finish();
        assert_eq!(out.flowchart.same_rank.len(), 1);
        assert_eq!(out.flowchart.same_rank[0].len(), 500);
    }

    #[test]
    fn named_subgraph_rank_and_operands_keep_earlier_bodies() {
        let same = |src: &str| lower(&crate::dot::parse(src).syntax()).flowchart.same_rank;
        // A group is the subgraph's nodes when its `rank` is read.
        assert_eq!(
            same("digraph { subgraph s { rank=same; a b } subgraph s { c } }"),
            [["a", "b"]]
        );
        assert_eq!(
            same("digraph { subgraph s { rank=same; a b } subgraph s { rank=same; c } }"),
            [["a", "b", "c"]]
        );
        // An edge to a reopened subgraph reaches the nodes of all its bodies, and those nodes
        // are mentioned in the enclosing subgraph.
        let out = lower(
            &crate::dot::parse(
                "digraph { subgraph s { a b } subgraph p { rank=same; x; y -> subgraph s { c } } }",
            )
            .syntax(),
        )
        .flowchart;
        let ends: Vec<_> = out
            .edges
            .iter()
            .map(|e| (e.from.as_str(), e.to.as_str()))
            .collect();
        assert_eq!(ends, [("y", "a"), ("y", "b"), ("y", "c")]);
        assert_eq!(out.same_rank, [["a", "b", "x", "y", "c"]]);
        // Without an edge, a reopened subgraph adds only the nodes written in it.
        assert_eq!(
            same("digraph { subgraph s { a b } subgraph p { rank=same; x; subgraph s { c } } }"),
            [["x", "c"]]
        );
    }

    #[test]
    fn scope_defaults_are_shared_and_replaced() {
        let l = read("digraph { node [label=x, label=y, bogus=1, shape=box]; a b }");
        let label = |i: usize| get(&l.node_attrs[i], "label").unwrap().value.text.clone();
        assert_eq!(&*label(0), "y");
        assert!(Rc::ptr_eq(&label(0), &label(1)));
        // One value per key, and nothing a node does not read.
        let keys: Vec<_> = l.node_attrs[0].iter().map(|a| a.key.as_str()).collect();
        assert_eq!(keys, ["label", "shape"]);
        // A cluster's inherited graph attributes are shared too, `penwidth` among them.
        let l = read(
            "digraph { label=t; penwidth=2; label=u; subgraph cluster_a {} subgraph cluster_b {} }",
        );
        let keys: Vec<_> = l.clusters[0].attrs.iter().map(|a| a.key.as_str()).collect();
        assert_eq!(keys, ["label", "penwidth"]);
        let (a, b) = (
            &l.clusters[0].attrs[0].value.text,
            &l.clusters[1].attrs[0].value.text,
        );
        assert!(Rc::ptr_eq(a, b));
    }

    fn label_warnings(out: &Output) -> usize {
        out.diagnostics
            .iter()
            .filter(|d| d.message.contains("labels exceed 64 MiB"))
            .count()
    }

    #[test]
    fn expanded_node_labels_are_budgeted_before_allocation() {
        // 7,000 copies of a 10,000-byte name is past the budget: left out, not built.
        let name = "y".repeat(10_000);
        let src = format!(
            "digraph {{ \"{name}\" [label=\"{}\"]; later; }}",
            r"\N".repeat(7_000)
        );
        let out = lower(&crate::dot::parse(&src).syntax());
        let nodes = &out.flowchart.nodes;
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].label.text, "");
        // Later labels are left out too, under one warning.
        assert_eq!(nodes[1].label.text, "");
        assert_eq!(label_warnings(&out), 1);
        // Ordinary labels are untouched.
        let out = lower(&crate::dot::parse("digraph { a [label=\"\\N!\"]; b }").syntax());
        assert_eq!(out.flowchart.nodes[0].label.text, "a!");
        assert_eq!(out.flowchart.nodes[1].label.text, "b");
        assert_eq!(label_warnings(&out), 0);
    }

    #[test]
    fn inherited_cluster_labels_are_budgeted() {
        let mut l = read(
            "digraph G { label=\"\\G title\"; subgraph cluster_a { a } subgraph cluster_b { b } }",
        );
        // Room for the graph's title (9 bytes at most), the nodes' (3 each), and the first
        // cluster's (17), not the second's.
        l.label_bytes = MAX_LABEL_BYTES - 32;
        let out = l.finish();
        assert_eq!(out.flowchart.title.as_deref(), Some("G title"));
        let titles: Vec<_> = out
            .flowchart
            .subgraphs
            .iter()
            .map(|s| s.title.text.as_str())
            .collect();
        assert_eq!(titles, ["cluster_a title", ""]);
        assert_eq!(label_warnings(&out), 1);
    }

    #[test]
    fn label_bound_covers_expansion() {
        let n = Names {
            graph: "graph\\nname",
            node: "node&amp;x",
            tail: "",
            head: "",
            directed: true,
        };
        for text in [
            r"\N \G \E \T",
            r"\\N &amp; \n",
            r"trailing\",
            r"$$\N$$ \N",
            r"\\\N",
        ] {
            let v = Value {
                text: text.into(),
                html: false,
            };
            let bound = label_bound(&v, n.graph.len(), n.node.len());
            assert!(escape(text, &n).len() <= bound, "{text:?}");
            let fields = record_fields(text);
            let mut out = Vec::new();
            fields.iter().for_each(|f| leaves(f, &mut out));
            let total: usize = out.iter().map(|(t, _)| escape(t, &n).len()).sum();
            assert!(total <= bound, "{text:?}");
        }
    }

    fn names() -> Names<'static> {
        Names {
            graph: "G",
            node: "n",
            tail: "a",
            head: "b",
            directed: true,
        }
    }

    #[test]
    fn edge_label_expansion_bounds_substitutions_and_escaped_backslashes() {
        let n = Names {
            graph: "graph\\nname",
            node: "",
            tail: "tail&name",
            head: "head",
            directed: false,
        };
        for text in [r"\G \T \H \E", r"\\T \E &amp; \n", r"trailing\"] {
            let attrs = [Attr {
                key: "label".into(),
                value: Value {
                    text: text.into(),
                    html: false,
                },
                range: TextRange::default(),
            }];
            let bound =
                EdgeLabelExpansion::new(&attrs).bytes(n.graph.len(), n.tail.len(), n.head.len());
            assert!(escape(text, &n).len() <= bound, "{text:?}");
        }
    }

    #[test]
    fn escapes() {
        let e = |s: &str| escape(s, &names());
        assert_eq!(e("\\N in \\G"), "n in G");
        assert_eq!(e("one\\ltwo\\l"), "one\ntwo");
        assert_eq!(e("\\E: \\T to \\H"), "a->b: a to b");
        assert_eq!(e("a\\nb\\rc"), "a\nb\nc");
        assert_eq!(e("x\\\\y\\q"), "x\\yq");
        assert_eq!(unquote("\"say \\\"hi\\\"\""), "say \"hi\"");
        assert_eq!(unquote("\"a\\\nb\""), "ab");
        // An escaped backslash is not the start of a name escape.
        assert_eq!(e("\\\\N and \\\\n"), "\\N and \\n");
        assert_eq!(e("end\\"), "end\\");
        // A name's own escapes are read where it is substituted.
        let named = Names {
            node: "a\\nb",
            graph: "g\\\\N",
            ..names()
        };
        assert_eq!(escape("\\N", &named), "a\nb");
        assert_eq!(escape("\\G", &named), "g\\N");
        // Entities: named, decimal, and hex, decoded once; `#` codes are text.
        assert_eq!(e("a &amp; b &lt;&#169;&#xA9;"), "a & b <\u{a9}\u{a9}");
        assert_eq!(e("&amp;lt; #amp; & x;"), "&lt; #amp; & x;");
        // Decoded after names are put in, before line breaks are read.
        let amp = Names {
            node: "x&amp;y",
            ..names()
        };
        assert_eq!(escape("\\N", &amp), "x&y");
        assert_eq!(e("a&#92;nb"), "a\nb");
        // An unclosed string keeps an escaped quote at its end.
        assert_eq!(unquote("\"a\\\""), "a\"");
        assert_eq!(unquote("\"a"), "a");
    }

    #[test]
    fn html() {
        assert_eq!(html_text("<b>bold</b> &amp; plain"), "bold & plain");
        assert_eq!(html_text("one<BR/>two<br align=\"left\"/>"), "one\ntwo");
        assert_eq!(html_text("<table><tr><td>a</td></tr></table>"), "a");
        assert_eq!(
            html_text("<TABLE>\n  <TR><TD>a</TD><TD>b</TD></TR>\n  <TR><TD>c</TD></TR>\n</TABLE>"),
            "a b\nc"
        );
        assert_eq!(
            html_text(
                "<table><tr><td><table><tr><td>in</td></tr></table></td></tr><tr><td>out</td></tr></table>"
            ),
            "in\nout"
        );
        // An entity is decoded once, and is not a tag.
        assert_eq!(html_text("&lt;br/&gt; &amp;lt;"), "<br/> &lt;");
        // Unclosed and empty tags, with multibyte text at the cut.
        assert_eq!(html_text("a<é"), "a");
        assert_eq!(html_text("é<"), "é");
        assert_eq!(html_text("<>é</>"), "é");
        assert_eq!(html_text(""), "");
        // Numeric entities, and `&nbsp;` padding kept while source indentation is not.
        assert_eq!(html_text("&#9829; &#x2665;"), "\u{2665} \u{2665}");
        assert_eq!(html_text("\n  &nbsp;a&nbsp;\n"), "\u{a0}a\u{a0}");
    }

    #[test]
    fn html_styles() {
        let show = |s: &str| -> Vec<Vec<String>> {
            let run = |s: &Span| {
                let marks = [
                    (s.bold, "b"),
                    (s.italic, "i"),
                    (s.underline, "u"),
                    (s.strike, "s"),
                ];
                let mut out: String = marks.iter().filter(|(on, _)| *on).map(|m| m.1).collect();
                out.extend(s.color.map(hex));
                out.extend(s.size.map(|n| n.to_string()));
                format!("{out}:{}", s.text)
            };
            (html_runs(s).iter())
                .map(|l| l.iter().map(run).collect())
                .collect()
        };
        assert_eq!(
            show("<B>a <I>b</I></B> <u>c</u><S>d</S>"),
            [["b:a ", "bi:b", ": ", "u:c", "s:d"]]
        );
        // A style goes on over a line break, and one of its own size at the default is none.
        assert_eq!(
            show("<FONT COLOR=\"red\" POINT-SIZE='20'>a<BR/>b</FONT>c<font point-size=14>d</font>"),
            [vec!["#ff000020:a"], vec!["#ff000020:b", ":cd"]]
        );
        // Sizes are bounded, and what is not a color or a size is ignored.
        assert_eq!(
            show(
                "<font point-size=\"1e9\">a</font><font point-size=\"-3\" color=\"nope\" face=\"x\">b</font>"
            ),
            [["200:a", ":b"]]
        );
        // A closing tag closes the last style tag, and only that; one that is empty has no text.
        assert_eq!(show("<b>a<i>b</b>c</i>d"), [["b:a", "bi:bc", "b:d"]]);
        assert_eq!(show("</b>a<b/>b"), [[":ab"]]);
        // Tags are read whole, so `<br>` is no bold and `<sub>` no strike.
        assert_eq!(show("a<sub>2</sub><O>x</O>"), [[":a2x"]]);
        assert_eq!(show("<b> </b>"), Vec::<Vec<String>>::new());
        // Text is trimmed over runs, and an entity may be a line break.
        assert_eq!(show(" <b> a </b> "), [["b:a"]]);
        assert_eq!(show("<b>a&#10;b</b>"), [["b:a"], ["b:b"]]);
        // Many open tags are read once.
        let deep = "<b>".repeat(50_000) + "x";
        assert_eq!(show(&deep), [["b:x"]]);
    }

    #[test]
    fn html_bound_covers_the_runs() {
        assert_eq!(html_bound("a<br/>b"), 7);
        for s in [
            "<b>a</b>",
            "<b>a</b>b<i>c</i>",
            "<u>a<br>b&#10;c</u>",
            "<s><s><s>x",
        ] {
            let runs = html_runs(s);
            let size: usize = (runs.iter().flatten())
                .map(|r| r.text.len() + std::mem::size_of::<Span>())
                .sum();
            assert!(size <= html_bound(s), "{s}");
        }
    }

    #[test]
    fn html_tables() {
        assert_eq!(tag_attr("TD PORT=\"a b\"", "port").as_deref(), Some("a b"));
        assert_eq!(
            tag_attr("td port='x' bgcolor=red", "port").as_deref(),
            Some("x")
        );
        assert_eq!(tag_attr("td port=x/", "port").as_deref(), Some("x"));
        assert_eq!(tag_attr("td import=x", "port"), None);
        assert_eq!(tag_attr("td port", "port"), None);
        let cell = |t: &str| (vec![vec![Span::plain(t)]], None);
        assert_eq!(
            html_table("<table><tr><td>a</td><td>b</td></tr><hr/><tr><td>c</td></tr></table>"),
            Some(vec![
                vec![vec![cell("a"), cell("b")]],
                vec![vec![cell("c")]]
            ])
        );
        // Wrapping tags are fine; text beside the table, two tables, or an unclosed one are
        // not a table.
        assert!(html_table("<b><table><tr><td>a</td></tr></table></b>").is_some());
        assert_eq!(html_table("x<table><tr><td>a</td></tr></table>"), None);
        assert_eq!(html_table("<table></table><table></table>"), None);
        assert_eq!(html_table("<table><tr><td>a</td></tr>"), None);
        assert_eq!(html_table("<table><tr><td>a"), None);
        assert_eq!(html_table("<table></table>"), None);
        for between in [
            "<table>x<tr><td>a</td></tr></table>",
            "<table><tr>x<td>a</td></tr></table>",
            "<table><tr><td>a</td>x</tr></table>",
            "<table><tr><td>a</td></tr>x</table>",
        ] {
            assert_eq!(html_table(between), None, "{between}");
            assert!(html_table(&between.replace('x', "\n  ")).is_some());
        }
        assert_eq!(html_table("</table><table>"), None);
    }

    #[test]
    fn record_nesting_is_bounded() {
        let deep = "{".repeat(100_000);
        let fields = record_fields(&deep);
        let mut out = Vec::new();
        fields.iter().for_each(|f| leaves(f, &mut out));
        // The braces past the limit are text.
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0.len(), 100_000 - MAX_RECORD_DEPTH);
    }

    #[test]
    fn records() {
        let t = |s: &str| Field::Text(s.into(), None);
        let p = |s: &str, port: &str| Field::Text(s.into(), Some(port.into()));
        assert_eq!(record_fields("a|b|c"), [t("a"), t("b"), t("c")]);
        // Braces around the whole label are a group, which turns the fields.
        assert_eq!(record_fields("{a|b}"), [Field::Group(vec![t("a"), t("b")])]);
        assert_eq!(
            record_fields("<f0> left|{<f1> mid\\|dle|x}|right"),
            [
                p("left", "f0"),
                Field::Group(vec![p("mid|dle", "f1"), t("x")]),
                t("right")
            ]
        );
        // A blank port name is none; the last of two names wins.
        assert_eq!(record_fields("< > a|<x><y> b"), [t("a"), p("b", "y")]);
    }

    #[test]
    fn colors() {
        assert_eq!(color("red"), Some(Color::rgb(0xff0000)));
        assert_eq!(color("LightGrey"), Some(Color::rgb(0xd3d3d3)));
        assert_eq!(color("gray50"), Some(Color::rgb(0x7f7f7f)));
        assert_eq!(color("/x11/navy"), Some(Color::rgb(0x000080)));
        assert_eq!(color("green"), Some(Color::rgb(0x00ff00)));
        assert_eq!(color("/svg/green"), Some(Color::rgb(0x008000)));
        assert_eq!(
            color("#ff000080"),
            Some(Color::rgb(0xff0000).with_alpha(0x80))
        );
        assert_eq!(color("red:blue"), Some(Color::rgb(0xff0000)));
        assert_eq!(color("0.0 1.0 1.0"), Some(Color::rgb(0xff0000)));
        assert_eq!(color("0.6667,1,1"), Some(Color::rgb(0x0000ff)));
        assert_eq!(color("teal"), Some(Color::rgb(0x008080)));
        assert_eq!(color("/blues9/3"), None);
        assert_eq!(color("nope"), None);
        // The X11 table is sorted for binary search.
        assert!(X11.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn arrows() {
        assert_eq!(arrow("normal"), Some(Some(Arrow::Point)));
        assert_eq!(arrow("empty"), Some(Some(Arrow::Triangle)));
        assert_eq!(arrow("odiamond"), Some(Some(Arrow::HollowDiamond)));
        assert_eq!(arrow("inv"), Some(Some(Arrow::Inverted)));
        assert_eq!(arrow("invodot"), Some(Some(Arrow::Inverted)));
        assert_eq!(arrow("oinv"), Some(Some(Arrow::HollowInverted)));
        assert_eq!(arrow("invempty"), Some(Some(Arrow::HollowInverted)));
        assert_eq!(arrow("dot"), Some(Some(Arrow::Circle)));
        assert_eq!(arrow("odot"), Some(Some(Arrow::HollowCircle)));
        assert_eq!(arrow("crow"), Some(Some(Arrow::OneMany)));
        assert_eq!(arrow("tee"), Some(Some(Arrow::Tee)));
        assert_eq!(arrow("box"), Some(Some(Arrow::Square)));
        assert_eq!(arrow("obox"), Some(Some(Arrow::HollowSquare)));
        assert_eq!(arrow("olbox"), Some(Some(Arrow::HollowSquare)));
        assert_eq!(arrow("lvee"), Some(Some(Arrow::Point)));
        assert_eq!(arrow("none"), Some(None));
        assert_eq!(arrow("open"), Some(Some(Arrow::Point)));
        assert_eq!(arrow("bogus"), None);
    }
}
