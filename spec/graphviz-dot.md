# Graphviz DOT

DOT files lowered to the graph model (LANGS-2) and laid out by sirene's layered layout, which is
in the family of Graphviz's `dot` engine but not identical to it (`sirene_core::dot`). Reference:
<https://graphviz.org/doc/info/lang.html> and <https://graphviz.org/doc/info/attrs.html>. Tests:
unit tests in `crates/sirene-core/src/dot/`, the fixture corpus in
`crates/sirene-core/tests/fixtures/dot/` with `crates/sirene-core/tests/dot.rs`, the property
tests in `crates/sirene-core/tests/dot_props.rs`, and `dot_graphs` in
`crates/sirene/tests/cli.rs`.

## DOT-1 Grammar

The whole DOT grammar: `strict`, `graph` and `digraph`, an optional graph ID, node, edge, and
attribute statements, `a = b` graph attributes, attribute lists `[k=v, ...]` (`,` and `;`
separators, repeated lists), edge chains `a -> b -> c`, subgraphs as edge endpoints
(`a -> {b c}`), anonymous and named subgraphs, IDs (names, numerals, double-quoted strings with
`+` concatenation and `\` line continuation, HTML strings `<...>`), `//` and `/* */` comments, and
lines starting with `#`. Keywords are case-insensitive. `->` in a `graph` and `--` in a `digraph`
are errors. Only the first graph in a file is drawn; each later one is a warning. Subgraphs nest
64 deep (LANGS-8); a deeper one is an error and is skipped up to its closing brace, so no source
overflows the stack. An unclosed block is one error, on its `{`, however many blocks are open,
and an unclosed string or comment is one, on its opener. An attribute list without its `]` ends
before the next statement (a name followed by `->`, `--`, or `[`), with an error on its `[`.
Mermaid's `-->`, `=>`, a name such as `my-node`, `a.b`, or `src/x` without its quotes, and `,`
between nodes are errors that name the fix, and the statement is read as it was meant. (`a-1` is
the two nodes `a` and `-1`, as in Graphviz.)

## DOT-2 Model

- Nodes are nodes in first-mention order, with their `label` (default `\N`, the ID). `\n`, `\l`,
  and `\r` break lines; `\N`, `\G`, `\E`, `\T`, and `\H` are the node, graph, edge, tail, and head
  names, whose own escapes are read too (the node `"a\nb"` is labeled on two lines); `\\` is a
  backslash. HTML entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&nbsp;`, `&#NNN;`, and
  `&#xHH;`) are decoded after the names are put in and before the line breaks are read; an
  unknown one is text.
- Edges are edges; a `digraph` edge has an arrow at its head, a `graph` edge none, and `dir`,
  `arrowhead`, and `arrowtail` change that. An edge to a subgraph joins every node in it.
- An edge end's compass point (`a:e`, `a:p:sw`; `n`, `ne`, `e`, `se`, `s`, `sw`, `w`, `nw` in any
  case) moves the end toward that end of the node side it joins (LAYOUT-7); the side itself
  does not change, so `a:n` in a top-down graph still leaves `a` from the bottom. `c` and `_`
  are none, and another name is a warning. A record port (`a:p`, `a:p:sw`, named `<p>` in the
  record's label; `a:x` names a port before a compass point) joins the middle of its field, on
  the side of the record the edge comes to (LAYOUT-7). A table's port (`PORT`) joins its row
  when `rankdir` is LR or RL; in a top-down graph it is a warning and joins the node, as is a
  name the record or table lacks. An end clipped to a cluster (`lhead`, `ltail`) drops its
  record port. A port on a node statement is ignored.
- A subgraph whose name starts with `cluster` (any case), or whose body sets `cluster` to true (a
  boolean as for `constraint`), is a cluster titled by its `label`,
  nested as in the source; a node is a member of the innermost cluster it is mentioned in, and of
  the first of two clusters that do not nest. Other subgraphs only scope defaults. A cluster named
  as a node is renamed with a trailing `_`, since the graph model names both from one set. A
  cluster starts with the graph attributes (`a=b` or `graph [...]`) set in the scopes around it
  before it, as Graphviz does: a root `label` before a cluster also titles the cluster.
- `node [...]` and `edge [...]` defaults apply to later statements in their scope, as Graphviz
  does; a node takes the defaults in effect where it is first mentioned.
- `strict` merges repeated edges (either direction in a `graph`), combining their attributes.
- A subgraph's `rank=same`, set anywhere in it, puts every node mentioned in it, edges and nested
  subgraphs included, in one rank (LAYOUT-4). As in Graphviz, nodes in different clusters do
  not share a rank, which is a warning. `min` and `max` put the nodes in the first or last rank
  of their container, which other nodes may share, and `source` and `sink` in a rank of their
  own above or below every other node; all the subgraphs of one value share that rank, and an
  edge into a `min` or `source` node, or out of a `max` or `sink` node, runs up. Another value
  is a warning. `rank` on the root graph is a warning.
- A named subgraph written again (`subgraph s { ... }` twice) is one subgraph: an edge to it joins
  the nodes of all its bodies so far, and its `rank` covers them. An enclosing subgraph counts
  only the nodes written in its own body and the nodes its edges join, not those of another body
  of a subgraph it reopens. Tests: `reopened_named_subgraph_is_not_copied_per_body` and
  `named_subgraph_rank_and_operands_keep_earlier_bodies` in `dot/lower.rs`.
- An edge with `constraint=false` does not rank its ends; it runs up or along a rank when the
  other edges put its ends that way. `minlen=0` lets an edge's ends share a rank.

## DOT-3 Attributes

- Graph: `rankdir` (direction), `label` (title; a blank one is none), `bgcolor` (the drawing's
  background), `compound` (a boolean as for `constraint`), `ordering` (as for nodes, for every
  node without its own).
- Node: `ordering`: `out` keeps the node's edges leaving downward in source order along the
  rank below it, and `in` its edges entering from above along the rank above (LAYOUT-5);
  empty is none, and another value is a warning. `group`: the edges between nodes of one
  nonempty group are kept straight before others (LAYOUT-6).
- Cluster: `label`, `color` and `pencolor` (border), `bgcolor` (fill), `style=filled` (fills
  with `fillcolor`, else `color`, else `bgcolor`, else light gray), `fontcolor`, and `style`
  (as a node's; `rounded` is a corner radius of 16 pixels).
- Node: `shape`, `style` (`filled`, `rounded`, `dashed`, `dotted`, `bold`, `invis`, `solid`),
  `color` (border, and fill when filled without `fillcolor`), `fillcolor` (with `filled`; light
  gray by default), `fontcolor`, `penwidth`, `xlabel` (text beside the node in its `fontcolor`,
  placed as a note is but without a box or a line; none for an `invis` node), and `peripheries`:
  how many outlines, 0 for no border, of a cluster too, and at most 8 drawn, 5 pixels apart with
  the innermost filled, as in Graphviz (a circle with 2 is filled to its outline). `doublecircle` and `doubleoctagon` have 2 and
  `tripleoctagon` 3 of their own; more than one makes a `point` a dot in a circle, and one or more
  puts a box around `plaintext`. In text a box with several has a double border.
  Shapes are drawn as the nearest sirene shape: `box`,
  `rect`, `rectangle`, `square`, `Msquare` a box; `ellipse`, `oval`, `egg` an ellipse (the
  default); `circle`, `Mcircle`, `doublecircle`; `point` a dot without a label; `diamond`,
  `Mdiamond`; `plaintext`, `plain`, `none`, `underline` text alone; `cylinder`; `hexagon` (also
  `pentagon`, `septagon`, and the octagons); `parallelogram`; `trapezium`, `invtrapezium`,
  also for `house` and `invhouse`; `triangle`, `invtriangle`; `note`; `tab` and `folder` a
  folder; `box3d` stacked boxes; `component` a lined box; `cds` a flag; `star` a bang;
  `polygon` by its `sides` (4 when not given): an ellipse below 3, a triangle, a box, or a
  hexagon for 5 and more. `style="setlinewidth(N)"` is `penwidth` when that is not given.
- `record` and `Mrecord` nodes are divided into fields at `|`. Fields lie across in a graph
  drawn TB or BT and are stacked in one drawn LR or RL, and each `{...}` turns its own fields
  the other way; `<port>` names a field for edges (DOT-2), and braces nest 16 deep (a deeper
  one is text). A field's lines ended by `\l` are at its left and those ended by `\r` at its
  right, as in a box-shaped node (`box`, `rect`, `rectangle`, `square`, `Msquare`); other
  labels center every line. A record of one centered field is an ordinary box. In text, field
  borders are drawn as rules between the cells. Tests: `flowchart/record.rs`, and `records`,
  `record_ports`, and `aligned_lines` in `tests/dot.rs`.
- Edge: `label`, or `xlabel` without one (with both, `xlabel` is a warning), `headlabel`,
  `taillabel` (end labels), `style` (`dashed` and `dotted` dashed,
  `bold` thick, `invis`), `color`, `fontcolor`, `penwidth` (drawn up to 32px, DISPLA-6), `dir`,
  `minlen` (rounded, 0 to 10), `constraint` (`true`, `yes`, `false`, `no` in any case, or an
  integer, nonzero for true; another value is a warning and reads as true), `lhead` and
  `ltail` (with `compound=true` on the graph, the edge ends at the named cluster's border, and
  ranks against the cluster; a warning without `compound`, for a name that is not a cluster,
  or for a cluster that does not hold the edge's head or tail and not its other end),
  `tailport` and `headport` (as the port of an edge end, which wins over them), and
  `arrowhead` and `arrowtail`: `normal`, `vee`, `curve` an arrow; `empty`, `onormal` a
  hollow triangle; `inv` and `oinv` (`invempty`) a filled and a hollow triangle pointing back along
  the line (`inverted_ends_point_back` in `scene/tests.rs`); `diamond` and `odiamond`; `dot` and
  `odot` a filled and a hollow circle; `box` and `obox` a filled and a hollow square; `tee` a bar;
  `crow` and `ocrow` crow's feet; `none`. The first shape of a stacked name such as `invdot` is
  drawn.
- Colors: X11 names, `#rrggbb`, `#rrggbbaa`, `H,S,V` fractions, the `/x11/` and `/svg/` schemes,
  and the first color of a list such as `red:blue`. An unknown color is a warning, once for the
  attribute however many nodes or edges it applies to.
- HTML labels: `<B>`, `<I>`, `<U>`, `<S>`, and `<FONT>` with `COLOR` and `POINT-SIZE` (14 is the
  drawing's text size, and sizes are 1 to 200) are drawn, on the runs of text PlantUML's Creole
  uses (PCREO-4); a closing tag closes the style tag opened last. Other tags are dropped, `<br/>`
  and each table row start a
  line, a row's cells are a space apart, and entities are decoded as in other labels (DOT-2).
  `<SUB>`, `<SUP>`, `<O>`, and `FACE` are drawn as plain text without a warning; an `<IMG>` is a
  warning, and so is a table that is not all of a node's `label` or has text outside its cells, which
  is drawn as its text. A label with a formula is drawn
  without its styles, and so is the graph's `label`.
  `&nbsp;` padding is kept; source indentation is not. A node label that is one table, with
  only tags around it, is compartments instead (LANGS-3), without a warning: the first row is
  the title (its cells a space apart; a row without text is not a title), each other `<TR>` a row whose `<TD>`s are columns, and
  `<HR/>` between rows starts a section. A cell's content is drawn as text, a nested table
  too, and its `PORT` is a record port (DOT-2). A `plaintext`, `plain`, `none`, or `underline`
  node with a table is a box. Table and cell attributes other than `PORT` are ignored.
  Tests: `html_label_styles`, `html_labels`, and `html_tables` in `tests/dot.rs`.

- Formulas (sirene extension, not Graphviz behavior; LEMB-1): `$$...$$` in a node `label` (and
  a record's fields), an edge's `label`, `headlabel`, and `taillabel`, a cluster's `label`, and
  the graph's `label` is a formula, in the scene and in text, also in `@startdot`. The formula is
  read as written: no DOT escape (`\n`, `\l`, `\N`) is read inside it, so `\frac` and `\neq` are
  TeX, and `\\` is a TeX row break. A record's field splits at `{`, `}`, `|`, and `<` first, so a
  formula there writes them with a backslash (`\{`). A formula that does not typeset is one
  error on its body; with the `math` feature off each is one warning. `<latex>` and `<math>`
  are not read (a DOT label is not Creole, PCREO-3).

Any other attribute is a warning, once per name and kind per file (LANGS-6): a name Graphviz does
not have, and one whose loss changes what the drawing says (`image`, `layer`,
`clusterrank`, `rotate`, `labelfontcolor`, ...). Attributes a drawing without them has the same
content as are ignored without one, since other tools write them into every file: names and the
links of an edge's ends (`id`, `class`, `comment`, `headURL`, ...), output pages and scale
(`size`, `ratio`, `page`, `dpi`, `margin`, ...), the results of a layout run (`pos`, `bb`, `lp`,
`rects`, `_draw_`, ...), fonts and sizes (`fontname`, `fontsize`, `width`, `height`, `arrowsize`,
...), and what tunes Graphviz's layout (`splines`, `overlap`, `nodesep`, `weight`, `labelloc`, ...).
Tests: `layout_attributes_are_quiet`, `peripheries`, `outlines`, `node_xlabels`, `edge_xlabels`,
and `clusters_by_attribute` in `tests/dot.rs`. Also a warning is an unknown shape (drawn as an ellipse), arrow (drawn as `normal`), or style
word.

## DOT-4 Not drawn

These are parsed and warned about, then ignored: table ports in top-down graphs (the edge
joins the node, since sirene draws a table's rows as compartments), HTML tables
other than a whole node label (drawn as their text), and images (`image`, `<IMG>`), since the core
reads no files. The colors, borders, and alignment of HTML tables are ignored without a warning.

## DOT-5 Choosing the language

A source is read as DOT when `--lang dot` is given, else when its file ends in `.dot` or `.gv`
(any case) or its Markdown block is named `dot` or `graphviz`, else when it starts with a DOT graph
header (LANGS-1). `--lang mermaid`, a `.mmd` or `.mermaid` file, and a `mermaid` block are read
as Mermaid even when they start like a DOT graph. A source forced to DOT without a graph header is
a syntax error, not a flowchart. The editor reads a file by its extension or block name the same
way (`Lang::of_path`, `Lang::of_info`, `diagram::lower_as`). Tests: `forced_languages` in
`diagram.rs` and in `crates/sirene/tests/cli.rs`, and `refusals.rs` in `sirene-gui`. Drawing
edits are adding, renaming, connecting, and deleting nodes and edges (WYSIWY-29).

## DOT-6 Expansion limits

A graph keeps at most 100,000 pending edges and at most 64 MiB of copied edge attribute, port,
and endpoint ID data and expanded edge labels, including attribute and port element overhead.
The limits apply before strict graphs merge duplicate edges. An edge product keeps the prefix
that fits in source order; once a limit is exceeded, later edges are left out and a warning
reports each limiting budget once. Operands and later statements are still read, so their nodes
remain available.

Node, cluster, and graph labels have their own 64 MiB budget, charged before a label is built
with an upper bound of its size once `\N` and `\G` are put in (an HTML label at its source
length and, with styles, the size of a run for each tag; a record's fields and a table's cells as parts of the label). The graph's label is
charged first, then nodes in order, then clusters; once one does not fit, it and every later
label are drawn empty and one warning is reported. `node`, `edge`, and graph attribute defaults
keep one shared value per attribute that is drawn, so a default copied to many nodes, edges, or
clusters is not copied in full. Tests: `expanded_node_labels_are_budgeted_before_allocation`,
`inherited_cluster_labels_are_budgeted`, `label_bound_covers_expansion`, and
`scope_defaults_are_shared_and_replaced` in `dot/lower.rs`, and `dot_limits.rs`.

## DOT-7 Links

`URL` (or `href`, which wins over it) is the link of a node, edge, or cluster (DISPLA-14), `target`
where it opens, and `tooltip` its tooltip, each with the escapes of a label (`\N`, `\G`, `\E`, `\T`,
`\H`). An edge without one takes that of its line (`edgeURL` or `edgehref`), else of its label
(`labelURL` or `labelhref`), with the target and tooltip of the same name (`edgetarget`,
`labeltooltip`) or else its own. The links of an edge's ends (`headURL`, `tailURL`), of the graph, and
of a table's cells are not drawn. A tooltip without a link is not drawn. The text is charged to the
label budgets (DOT-6). Tests: `dot_links` in `tests/links.rs`.
