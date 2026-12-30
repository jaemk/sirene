# Diagram Languages

How languages other than Mermaid flowcharts fit the pipeline. Each language has its own spec:
Mermaid state (`mermaid-state-diagrams.md`), class (`mermaid-class-diagrams.md`), ER
(`mermaid-er-diagrams.md`), sequence (`mermaid-sequence-diagrams.md`), pie
(`mermaid-pie-charts.md`), gantt (`mermaid-gantt-charts.md`), mindmap
(`mermaid-mindmaps.md`), journey (`mermaid-journeys.md`), quadrant chart (`mermaid-quadrant-charts.md`), XY chart (`mermaid-xy-charts.md`), requirement (`mermaid-requirement-diagrams.md`), kanban (`mermaid-kanban-boards.md`), packet (`mermaid-packet-diagrams.md`), radar chart (`mermaid-radar-charts.md`), sankey (`mermaid-sankey-diagrams.md`), treemap (`mermaid-treemaps.md`), block (`mermaid-block-diagrams.md`), and the remaining Mermaid types (`mermaid-charts.md`); Visio `.vsdx` drawings (`visio.md`); Graphviz DOT (`graphviz-dot.md`); PlantUML
(`plantuml.md`), with its sequence diagrams in `plantuml-sequence-diagrams.md`. D2 (`d2.md`) is
planned, not implemented.

## LANGS-1 Detecting the language

A file's extension names its language: `.mmd` and `.mermaid` Mermaid, `.dot` and `.gv` DOT,
`.puml`, `.plantuml`, `.pu`, and `.iuml` PlantUML, and `.tex` and `.latex` one TeX formula
(LEMB-3; detection never picks it), and `.vsdx` a Visio drawing (VISIO-12; read from bytes, so
the string entry points never detect it; a file starting `PK\x03\x04` is read as one). Stdin, and a file with another extension,
is detected from its first statement: `@startuml` (or another `@start...`) is PlantUML; `graph`,
`digraph`, or `strict` followed by an optional ID and `{` is DOT; anything else is Mermaid.
Every command takes `--lang mermaid|dot|plantuml|latex|visio` (also `graphviz`, `puml`, `tex`,
and `vsdx`) to override detection (CLI-13). Within Mermaid, the header keyword picks the
diagram type (FLOWCH-4). The library reports the type a source was read as in
`diagram::Lowered::kind`, with `Kind::lang` and a message name (`Kind::name`, e.g. `sequence
diagram`); `-v` logs it as `read as a NAME`.

In Markdown (MARKDO-1), a block's info string picks the language: `mermaid`; `dot` or
`graphviz`; `plantuml` or `puml`, in any case, also as `{.mermaid}` or `{mermaid}`. Formula
blocks (`math`, `latex`, `tex`) are read as in MARKDO-5. Blocks of other languages are left
alone.

Planned: D2 (`d2.md`, research). It would take `.d2` files, `d2` Markdown blocks, and
`--lang d2`, since D2 has no header to detect; none of these exist yet, and a `.d2` file is
read as Mermaid by the rule above.

## LANGS-2 Pipeline

Each language has a parser to a lossless syntax tree with diagnostics (the `syntax` and
`diagnostic` modules, as FLOWCH-1 to FLOWCH-3), and lowers to one of three models:

- the graph model: the flowchart model (FLOWMO) with the additions in LANGS-3, for flowcharts,
  state, class, ER, requirement, use case, DOT, and PlantUML's graph-shaped diagrams (and D2,
  when it is added). It reuses the layered layout
  (LAYOUT), the scene builder (DISPLA), the ASCII renderer, and hit testing.
- the sequence model (MSEQ-2), for Mermaid and PlantUML sequence diagrams, with its own layout,
  scene builder, and ASCII renderer.
- chart models (MCHART), each with its own layout, scene builder, and ASCII renderer.

SVG, PNG, themes, and text metrics (DISPLA-4 to DISPLA-12) are shared by all of them. A
diagnostic's position is in the source the user wrote, as now.

`diagram::lower` returns a `diagram::Diagram`: `Graph` (a `Flowchart`) or one of the other models
(`Sequence`, MSEQ-2; `Git`, MGIT-2; `Timeline`, TIMELI-2; `Pie`, MPIE-2; `Gantt`, MGANTT-3; `Mindmap`, MMIND-2; `Journey`, MJOUR-2; `Quadrant`, MQUAD-2; `XyChart`, MXY-2; `Kanban`, MKAN-2; `Packet`, MPKT-2; `Radar`, MRADAR-2; `Sankey`, MSANKEY-2; `Treemap`, MTREE-2; `Block`, MBLOCK-2; `Architecture`, MARCH-2; `C4`, MC4-2; `Info`, MINFO-2; `Ishikawa`, MISH-2; `Venn`, MVENN-2; `Wardley`, MWARD-2; `TreeView`, MTREEV-2; `Wireframe`, PlantUML Salt; `Wire`, PWIRE-2; `Ditaa`; `Railroad`;
`Cynefin`; `EventModel`; `Timing`; `Equation`, a formula, LEMB-3; `Decorated`, a PlantUML
diagram with a header, footer, caption, or legend, PCOM-1; `Visio`, VISIO-11; ZenUML lowers to
`Sequence`, MZEN-2). `Diagram::scene` and `Diagram::ascii`
draw any of them, and the CLI, Markdown rendering, and the editor's drawing and export go through
them. A graph, sequence diagram, mindmap, timeline, or list of items (WYSIWY-28) is hit-tested
and edited; the others draw read-only (LANGS-5). DISPLA-3 says what owns each element.

## LANGS-3 Graph model additions

The flowchart model gains what the other graph languages need. Each is drawn in the scene and in
ASCII, and hit-tests as its node or edge:

- compartment nodes: a title row and sections of text rows separated by rules (class members, ER
  attributes, DOT tables);
- edge end markers at either end: arrow, open arrow, hollow triangle, filled and hollow
  inverted triangle, filled and hollow diamond, filled and hollow circle, circle with a plus,
  filled and hollow square, bar, cross, and crow's-foot cardinalities (`|o`, `||`, `}o`, `}|`);
- labels at an edge's ends as well as its middle (multiplicities);
- state shapes: start (filled circle), end (ringed circle), fork and join bars, choice diamond,
  history;
- notes: a folded-corner node linked to its target by a dashed edge with no marker, ranked beside
  the target;
- region separators: a cluster split into concurrent regions by dashed lines.

Done so far: notes (`Flowchart::notes`, laid out beside their node in its rank by
`layout::NoteSpec`), regions (`Subgraph::region`: untitled sub-clusters with dashed borders), and
the state shapes, which reuse the flowchart shapes `sm-circ`, `fr-circ`, `fork`, and an unlabeled
`diam`. A fork bar turns across a horizontal flow, and in ASCII the round ones and an unlabeled
diamond are one character. Compartments (`Node::sections`, rows of cells aligned in columns),
end markers (`Arrow::Triangle`, `Diamond`, `HollowDiamond`, and the crow's feet `ZeroOne`, `One`,
`ZeroMany`, `OneMany`), and end labels (`Edge::start_label`, `Edge::end_label`) came with class
diagrams. The layout keeps room for end labels (LAYOUT-7, LAYOUT-8), except in ASCII, where they
are written beside the line, over what is there, and the canvas is widened for one past its right
edge (`end_labels` in `ascii/mod.rs`). In ASCII the crow's feet are `?` (zero or one),
`1`, `*` (zero or more), and `+` (one or more).

`diagram::Kind::of` is a PlantUML kind for a source with an `@start...` line, `Kind::Dot` for one
that starts with a DOT graph header (DOT-1), and otherwise reads the Mermaid header keyword after
frontmatter, comments, and directives;
`diagram::lower` sends the source to its parser, and the CLI and the editor go through it.
`Kind::of_lang` and `diagram::lower_as` take a `diagram::Lang` (Mermaid, DOT, PlantUML, Latex,
or Visio) that overrides detection: `--lang`, else `Lang::of_path` (the extension) or
`Lang::of_info` (the Markdown block's info word), as DOT-5. `--lang` takes `mermaid`, `dot`
(also `graphviz`), `plantuml` (also `puml`), `latex` (also `tex`), and `visio` (also `vsdx`).

## LANGS-4 Commands

`check`, `ascii`, `svg`, `png`, `--watch`, directories, and Markdown files work for every
language. A directory is scanned for every extension in LANGS-1 except `.tex` and `.latex`
(LEMB-3), which are read only when named. Every Mermaid 12.3 type is
drawn.

## LANGS-5 Editor

Every language opens in the editor with the source pane, the live drawing, selection, zoom,
export, and copy. Drawing edits (WYSIWY) need a per-language edit module that writes source text,
as `flowchart::edit` does; a language without one has a read-only drawing, and the edit items
are disabled with the reason (WYSIWY-19), e.g. `Add Node (drawing edits are not supported for
PlantUML yet)`. Edit modules come after a language renders, in the order of LANGS-7.

Sequence diagrams take their own edits (WYSIWY-21), as do state diagrams (WYSIWY-22), class diagrams (WYSIWY-23), ER diagrams (WYSIWY-24), requirement diagrams (WYSIWY-25), mindmaps (WYSIWY-26), timelines (WYSIWY-27), pie charts, quadrant charts, user journeys, gantt charts, kanban boards, and packet diagrams (WYSIWY-28), DOT graphs (WYSIWY-29), and PlantUML use case, component, and deployment diagrams (WYSIWY-30). The other PlantUML kinds, use case diagrams, git graphs,
XY and radar charts, sankey, block, architecture, C4, ZenUML, info, ishikawa, venn, Wardley, tree view, use case, railroad, swimlane, Cynefin, event modeling, and agentflow diagrams, and treemaps are read-only this way: `Document::read_only` gives the reason, the drawing's menu holds only the
disabled Add Node, Select All, and Fit Window, a press on a node pans instead of connecting, and
every edit action says `Can't ...: drawing edits are not supported for PlantUML yet` (or
use case diagrams, git graphs, XY charts,
radar charts, sankey diagrams, treemaps, block diagrams, architecture diagrams, C4 diagrams, ZenUML diagrams, ishikawa diagrams, venn diagrams, Wardley maps, tree views, or railroad diagrams; an info diagram says it has
nothing to edit).
A git graph, XY, or radar chart,
sankey, block, architecture, C4, ZenUML, info, ishikawa, or venn diagram, Wardley map, tree view,
railroad diagram, or treemap is drawn from `Document::other` and has nothing to select; a
sequence diagram, mindmap, timeline, pie chart, quadrant chart, user journey, gantt chart, kanban board, or packet diagram is drawn from it too, with its elements owned so
they can be selected (`Document::scene_edits`). Tests: `use_case_diagrams_are_read_only` in `crates/sirene-gui/src/window_tests/refusals.rs`.

## LANGS-6 Unsupported syntax

A construct a language allows but sirene does not draw is a warning naming it, on its span, and
is skipped; it is never dropped silently. Each language has a fixture corpus under
`crates/sirene-core/tests/fixtures/<language>/`, with expected diagnostics and ASCII, as the
flowchart corpus has.

## LANGS-7 Order

Every Mermaid type comes first, so that any Mermaid file draws:

1. Graph model additions (LANGS-3) and language detection (LANGS-1).
2. Mermaid state, then class, then ER: the most-used Mermaid types after flowcharts and sequence,
   and all graph-model.
3. Mermaid git graphs (MGIT) and timelines, with the `diagram::Diagram` split (LANGS-2).
4. Mermaid sequence: the sequence model and its layout.
5. The rest of the Mermaid charts (MCHART-1), one spec each.
6. Graphviz DOT: a small, well-defined grammar on the same layout.
7. PlantUML sequence and activity, on the sequence and graph models.
8. Edit modules for state and class.
9. D2, after its research. The PlantUML kinds and settings not yet drawn have their own specs
   and feature rows (PUML-5).

## LANGS-8 Limits

No source overflows the stack or hangs. Nesting is read `lines::MAX_DEPTH` (64) deep; `lines::too_deep` words the error, `<things> nested
more than 64 deep`, which is reported once per diagram (once per rule in a railroad diagram):

- Blocks with a closer (flowchart subgraphs, composite states, class namespaces, C4 boundaries,
  ZenUML blocks, DOT subgraphs): a deeper block is not read. Its
  text through the matching closer is one `ERROR` node, so the tree still holds every byte.
  Blocks left open at the end of the source are one `unclosed` error in the shared line parser
  (`lines::Base`), on the innermost one's `{` or keyword. A flowchart has one on each open
  `subgraph`.
- Block diagrams nest 8 deep, since sizing a block visits its children twice per level.
- Flowchart subgraphs nest at most 65 deep however they are made, so listing a subgraph as a
  member of another cannot build a deeper chain than blocks can; a member past that is left
  out with a warning. An element keeps at most 256 `@{ ... }` metadata keys. Edge labels on an
  `&` product count once per edge toward 16 MiB, and `classDef`, `class`, and `linkStyle`
  copies count once per target toward 64 MiB; past either, the rest is left out with one
  warning.
- Indented levels (mindmap nodes, treemap sections, tree view entries, ishikawa causes): deeper
  lines are left out.
- Sequence diagrams: a deeper block is left out with the statements inside it, up to its `end`.
  A participant draws 64 activations at once; deeper ones are tracked but not drawn.
- Architecture diagrams: a deeper group is drawn outside any group.
- ER diagrams: a deeper subgraph has no box; what it names is in the one around it.
- Railroad diagrams: a rule with a deeper group or expression fails at that point, as any other
  syntax error in a rule does.
- JSON (use case sources, `%%{init}%%` directives): a deeper value is invalid JSON. A directive
  that is not valid JSON is ignored, as Mermaid ignores it.
- Math formulas nest 32 deep, since each level is parsed, laid out, and drawn by recursion
  (LMATH-6).

Flowchart and use case metadata closers are cached, so repeated unclosed `@{` lines do not
each rescan the remaining source. Test: `crates/sirene-core/tests/usecase_limits.rs`.

Trees are built by `green::Builder`, not rowan's `GreenNodeBuilder`, whose token table takes
quadratic time on many tokens with the same first bytes (`n1`, `n2`, ...). It shares repeated
tokens through a table of fixed size, so each costs constant time. Tests: `green::tests`.

A diagram reports at most `diagram::MAX_DIAGNOSTICS` (500) problems; the rest are one more,
`<n> more problems not shown`, at the first one left out, an error when any of them is.

A gantt chart dates each task once, in dependency order; `excludes` that leaves no working day is
an error and is ignored (MGANTT-3). An ASCII drawing is cut off at 2^22 cells (ASCIIR-1).

Tests: `crates/sirene-core/tests/limits.rs` draws a source at each limit and 2,000-statement
chains, and checks the diagnostics; `skipped_blocks_keep_their_text` checks the trees. The
`scale` bench in `crates/sirene-core/benches/scale.rs` times reading, scene building, and text
drawing of large inputs at two sizes ten times apart. The `stress` bench in
`crates/sirene-core/benches/stress.rs` times every diagram kind, statements joined on one line,
sources with errors on every line, and dense graph shapes at two sizes four times apart, and flags phases that grow faster than
linearly (ASCII drawing and PNG writing only past twice their output's growth in cells or
pixels); `--png` adds PNG writing, at a scale that fits as the CLI's does.

## LANGS-9 Source text

A source draws the same with `\n` or `\r\n` line endings, with or without a final newline, and
after a byte order mark (U+FEFF), which reads as whitespace and may come before frontmatter or a
Markdown fence. The tree keeps it. Tests: `crates/sirene-core/tests/text.rs` draws every
fixture each way.

## LANGS-10 Shared parser foundations

Parsers may share lexical and statement helpers where their rules match; sharing must preserve
each language's accepted input, lossless tree, diagnostics, and recovery. Common parser tests
check lossless text and diagnostic ranges on valid and malformed sources, including recovery
to a later statement. Language-specific grammar and differing lexical rules remain explicit.
Generic scanners live in shared modules and callers use them directly; flowchart-specific
scanning stays with the flowchart grammar. Shared rules retain their existing byte and Unicode
semantics across every migrated parser.

## LANGS-11 Parser property and fuzz coverage

Property tests exercise lossless parsing, valid diagnostic ranges, recovery, and generated valid
and malformed inputs across diagram languages. A reproducible fuzz harness exercises untrusted
input through parser entry points and records findings as regression tests. Fuzz runs are bounded
when used as smoke checks; longer campaigns can reuse the same targets and corpus. CI's `fuzz`
job runs each of `fuzz/`'s `parser`, `document`, and `render` targets for a minute on a copy of its seed
corpus with cargo-fuzz's sanitizers, and fails on a crash. The `render` target also draws each input as SVG and text, so layout and
the renderers see untrusted input. `cargo audit` also scans `fuzz/Cargo.lock`.
The `scripts/parser-coverage.sh` command exports separate LLVM source coverage reports for the
parser property tests and for a replay of the fuzz corpora.

## LANGS-12 Dispatch and diagnostic ordering

Detection recognizes Mermaid frontmatter, comments, and directives using the parser's recovery
boundaries. A recognized Mermaid header takes precedence over PlantUML markers in frontmatter.
The closing frontmatter delimiter is indented as the opening one is, so a deeper `---` stays in
the block, and frontmatter indented as a whole (a template literal) is read.
An unclosed directive recovers as specified in LANGS-13. Explicit language selection still overrides
detection, and PlantUML markers following leading text remain detectable. Combined diagnostics
are stably ordered by source offset before the display limit and its summary are applied.
The fuzz job also exercises full documents and dispatch, including known-kind generated inputs.

## LANGS-13 Consistent preparation and recovery

Mermaid detection, theme reading, and lowering agree for LF, CRLF, and lone CR line endings.
An unfinished directive recovers at the end of its opening line or before a subsequent unquoted
opener on the same line. Detection and parsing use these boundaries in the preamble and between
statements. Valid multiline directives remain supported. A quoted value must close on its line.
The full-document fuzz target covers the shared kind registry, aliases, line endings, theme
configuration, and directive recovery.
