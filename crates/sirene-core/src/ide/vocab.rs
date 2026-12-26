//! The words completion offers and hover describes (LSP-2, LSP-3), each with a one-line detail.
//! A test checks every Mermaid keyword against its type's spec.

use crate::diagram::Kind;

/// A word and what it does.
pub(super) type Word = (&'static str, &'static str);

const ACC: [Word; 2] = [
    ("accTitle", "Accessible title: `accTitle: text`"),
    (
        "accDescr",
        "Accessible description: `accDescr: text` or `accDescr { ... }`",
    ),
];

const TITLE: Word = ("title", "The diagram's title: `title text`");

const FLOWCHART: &[Word] = &[
    (
        "subgraph",
        "A group of nodes up to `end`: `subgraph id [title]`",
    ),
    ("end", "Ends a `subgraph`"),
    (
        "direction",
        "A subgraph's direction: `TB`, `BT`, `LR`, or `RL`",
    ),
    (
        "classDef",
        "Defines a class of styles: `classDef name fill:#f9f,stroke:#333`",
    ),
    ("class", "Gives nodes a class: `class a,b name`"),
    ("style", "Styles one node: `style id fill:#f9f`"),
    (
        "linkStyle",
        "Styles edges by index: `linkStyle 0,1 stroke:red`",
    ),
    (
        "click",
        "A link or callback on a node: `click id href \"url\"`",
    ),
    ACC[0],
    ACC[1],
];

const SEQUENCE: &[Word] = &[
    (
        "participant",
        "Declares a participant: `participant A as Alice`",
    ),
    (
        "actor",
        "Declares an actor, drawn as a stick figure: `actor A as Alice`",
    ),
    (
        "create",
        "Creates a participant at the next message: `create participant B`",
    ),
    (
        "destroy",
        "Destroys a participant after the next message: `destroy B`",
    ),
    ("box", "Groups participants up to `end`: `box Aqua Team`"),
    ("end", "Ends a `box` or a block"),
    ("activate", "Starts an activation bar: `activate A`"),
    ("deactivate", "Ends an activation bar: `deactivate A`"),
    (
        "autonumber",
        "Numbers the messages: `autonumber`, `autonumber 10 5`, `autonumber off`",
    ),
    (
        "Note",
        "A note: `Note right of A: text`, `Note over A,B: text`",
    ),
    ("loop", "Repeats messages up to `end`: `loop every minute`"),
    (
        "alt",
        "Alternatives up to `end`, split by `else`: `alt success`",
    ),
    ("else", "The next alternative of an `alt`"),
    ("opt", "Optional messages up to `end`: `opt extra`"),
    (
        "par",
        "Parallel messages up to `end`, split by `and`: `par Alice to Bob`",
    ),
    ("and", "The next branch of a `par`"),
    (
        "critical",
        "A critical region up to `end`, with `option` branches",
    ),
    ("option", "A branch of a `critical` region"),
    (
        "break",
        "Stops the sequence, up to `end`: `break when failed`",
    ),
    (
        "rect",
        "Highlights messages up to `end`: `rect rgb(191, 223, 255)`",
    ),
    (
        "link",
        "A link on a participant's menu: `link A: Docs @ https://...`",
    ),
    ("links", "Links on a participant's menu as JSON"),
    TITLE,
    ACC[0],
    ACC[1],
];

const STATE: &[Word] = &[
    (
        "state",
        "Declares a state: `state \"Long name\" as s1`, `state s1 { ... }`, `state f <<fork>>`",
    ),
    (
        "note",
        "A note: `note right of s1 : text`, or a block up to `end note`",
    ),
    ("end", "Ends a note block: `end note`"),
    ("direction", "The direction: `TB`, `BT`, `LR`, or `RL`"),
    (
        "classDef",
        "Defines a class of styles: `classDef name fill:#f9f`",
    ),
    ("class", "Gives states a class: `class s1,s2 name`"),
    ("style", "Styles one state: `style s1 fill:#f9f`"),
    ("click", "A link on a state: `click s1 href \"url\"`"),
    ACC[0],
    ACC[1],
];

const CLASS: &[Word] = &[
    (
        "class",
        "Declares a class: `class Animal`, `class Animal { +name }`",
    ),
    (
        "namespace",
        "Groups classes up to `}`: `namespace Zoo { ... }`",
    ),
    (
        "note",
        "A note: `note \"text\"`, `note for Animal \"text\"`",
    ),
    ("direction", "The direction: `TB`, `BT`, `LR`, or `RL`"),
    (
        "classDef",
        "Defines a class of styles: `classDef name fill:#f9f`",
    ),
    (
        "cssClass",
        "Gives classes a style class: `cssClass \"A,B\" name`",
    ),
    ("style", "Styles one class: `style Animal fill:#f9f`"),
    ("click", "A link or callback on a class"),
    (
        "callback",
        "A callback on a class: `callback Animal \"fn\"`",
    ),
    ("link", "A link on a class: `link Animal \"url\"`"),
    ACC[0],
    ACC[1],
];

const ER: &[Word] = &[
    ("direction", "The direction: `TB`, `BT`, `LR`, or `RL`"),
    (
        "classDef",
        "Defines a class of styles: `classDef name fill:#f9f`",
    ),
    ("class", "Gives entities a class: `class A,B name`"),
    ("style", "Styles one entity: `style A fill:#f9f`"),
    (
        "subgraph",
        "A group of entities up to `end`: `subgraph id [title]`",
    ),
    ("end", "Ends a `subgraph`"),
    ACC[0],
    ACC[1],
];

const GIT: &[Word] = &[
    (
        "commit",
        "A commit: `commit id: \"a\" tag: \"v1\" type: HIGHLIGHT`",
    ),
    (
        "branch",
        "Creates a branch and checks it out: `branch develop order: 1`",
    ),
    ("checkout", "Switches to a branch: `checkout main`"),
    ("switch", "Switches to a branch: `switch main`"),
    (
        "merge",
        "Merges a branch into this one: `merge develop tag: \"v2\"`",
    ),
    (
        "cherry-pick",
        "Copies a commit onto this branch: `cherry-pick id: \"a\"`",
    ),
    ACC[0],
    ACC[1],
];

const TIMELINE: &[Word] = &[
    TITLE,
    ("section", "Starts a section of periods: `section 2020s`"),
];

const PIE: &[Word] = &[
    TITLE,
    ("showData", "Shows each slice's value after its label"),
    ACC[0],
    ACC[1],
];

const GANTT: &[Word] = &[
    TITLE,
    (
        "dateFormat",
        "How task dates are written: `dateFormat YYYY-MM-DD`",
    ),
    ("axisFormat", "How the axis shows dates: `axisFormat %m/%d`"),
    (
        "tickInterval",
        "The axis tick interval: `tickInterval 1week`",
    ),
    (
        "excludes",
        "Days tasks skip: `excludes weekends`, `excludes 2024-01-01`",
    ),
    (
        "includes",
        "Days counted despite `excludes`: `includes 2024-01-06`",
    ),
    (
        "todayMarker",
        "The today line: `todayMarker off` or a style",
    ),
    ("weekday", "The first day of the week: `weekday monday`"),
    ("weekend", "The weekend's first day: `weekend friday`"),
    ("section", "Starts a section of tasks: `section Build`"),
    (
        "displayMode",
        "`displayMode compact` puts tasks on shared rows",
    ),
    ("topAxis", "Draws the axis at the top too"),
    ("inclusiveEndDates", "Makes end dates part of their task"),
    (
        "click",
        "A link or callback on a task: `click t1 href \"url\"`",
    ),
    ACC[0],
    ACC[1],
];

const JOURNEY: &[Word] = &[
    TITLE,
    ("section", "Starts a section of tasks: `section Morning`"),
    ACC[0],
    ACC[1],
];

const QUADRANT: &[Word] = &[
    TITLE,
    ("x-axis", "The x axis: `x-axis Low --> High`"),
    ("y-axis", "The y axis: `y-axis Low --> High`"),
    ("quadrant-1", "The top right quadrant's label"),
    ("quadrant-2", "The top left quadrant's label"),
    ("quadrant-3", "The bottom left quadrant's label"),
    ("quadrant-4", "The bottom right quadrant's label"),
    (
        "classDef",
        "Defines a class of point styles: `classDef c color:#f00`",
    ),
    ACC[0],
    ACC[1],
];

const XYCHART: &[Word] = &[
    TITLE,
    (
        "x-axis",
        "The x axis: `x-axis [jan, feb]` or `x-axis 0 --> 10`",
    ),
    ("y-axis", "The y axis: `y-axis \"Revenue\" 0 --> 100`"),
    ("bar", "A bar series: `bar [1, 2, 3]`"),
    ("line", "A line series: `line [1, 2, 3]`"),
    ACC[0],
    ACC[1],
];

const REQUIREMENT: &[Word] = &[
    (
        "requirement",
        "A requirement: `requirement r1 { id: 1 ... }`",
    ),
    ("functionalRequirement", "A functional requirement block"),
    ("interfaceRequirement", "An interface requirement block"),
    ("performanceRequirement", "A performance requirement block"),
    ("physicalRequirement", "A physical requirement block"),
    ("designConstraint", "A design constraint block"),
    ("element", "An element: `element e1 { type: simulation }`"),
    ("id", "A requirement's id: `id: 1.1`"),
    ("text", "A requirement's text: `text: the system shall ...`"),
    ("risk", "A requirement's risk: `low`, `medium`, or `high`"),
    (
        "verifymethod",
        "How it is verified: `analysis`, `inspection`, `test`, or `demonstration`",
    ),
    ("type", "An element's type: `type: simulation`"),
    ("docref", "An element's document reference: `docref: path`"),
    ("direction", "The direction: `TB`, `BT`, `LR`, or `RL`"),
    (
        "classDef",
        "Defines a class of styles: `classDef name fill:#f9f`",
    ),
    ("class", "Gives elements a class: `class r1 name`"),
    ("style", "Styles one element: `style r1 fill:#f9f`"),
    ACC[0],
    ACC[1],
];

const PACKET: &[Word] = &[TITLE, ACC[0], ACC[1]];

const RADAR: &[Word] = &[
    ("axis", "Axes: `axis a[\"Speed\"], b, c`"),
    ("curve", "A curve: `curve x[\"Alice\"]{1, 2, 3}`"),
    (
        "showLegend",
        "Shows or hides the legend: `showLegend false`",
    ),
    ("max", "The largest value: `max 5`"),
    ("min", "The smallest value: `min 0`"),
    (
        "graticule",
        "The grid's shape: `graticule circle` or `polygon`",
    ),
    ("ticks", "The number of grid rings: `ticks 5`"),
    TITLE,
    ACC[0],
    ACC[1],
];

const TREEMAP: &[Word] = &[
    (
        "classDef",
        "Defines a class of styles: `classDef c fill:#f9f`",
    ),
    TITLE,
    ACC[0],
    ACC[1],
];

const BLOCK: &[Word] = &[
    (
        "columns",
        "The number of columns: `columns 3` or `columns auto`",
    ),
    ("space", "An empty cell: `space` or `space:2`"),
    (
        "block",
        "A group of blocks up to `end`: `block:id[\"label\"]`",
    ),
    ("end", "Ends a `block` group"),
    (
        "classDef",
        "Defines a class of styles: `classDef name fill:#f9f`",
    ),
    ("class", "Gives blocks a class: `class a,b name`"),
    ("style", "Styles one block: `style a fill:#f9f`"),
    ACC[0],
    ACC[1],
];

const ARCHITECTURE: &[Word] = &[
    ("group", "A group: `group id(cloud)[Label] in parent`"),
    (
        "service",
        "A service: `service id(database)[Label] in group`",
    ),
    ("junction", "A junction: `junction id in group`"),
    (
        "align",
        "Aligns items: `align row a b` or `align column a b`",
    ),
    TITLE,
    ACC[0],
    ACC[1],
];

const C4: &[Word] = &[
    (
        "Person",
        "A person: `Person(alias, \"Label\", \"Description\")`",
    ),
    ("Person_Ext", "An external person"),
    (
        "System",
        "A system: `System(alias, \"Label\", \"Description\")`",
    ),
    ("System_Ext", "An external system"),
    ("SystemDb", "A system drawn as a database"),
    ("SystemQueue", "A system drawn as a queue"),
    (
        "Container",
        "A container: `Container(alias, \"Label\", \"Technology\", \"Description\")`",
    ),
    ("ContainerDb", "A container drawn as a database"),
    ("ContainerQueue", "A container drawn as a queue"),
    (
        "Component",
        "A component: `Component(alias, \"Label\", \"Technology\", \"Description\")`",
    ),
    (
        "Boundary",
        "A boundary up to `}`: `Boundary(alias, \"Label\") { ... }`",
    ),
    ("Enterprise_Boundary", "An enterprise boundary up to `}`"),
    ("System_Boundary", "A system boundary up to `}`"),
    ("Container_Boundary", "A container boundary up to `}`"),
    ("Deployment_Node", "A deployment node up to `}`"),
    (
        "Rel",
        "A relation: `Rel(from, to, \"Label\", \"Technology\")`",
    ),
    ("BiRel", "A relation both ways"),
    ("Rel_U", "A relation drawn upward"),
    ("Rel_D", "A relation drawn downward"),
    ("Rel_L", "A relation drawn to the left"),
    ("Rel_R", "A relation drawn to the right"),
    (
        "UpdateElementStyle",
        "Restyles an element: `UpdateElementStyle(alias, $bgColor=\"red\")`",
    ),
    (
        "UpdateRelStyle",
        "Restyles a relation: `UpdateRelStyle(from, to, $lineColor=\"red\")`",
    ),
    (
        "UpdateLayoutConfig",
        "Sets `$c4ShapeInRow` and `$c4BoundaryInRow`",
    ),
    TITLE,
];

const ZENUML: &[Word] = &[
    TITLE,
    ("@Actor", "Declares an actor: `@Actor Alice`"),
    ("@Database", "Declares a database participant"),
    ("@Boundary", "Declares a boundary participant"),
    ("@Control", "Declares a control participant"),
    ("@Entity", "Declares an entity participant"),
    ("@Collections", "Declares a collections participant"),
    ("@Queue", "Declares a queue participant"),
    ("if", "A condition: `if(x) { ... } else { ... }`"),
    ("else", "The other branch of an `if`"),
    ("while", "A loop: `while(x) { ... }`"),
    ("for", "A loop: `for(x) { ... }`"),
    ("forEach", "A loop: `forEach(x) { ... }`"),
    ("loop", "A loop: `loop(x) { ... }`"),
    ("opt", "Optional messages: `opt { ... }`"),
    ("par", "Parallel messages: `par { ... }`"),
    (
        "try",
        "A try block: `try { ... } catch(e) { ... } finally { ... }`",
    ),
    ("catch", "Handles a `try`"),
    ("finally", "Ends a `try`"),
    ("return", "Returns from the current call: `return result`"),
    ("new", "Creates a participant: `a = new A()`"),
];

const INFO: &[Word] = &[
    ("showInfo", "Shows the version information"),
    TITLE,
    ACC[0],
    ACC[1],
];

const VENN: &[Word] = &[
    TITLE,
    ("set", "A set: `set a[\"Label\"]:10`"),
    ("union", "The overlap of sets: `union a,b[\"Label\"]`"),
    ("text", "Text in a region: `text sets a,b[\"Label\"]`"),
    ("style", "Styles sets: `style a fill:#f9f`"),
];

const WARDLEY: &[Word] = &[
    TITLE,
    ("size", "The map's size: `size [1100, 800]`"),
    (
        "evolution",
        "The evolution axis labels: `evolution Genesis -> Custom -> Product -> Commodity`",
    ),
    ("anchor", "An anchor: `anchor Business [0.95, 0.63]`"),
    ("component", "A component: `component Kettle [0.45, 0.57]`"),
    ("evolve", "Evolves a component: `evolve Kettle 0.62`"),
    (
        "pipeline",
        "A pipeline of a component: `pipeline Kettle { ... }`",
    ),
    ("note", "A note: `note text [0.23, 0.33]`"),
    (
        "annotations",
        "Where the annotation list goes: `annotations [0.97, 0.02]`",
    ),
    (
        "annotation",
        "An annotation: `annotation 1,[0.48, 0.85] text`",
    ),
    (
        "accelerator",
        "An accelerator: `accelerator name [0.4, 0.5]`",
    ),
    (
        "deaccelerator",
        "A deaccelerator: `deaccelerator name [0.4, 0.5]`",
    ),
];

const TREEVIEW: &[Word] = &[TITLE, ACC[0], ACC[1]];

const USECASE: &[Word] = &[
    ("actor", "Declares actors: `actor a, b`"),
    (
        "systemBoundary",
        "A system boundary up to `end`: `systemBoundary Shop`",
    ),
    ("end", "Ends a `systemBoundary`"),
    ("note", "A note: `note for id text`"),
    ("json", "A JSON table: `json id@{ ... }`"),
    (
        "classDef",
        "Defines a class of styles: `classDef name fill:#f9f`",
    ),
    ("class", "Gives elements a class: `class a,b name`"),
    ("style", "Styles one element: `style id fill:#f9f`"),
    ("direction", "The direction: `TB`, `BT`, `LR`, or `RL`"),
    ACC[0],
    ACC[1],
];

const RAILROAD: &[Word] = &[TITLE, ACC[0], ACC[1]];

const CYNEFIN: &[Word] = &[
    TITLE,
    (
        "complex",
        "Items in the complex domain: `complex \"item\" \"item\"`",
    ),
    ("complicated", "Items in the complicated domain"),
    ("clear", "Items in the clear domain"),
    ("chaotic", "Items in the chaotic domain"),
    ("confusion", "Items in the confusion domain"),
    ACC[0],
    ACC[1],
];

const EVENTMODEL: &[Word] = &[
    TITLE,
    ("tf", "A time frame: `tf 01 evt Name`"),
    ("timeframe", "A time frame: `timeframe 01 evt Name`"),
    ("rf", "A reset frame: `rf 02 ui Screen`"),
    ("resetframe", "A reset frame: `resetframe 02 ui Screen`"),
    ("data", "A data block: `data Name {`"),
    ("note", "A note block: `note 01 {`"),
    ("entity", "An entity: `entity Name`"),
    ("gwt", "Given, when, then: `gwt 01 given evt A then evt B`"),
    ACC[0],
    ACC[1],
];

/// The statement keywords of a Mermaid diagram type.
pub(super) fn keywords(kind: Kind) -> &'static [Word] {
    match kind {
        Kind::Flowchart | Kind::Swimlane | Kind::Agentflow => FLOWCHART,
        Kind::Sequence => SEQUENCE,
        Kind::State => STATE,
        Kind::Class => CLASS,
        Kind::Er => ER,
        Kind::Git => GIT,
        Kind::Timeline => TIMELINE,
        Kind::Pie => PIE,
        Kind::Gantt => GANTT,
        Kind::Journey => JOURNEY,
        Kind::Quadrant => QUADRANT,
        Kind::XyChart => XYCHART,
        Kind::Requirement => REQUIREMENT,
        Kind::Packet => PACKET,
        Kind::Radar => RADAR,
        Kind::Treemap => TREEMAP,
        Kind::Block => BLOCK,
        Kind::Architecture => ARCHITECTURE,
        Kind::C4 => C4,
        Kind::ZenUml => ZENUML,
        Kind::Info => INFO,
        Kind::Venn => VENN,
        Kind::Wardley => WARDLEY,
        Kind::TreeView => TREEVIEW,
        Kind::UseCase => USECASE,
        Kind::Railroad => RAILROAD,
        Kind::Cynefin => CYNEFIN,
        Kind::EventModel => EVENTMODEL,
        Kind::Mindmap
        | Kind::Kanban
        | Kind::Sankey
        | Kind::Ishikawa
        | Kind::Dot
        | Kind::PlantUml
        | Kind::Latex
        | Kind::Visio => &[],
    }
}

/// The spec that documents a Mermaid type's syntax, for checking the keywords.
#[cfg(test)]
pub(super) fn spec(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::Flowchart | Kind::Swimlane | Kind::Agentflow => "flowchart-parser",
        Kind::Sequence => "mermaid-sequence-diagrams",
        Kind::State => "mermaid-state-diagrams",
        Kind::Class => "mermaid-class-diagrams",
        Kind::Er => "mermaid-er-diagrams",
        Kind::Git => "mermaid-git-graphs",
        Kind::Timeline => "mermaid-timelines",
        Kind::Pie => "mermaid-pie-charts",
        Kind::Gantt => "mermaid-gantt-charts",
        Kind::Journey => "mermaid-journeys",
        Kind::Quadrant => "mermaid-quadrant-charts",
        Kind::XyChart => "mermaid-xy-charts",
        Kind::Requirement => "mermaid-requirement-diagrams",
        Kind::Packet => "mermaid-packet-diagrams",
        Kind::Radar => "mermaid-radar-charts",
        Kind::Treemap => "mermaid-treemaps",
        Kind::Block => "mermaid-block-diagrams",
        Kind::Architecture => "mermaid-architecture-diagrams",
        Kind::C4 => "mermaid-c4-diagrams",
        Kind::ZenUml => "mermaid-zenuml-diagrams",
        Kind::Info => "mermaid-info-diagrams",
        Kind::Venn => "mermaid-venn-diagrams",
        Kind::Wardley => "mermaid-wardley-maps",
        Kind::TreeView => "mermaid-tree-views",
        Kind::UseCase => "mermaid-use-case-diagrams",
        Kind::Railroad => "mermaid-railroad-diagrams",
        Kind::Cynefin => "mermaid-cynefin-diagrams",
        Kind::EventModel => "mermaid-event-modeling-diagrams",
        _ => return None,
    })
}

/// DOT's statement keywords, and the header words.
pub(super) const DOT_KEYWORDS: &[Word] = &[
    (
        "node",
        "Default attributes for the nodes after it: `node [shape=box]`",
    ),
    (
        "edge",
        "Default attributes for the edges after it: `edge [color=red]`",
    ),
    ("graph", "Attributes of the graph: `graph [rankdir=LR]`"),
    (
        "subgraph",
        "A subgraph, a cluster when its name starts with `cluster`: `subgraph cluster_a { ... }`",
    ),
];

pub(super) const DOT_HEADERS: &[Word] = &[
    ("digraph", "A directed graph: `digraph G { a -> b }`"),
    ("graph", "An undirected graph: `graph G { a -- b }`"),
    (
        "strict",
        "A graph without repeated edges: `strict digraph G { ... }`",
    ),
];

/// The directions a flowchart or `direction` statement takes.
pub(super) const DIRECTIONS: &[Word] = &[
    ("TB", "Top to bottom"),
    ("TD", "Top down, the same as `TB`"),
    ("BT", "Bottom to top"),
    ("LR", "Left to right"),
    ("RL", "Right to left"),
];

/// Whether a Mermaid type's header takes a direction after it (`flowchart LR`).
pub(super) fn takes_direction(kind: Kind) -> bool {
    matches!(kind, Kind::Flowchart | Kind::Swimlane | Kind::Agentflow)
}

/// What a DOT attribute applies to, in the order graph, cluster, node, edge.
pub(super) fn dot_targets(name: &str) -> Vec<&'static str> {
    use crate::dot::lower::{EDGE_ATTRS, GRAPH_ATTRS, NODE_ATTRS};
    let mut out = Vec::new();
    if GRAPH_ATTRS.contains(&name) {
        out.push("graph");
    }
    if name == "rank" {
        out.push("subgraph");
    }
    if NODE_ATTRS.contains(&name) {
        out.push("node");
    }
    if EDGE_ATTRS.contains(&name) {
        out.push("edge");
    }
    out
}

/// What a DOT attribute does.
pub(super) fn dot_attribute(name: &str) -> Option<&'static str> {
    Some(match name {
        "label" => "The text drawn: `label=\"text\"`, or an HTML label `label=<...>`",
        "shape" => "A node's shape: `box`, `ellipse`, `circle`, `diamond`, `record`, ...",
        "sides" => "How many sides a `polygon` node has",
        "style" => {
            "Comma-separated styles: `filled`, `rounded`, `dashed`, `dotted`, `bold`, `invis`"
        }
        "color" => "The line color, an X11 name or `#rrggbb`",
        "fillcolor" => "The fill color, with `style=filled`",
        "fontcolor" => "The text color",
        "pencolor" => "A cluster's border color",
        "bgcolor" => "The background color of the graph or a cluster",
        "penwidth" => "The line width in points",
        "rankdir" => "The direction ranks run: `TB`, `LR`, `BT`, or `RL`",
        "compound" => "Lets edges end at clusters, with `lhead` and `ltail`",
        "ordering" => "Keeps edges in input order: `out` or `in`",
        "group" => "Nodes of a group are kept in a straight line",
        "xlabel" => "Text beside a node, or the text of an edge without a `label`",
        "cluster" => "Whether a subgraph is a cluster whatever its name: `true` or `false`",
        "peripheries" => "How many outlines: `2` for a double border, `0` for none",
        "headlabel" => "Text at an edge's head",
        "taillabel" => "Text at an edge's tail",
        "arrowhead" => {
            "The marker at an edge's head: `normal`, `vee`, `dot`, `diamond`, `none`, ..."
        }
        "arrowtail" => "The marker at an edge's tail, drawn with `dir=back` or `both`",
        "dir" => "Which ends have arrows: `forward`, `back`, `both`, or `none`",
        "minlen" => "The least number of ranks an edge spans",
        "constraint" => "Whether the edge ranks its ends: `true` or `false`",
        "lhead" => "The cluster an edge ends at, with `compound=true`",
        "ltail" => "The cluster an edge starts at, with `compound=true`",
        "headport" => "Where on its head an edge ends: a compass point such as `n` or `se`",
        "tailport" => "Where on its tail an edge starts: a compass point such as `s` or `nw`",
        "rank" => "Ranks a subgraph's nodes together: `same`, `min`, `max`, `source`, `sink`",
        "URL" | "href" => "The link of a node, edge, or cluster, in SVG and PDF files",
        "target" => "Where the link opens: `_self`, `_blank`, `_parent`, or `_top`",
        "tooltip" => "Text shown when the pointer rests on a link",
        "edgeURL" | "edgehref" => "An edge's link, when it has no `URL`",
        "edgetarget" => "Where the `edgeURL` link opens",
        "edgetooltip" => "Text shown when the pointer rests on the `edgeURL` link",
        "labelURL" | "labelhref" => "An edge's link, when it has no `URL` or `edgeURL`",
        "labeltarget" => "Where the `labelURL` link opens",
        "labeltooltip" => "Text shown when the pointer rests on the `labelURL` link",
        _ => return None,
    })
}

/// The values a DOT attribute takes, when they are a fixed list.
pub(super) fn dot_values(name: &str) -> &'static [&'static str] {
    match name {
        "shape" => &[
            "box",
            "rect",
            "rectangle",
            "square",
            "ellipse",
            "oval",
            "circle",
            "doublecircle",
            "point",
            "diamond",
            "record",
            "mrecord",
            "plaintext",
            "plain",
            "none",
            "underline",
            "cylinder",
            "hexagon",
            "octagon",
            "doubleoctagon",
            "tripleoctagon",
            "septagon",
            "pentagon",
            "parallelogram",
            "trapezium",
            "invtrapezium",
            "triangle",
            "invtriangle",
            "note",
            "tab",
            "folder",
            "box3d",
            "component",
            "cds",
            "star",
            "egg",
            "msquare",
            "mcircle",
            "mdiamond",
            "house",
            "invhouse",
            "polygon",
        ],
        "rankdir" => &["TB", "LR", "BT", "RL"],
        "style" => &[
            "filled", "rounded", "dashed", "dotted", "bold", "solid", "invis",
        ],
        "dir" => &["forward", "back", "both", "none"],
        "arrowhead" | "arrowtail" => &[
            "normal", "vee", "inv", "dot", "odot", "diamond", "odiamond", "box", "obox", "tee",
            "crow", "curve", "icurve", "empty", "invempty", "open", "halfopen", "none",
        ],
        "rank" => &["same", "min", "max", "source", "sink"],
        "ordering" => &["out", "in"],
        "compound" | "constraint" => &["true", "false"],
        "headport" | "tailport" => &["n", "ne", "e", "se", "s", "sw", "w", "nw", "c"],
        _ => &[],
    }
}

/// Whether a DOT attribute takes a color.
pub(super) fn dot_color(name: &str) -> bool {
    matches!(
        name,
        "color" | "fillcolor" | "fontcolor" | "pencolor" | "bgcolor"
    )
}

/// The PlantUML preprocessor directives sirene runs (PPRE-*), without the `!`.
pub(super) const PLANTUML_DIRECTIVES: &[Word] = &[
    (
        "define",
        "A macro: `!define NAME value` or `!define F(x) x`",
    ),
    (
        "definelong",
        "A macro of several lines, up to `!enddefinelong`",
    ),
    ("enddefinelong", "Ends `!definelong`"),
    ("undef", "Removes a macro: `!undef NAME`"),
    ("if", "A condition up to `!endif`: `!if $x == 1`"),
    ("ifdef", "Up to `!endif` when a name is defined"),
    ("ifndef", "Up to `!endif` when a name is not defined"),
    ("elseif", "The next condition of an `!if`"),
    ("else", "The other branch of an `!if`"),
    ("endif", "Ends an `!if`"),
    ("while", "A loop up to `!endwhile`: `!while $i < 3`"),
    ("endwhile", "Ends a `!while`"),
    (
        "function",
        "A function up to `!endfunction`: `!function $f($x)`",
    ),
    ("endfunction", "Ends a `!function`"),
    (
        "procedure",
        "A procedure up to `!endprocedure`: `!procedure $p($x)`",
    ),
    ("endprocedure", "Ends a `!procedure`"),
    ("return", "Returns a function's value: `!return $x + 1`"),
    (
        "include",
        "Includes the C4 library, `!include <C4/C4_Container>`, or a `@startdef` block, `!include !ID`",
    ),
    ("includedef", "Includes only a file's definitions"),
    ("theme", "A theme: `!theme plain`"),
];

/// The PlantUML builtin functions sirene runs, without the `%`.
pub(super) const PLANTUML_BUILTINS: &[Word] = &[
    ("strlen", "The length of a string: `%strlen(\"abc\")`"),
    ("substr", "Part of a string: `%substr(\"abcdef\", 1, 3)`"),
    ("upper", "A string in upper case"),
    ("lower", "A string in lower case"),
    ("string", "A value as a string"),
    ("intval", "A string as an integer"),
    ("newline", "A line break"),
    ("n", "A line break, as `%newline()`"),
    ("breakline", "A line break, as `%newline()`"),
    (
        "strpos",
        "Where a string holds another, from 0, or -1: `%strpos(\"abc\", \"c\")`",
    ),
    ("chr", "The character with a code: `%chr(65)`"),
    ("ord", "The code of a string's first character"),
    ("mod", "The remainder of a division: `%mod(7, 4)`"),
    ("dec2hex", "An integer in hexadecimal"),
    ("hex2dec", "A hexadecimal string as an integer"),
    ("boolval", "A value as a boolean"),
    ("not", "The negation of a boolean"),
    ("true", "The boolean true"),
    ("false", "The boolean false"),
    (
        "variable_exists",
        "Whether a variable is defined: `%variable_exists(\"$x\")`",
    ),
    ("function_exists", "Whether a function is defined"),
];
