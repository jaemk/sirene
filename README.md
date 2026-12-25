# sirene

A local editor and viewer for Mermaid, PlantUML, and Graphviz DOT diagrams. Edit the source or
the drawing, and export SVG, PNG, PDF, or text for the terminal. Also a Rust library and a JavaScript
library (WebAssembly) for web pages and Node.

**[Docs](https://jaemk.github.io/sirene/)**: guides and every diagram kind drawn.

**[Try it in the browser](https://jaemk.github.io/sirene/guide/playground.html)**: the
playground draws Mermaid, PlantUML, or DOT as you type, with the same renderer.

<p align="center">
  <img src="https://jaemk.github.io/sirene/editor.gif" alt="renaming, adding, and connecting nodes in the editor's drawing, with the source updating beside it" width="720">
</p>

```
$ printf 'flowchart LR\n  A[Start] --> B{Ok?} -->|yes| C[Done]\n' | sirene ascii
+-------+    /-----\       +------+
| Start +--->| Ok? +--yes->| Done |
+-------+    \-----/       +------+
```

`sirene text` draws the same with Unicode box-drawing characters.

* Two-way editing: the source sits beside a live drawing. Drag, connect, restyle, or relabel a
  flowchart in the drawing, and each change is written back to the source as a text edit.
  Sequence, class, state, ER, and other diagrams take
  [fewer edits](https://jaemk.github.io/sirene/guide/editor.html#diagrams-other-than-flowcharts).
* Four outputs: SVG, PNG, and PDF for documents, and text for terminals, READMEs, and code
  comments (plain ASCII, or box-drawing characters with `sirene text`).
* One binary: no browser, Node, or network needed to render. PNG and PDF text uses embedded fonts, so
  images are the same on every machine; installed fonts are used only for characters those lack,
  such as Chinese and emoji.
* Scripts and CI: `sirene check` exits 1 on errors, `svg`, `png`, and `pdf` render the diagram
  blocks in Markdown files, and `--watch` renders again on each change.
* Editor integration: `sirene lsp` is a Language Server for any editor, with completion, hover,
  go to definition, rename, and diagnostics in diagram files and in Markdown diagram blocks.

## Install

```
curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/jaemk/sirene/main/bin/install.sh | sh
```

Or with Homebrew:

```
brew tap jaemk/sirene https://github.com/jaemk/sirene
brew trust jaemk/sirene
brew install sirene          # the binary
brew install --cask sirene   # or, on macOS, Sirene.app with `sirene` on the PATH
```

Or with Cargo: `cargo install sirene` (`--no-default-features` for the CLI only). Binaries are
also on the [releases page](https://github.com/jaemk/sirene/releases).

For coding agents, `mind meld jaemk/sirene` installs the `sirene:render` skill (see
[Agents](#agents)).

Note that the install script puts the CLI-only build in `~/.local/bin` on Linux; set
`SIRENE_TARGET=x86_64-unknown-linux-gnu` (or `aarch64-...`) for the GUI build, which needs the
system's X11/Wayland and Vulkan libraries. See [Install](https://jaemk.github.io/sirene/guide/install.html)
for the details.

## Usage

```
sirene diagram.mmd           # open the editor; follows changes on disk
sirene notes.md              # edit a Markdown file's diagram blocks, one at a time
sirene ascii diagram.mmd     # print it as plain ASCII text
sirene text diagram.mmd      # print it with Unicode box-drawing characters
sirene svg diagram.mmd       # print SVG (--theme light|dark, -o FILE)
sirene png diagram.mmd       # write diagram.png (--quality, --scale, --theme, --font, -o FILE)
sirene pdf diagram.mmd       # write diagram.pdf, with selectable text and links
sirene png --watch docs/     # write a .png beside each diagram under docs/, again on each change
sirene svg README.md --link  # render each diagram block and link the images below it
sirene check docs/ a.md      # report errors only; exit 1 if any
sirene lsp                   # serve the Language Server Protocol to another editor
sirene completions zsh       # print a shell completion script (bash, zsh, fish, ...)
sirene update                # replace sirene with the latest release
```

Use `sirene -v ...` for debug logs or `-vv` for trace logs on stderr. Set
`SIRENE_LOG=debug` to enable logs through the environment, or select modules with
`SIRENE_LOG=sirene_core=trace,sirene_gui=debug`. `RUST_LOG` is also supported;
`SIRENE_LOG` takes precedence. Explicit module filters remain effective with verbose flags.
Errors include the operation and its underlying causes.

See [Command line](https://jaemk.github.io/sirene/guide/cli.html) for every option,
[The editor](https://jaemk.github.io/sirene/guide/editor.html) and
[Keys](https://jaemk.github.io/sirene/guide/keys.html) for the GUI, and
[Editor integration](https://jaemk.github.io/sirene/guide/language-server.html) for `sirene lsp`. `examples/` has diagrams to
try: `sirene examples/login.mmd`.

## What it draws

| Language | Diagrams |
|---|---|
| Mermaid | flowcharts, sequence, state, class, ER, git graphs, timelines, pie, gantt, mindmaps, user journeys, quadrant, XY, requirement, kanban, packet, radar, sankey, treemaps, block, architecture, C4, ZenUML, info, ishikawa, venn, Wardley maps, tree views, use case, railroad, swimlane, Cynefin, event modeling, agentflow |
| PlantUML | sequence, activity, class, object, state, use case, component, deployment, timing, network, mindmap, WBS, gantt, JSON, YAML, DOT, EBNF, regex, Chen ER, chronology, file trees, Salt wireframes, ditaa, Creole, board, wire, LaTeX and AsciiMath formulas |
| Graphviz | DOT graphs (`digraph`, `graph`), with records, clusters, and compass ports |
| LaTeX | one formula per `.tex` file, and `$...$`, `$$...$$`, and `math` blocks in Markdown |
| Visio | `.vsdx` drawings (shapes, masters, text, connectors), to SVG, PNG, and PDF with `--page N`; not `.vsd`, and not editable |

A file's language comes from its extension (`.mmd`, `.puml`, `.dot`, ...), its Markdown block
(`mermaid`, `plantuml`, `dot`), or `--lang` (`mermaid`, `dot`, `plantuml`, `latex`, `visio`). Layouts are sirene's own, so drawings differ from
Mermaid's, PlantUML's, and Graphviz's. Each kind's page in the docs lists what is read and what
is not drawn; `spec/README.md` has the feature status table.

## Compared to other tools

| Tool | Reads | Difference |
|---|---|---|
| [mermaid-cli](https://github.com/mermaid-js/mermaid-cli) | Mermaid | Runs Mermaid itself in headless Chromium, so its output matches Mermaid. sirene needs no browser and also writes text. |
| [Graphviz](https://graphviz.org/) | DOT | The reference DOT implementation, with several layout engines. sirene has its own layered layout. |
| [PlantUML](https://plantuml.com/) | PlantUML | The reference implementation, running on Java. sirene draws a subset. |
| [D2](https://d2lang.com/) | D2 | Its own language, with SVG and text output. sirene reads existing Mermaid, PlantUML, and DOT files, not D2. |
| [mermaid-ascii](https://github.com/AlexanderGrooff/mermaid-ascii) | Mermaid flowcharts and sequence diagrams | Text output. sirene draws more diagram kinds, as text, SVG, PNG, or PDF. |

Where sirene is weaker: it does not reproduce the original tools' layouts or all of their syntax,
and edges in dense graphs can be hard to follow.

## Library

`sirene-core` renders without the CLI, from Rust:

```rust
let lowered = sirene_core::diagram::lower(src);
let svg = lowered.svg(&sirene_core::scene::Theme::LIGHT)?;
```

See [Rust library](https://jaemk.github.io/sirene/guide/library.html) and
[docs.rs](https://docs.rs/sirene-core).

## JavaScript library

The [`@jaemk/sirene`](https://www.npmjs.com/package/@jaemk/sirene) npm package (also each
release's `sirene-wasm-X.Y.Z.tar.gz`) is the renderer compiled to WebAssembly, for web pages and
Node. It draws Mermaid, PlantUML, DOT, LaTeX formulas, and Visio `.vsdx` drawings as SVG or text:

```js
const SireneWasm = require("@jaemk/sirene");
const wasm = fs.readFileSync(require.resolve("@jaemk/sirene/sirene.wasm"));
const sirene = await SireneWasm.load(wasm);
const r = sirene.render("flowchart LR\n  A --> B\n", { theme: "light" });
// r.ok, r.output (the SVG), r.diagnostics
```

In a page, `sirene.renderAll(document)` replaces each diagram code block with its drawing. See
[JavaScript library](https://jaemk.github.io/sirene/guide/embedding.html) for examples and every
option, and `examples/web/index.html` for a complete page.

## Agents

The repo is a [mind](https://jaemk.github.io/mind/) source with one skill, `sirene:render`, that
teaches agents to check and render diagrams with the CLI, and to install it when it is missing
(`skills/render/SKILL.md`):

```
mind meld jaemk/sirene
```

This needs `mind` on the PATH; see mind's [install guide](https://jaemk.github.io/mind/guide/install.html).

## Development

```
bash scripts/ci.sh    # fmt, clippy, tests, and the coverage gate (needs cargo-llvm-cov)
```

On Linux, the GUI build needs the XCB, xkbcommon, Wayland, fontconfig, and Vulkan development
packages (see `.github/workflows/ci.yml`). Packaging and releases are in
[Development](https://jaemk.github.io/sirene/guide/development.html) and
[Releasing](https://jaemk.github.io/sirene/guide/releasing.html).

## License

MIT or Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). Code ported from other projects and the
embedded fonts keep their own licenses; see `THIRD-PARTY-NOTICES`.
