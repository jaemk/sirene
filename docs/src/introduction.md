# sirene

sirene is a local WYSIWYG editor and viewer for [Mermaid](https://mermaid.js.org),
[PlantUML](plantuml.md), and [Graphviz DOT](dot.md) diagrams, with SVG, PNG, and terminal ASCII
output. It is one Rust binary, and renders offline without a browser, Node, or Java. The same
renderer is a [Rust library](library.md) and, compiled to WebAssembly, a
[JavaScript library](embedding.md) for web pages and Node.

```
$ printf 'flowchart LR\n  A[Start] --> B{Ok?} -->|yes| C[Done]\n' | sirene text
┌───────┐    ╱─────╲       ┌──────┐
│ Start ├───►│ Ok? ├──yes─►│ Done │
└───────┘    ╲─────╱       └──────┘
```

- `sirene FILE` opens an editor window: the source on the left, a live drawing on the right.
  Edits on either side are written to the source as ordinary text edits.
- `sirene svg`, `sirene png`, `sirene ascii`, and `sirene text` render a diagram file, a Markdown file's
  diagram blocks, or stdin without opening a window, and can watch files for changes.
  `svg` and `png` also render directories of diagrams and watch for new files.
- `sirene lsp` gives other editors completion, hover, go to definition, rename, and diagnostics
  for diagram files and Markdown diagram blocks: see [Editor integration](language-server.md).
- The parser keeps every byte of the source, so the editor never reformats a file. Diagnostics
  point at a line and column, and a diagram with errors is still drawn.

## Diagrams

Mermaid:

- [Flowcharts](syntax.md) (`flowchart` and `graph`), [swimlane diagrams](swimlane.md)
  (`swimlane-beta`), and [agentflow diagrams](agentflow.md) (`agentflow-beta`)
- [Sequence diagrams](sequence.md) (`sequenceDiagram`) and [ZenUML diagrams](zenuml.md)
  (`zenuml`)
- [State diagrams](state.md) (`stateDiagram-v2`), [class diagrams](class.md) (`classDiagram`),
  [ER diagrams](er.md) (`erDiagram`), [requirement diagrams](requirement.md)
  (`requirementDiagram`), and [use case diagrams](usecase.md) (`usecase-beta`)
- [Block diagrams](block.md) (`block-beta`), [architecture diagrams](architecture.md)
  (`architecture-beta`), and [C4 diagrams](c4.md) (`C4Context` and the other C4 types)
- [Git graphs](git.md) (`gitGraph`), [timelines](timeline.md) (`timeline`),
  [gantt charts](gantt.md) (`gantt`), and [event modeling diagrams](eventmodel.md)
  (`eventmodeling`)
- [Pie charts](pie.md) (`pie`), [XY charts](xychart.md) (`xychart-beta`),
  [quadrant charts](quadrant.md) (`quadrantChart`), [radar charts](radar.md) (`radar-beta`),
  [sankey diagrams](sankey.md) (`sankey-beta`), [treemaps](treemap.md) (`treemap-beta`), and
  [venn diagrams](venn.md) (`venn-beta`)
- [Mindmaps](mindmap.md) (`mindmap`), [tree views](treeview.md) (`treeView-beta`),
  [ishikawa diagrams](ishikawa.md) (`ishikawa-beta`), [kanban boards](kanban.md) (`kanban`),
  [user journeys](journey.md) (`journey`), [Wardley maps](wardley.md) (`wardley-beta`), and
  [Cynefin diagrams](cynefin.md) (`cynefin-beta`)
- [Packet diagrams](packet.md) (`packet`), [railroad diagrams](railroad.md)
  (`railroad-ebnf-beta` and the other notations), and [info diagrams](info.md) (`info`)

Other Mermaid diagram types are reported as unsupported. See [Supported syntax](syntax.md) for
what is read and how it differs from Mermaid.

[PlantUML](plantuml.md) (`@startuml` and the other `@start` kinds): sequence, activity, class,
object, state, use case, component, deployment, timing, network, mindmap, WBS, gantt, JSON,
YAML, DOT, EBNF, regular expression, Chen ER, chronology, file tree, Salt wireframe, ditaa,
Creole, board, and wire diagrams, and LaTeX and AsciiMath formulas.

[Graphviz DOT](dot.md) (`digraph` and `graph`): records, HTML table labels, clusters, and ports.

[LaTeX formulas](cli.md#latex-formulas) (one per `.tex` file, and `$...$`, `$$...$$`, and `math`
blocks in Markdown) and [Visio drawings](visio.md) (`.vsdx`, read-only) are drawn too.

Start with [Install](install.md) and the [Quickstart](quickstart.md).
