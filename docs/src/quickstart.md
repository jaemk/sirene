# Quickstart

Write a flowchart:

```mermaid
flowchart LR
    A[Start] --> B{Ok?}
    B -->|yes| C[Done]
    B -->|no| D[Retry] --> B
```

Save it as `diagram.mmd`, then:

```
sirene text diagram.mmd      # print it in the terminal (`sirene ascii` for plain ASCII)
sirene svg diagram.mmd -o diagram.svg
sirene png diagram.mmd       # writes diagram.png (`sirene pdf` writes diagram.pdf)
sirene diagram.mmd           # open it in the editor
```

`sirene` with no file opens a new document with a starter flowchart.

## In the editor

- Type in the source pane; the drawing follows as you type.
- Click a node to select it, double-click (or press enter) to edit its label.
- Drag from one node to another to connect them.
- Press secondary-shift-n to add a node after the selected one. Secondary is Cmd on macOS and
  Ctrl elsewhere.
- Press backspace to delete the selection, secondary-z to undo.
- Secondary-s saves.

Every change made in the drawing is an ordinary text edit to the source, so comments, spacing,
and statement order are kept. See [The editor](editor.md).

## Keeping images up to date

```
sirene png --watch docs/
```

writes a `.png` beside each diagram file (`.mmd`, `.puml`, `.dot`, and the other
[extensions](cli.md#languages)) under `docs/`, then writes it again each time one changes. See
[Command line](cli.md).

## Other languages

PlantUML and Graphviz DOT files render the same way; their pages list the drawing edits each
kind takes in the editor:

```plantuml
@startuml
Alice -> Bob : hello
Bob --> Alice : hi
@enduml
```

```
sirene text hello.puml
printf 'digraph { a -> b -> c }\n' | sirene text
```

See [PlantUML](plantuml.md) and [Graphviz DOT](dot.md). A Visio `.vsdx` drawing renders to SVG,
PNG, and PDF too (`sirene png plan.vsdx`); see [Visio drawings](visio.md).

## From JavaScript

```
npm install @jaemk/sirene
```

```js
// hello.mjs
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const SireneWasm = require("@jaemk/sirene");

const sirene = await SireneWasm.load(readFileSync(require.resolve("@jaemk/sirene/sirene.wasm")));
const r = sirene.render("flowchart LR\n  A --> B\n", { format: "svg", theme: "light" });
console.log(r.output);
```

In a web page, `sirene.renderAll(document)` replaces each diagram code block with its drawing.
See [JavaScript library](embedding.md) for examples.
