# Language Server

Editing support for diagram source: completion, hover, go to definition, references, document
symbols, semantic tokens, and diagnostics, for Mermaid, Graphviz DOT, PlantUML, and TeX. One
engine, `sirene_core::ide`, serves the GUI's source pane, `sirene lsp` (a Language Server
Protocol server for other editors), and the web editor.

## LSP-1 Engine

`sirene_core::ide` answers questions about one source at a byte offset. Each answer reads the
source afresh: it picks the language as lowering does (the given `Lang`, else detection, DOT-5)
and lowers it, so the answers agree with what is drawn. Ranges are byte ranges of the source. The
engine has no dependency on the protocol's types; the GUI and `sirene lsp` convert them.

## LSP-2 Completion

`ide::complete(src, offset, lang)` lists the items that fit at `offset`, each with a label, a
kind, a detail line, the text to insert, and the byte range it replaces (the partial word before
the cursor). Items are those whose label starts with that word, case-insensitively, in the
order below, without duplicates. What fits depends on where the cursor is:

- Before the first statement: every Mermaid diagram header, DOT's `digraph`, `graph`, and
  `strict`, and PlantUML's `@startuml` and the other `@start` lines sirene reads.
- At the start of a line of a Mermaid diagram: the statement keywords of its type, then the
  names the diagram defines (LSP-4).
- After a flowchart's header word, or after `direction`: `TB`, `TD`, `BT`, `LR`, and `RL`.
- Elsewhere in a Mermaid line: the names the diagram defines; after `@{ shape:` (or `shape:`
  inside `@{ }`), the shape names and aliases (FLOWMO-5); after `:::`, or after
  `class ids` outside class diagrams, the `classDef` names.
- In a `%%{init: ...}%%` directive or front matter, after `theme`: the theme names (MTHEME-1).
- In DOT: inside `[...]` or after `graph`, `node`, or `edge`, the attribute names sirene reads
  for that target (DOT-3); after `name=`, the values of `shape`, `rankdir`, `style`, `dir`,
  `arrowhead`, `arrowtail`, `rank`, `ordering`, `compound`, and `constraint`, and the X11 color
  names for the color attributes; elsewhere, DOT's keywords and the graph's node names.
- In PlantUML: at the start of a line, the statement keywords, `skinparam`, and the names the
  diagram defines; after `!` at the start of a line, the preprocessor directives sirene runs
  (PPRE-*); after `%`, the builtin functions; after `skinparam `, the settings that have an
  effect (PSKIN-*); after `#`, the color names; elsewhere, the names the diagram defines.
- In TeX (a `.tex` source, or inside `$$...$$` in Mermaid or `<latex>`/`<math>` in PlantUML):
  after `\`, the commands the math parser supports: symbols (with the glyph as detail),
  functions (with their argument count), and macros.

Tests: `crates/sirene-core/src/ide/tests.rs`; each keyword table is checked against its
language's spec.

## LSP-3 Hover

`ide::hover(src, offset, lang)` describes the word at `offset`: a keyword's detail line, a shape
name's canonical name and aliases, a DOT attribute's description and what it applies to (graph,
subgraph, node, edge), a TeX command's glyph, or a name the diagram defines (its kind, label, and
how many times it is mentioned). It returns the word's range and Markdown text.

## LSP-4 Names, definitions, and references

The names a diagram defines are its graph nodes and subgraphs (for the types lowered to the
graph model, with the ranges lowering records), and its sequence participants. A name's
definition is its first mention; its references are every mention: the ranges lowering records,
and the whole-word occurrences of the name outside comments, labels, and free text (titles, note
and legend bodies, frame labels, `classDef` and `linkStyle` lines, the class a `class` line
gives), so `style A`, `class A`, `click A`, and `note right of A` are mentions of `A`. DOT's are
only those lowering records.
`ide::definition` and `ide::references` take the name under the cursor.

## LSP-5 Document symbols

`ide::symbols(src, lang)` lists the names a diagram defines, each with its kind (node, cluster,
participant, branch), its label, and the range of its first mention, in source order. What has no
name in the source (a state's `[*]`, a note, an activity's step) is named by the first line of its
label, or else as it is written; it is not completed. Tests: `document_symbols`,
`made_up_names_are_shown_as_written`.

## LSP-6 Semantic tokens and diagnostics

Semantic tokens are `highlight::highlight`'s spans (GUISHE-13). Diagnostics are lowering's
(LANGS-8), with their severity.

## LSP-7 GUI

The GUI's source pane (GUISHE-13) completes as you type, through the editor's completion
provider: after a letter, `\`, `!`, `#`, `%`, `:`, `=`, or `@`, and on ctrl-space. Hovering a word shows
`ide::hover`, and go to definition jumps to the first mention.

## LSP-8 `sirene lsp`

`sirene lsp` speaks the Language Server Protocol over standard input and output for editors other
than sirene's own. It keeps the open documents, picks each one's language from its file extension
(DOT-5) or the client's language id, and publishes diagnostics on open and change. It answers
completion, hover, definition, references, document highlights (the references), rename
(LSP-11), document symbols, and full-document semantic tokens.
Positions are converted between the protocol's UTF-16 columns, or UTF-8 when the client offers
it, and byte offsets; lines end at `\n`, `\r\n`, or a lone `\r`, as the protocol counts them. A
request before `initialize` fails with `ServerNotInitialized`, and a notification before it other
than `exit` is dropped. A body that is not JSON is answered with a parse error; one that is not a
request, notification, or response (a batch array, a `method` that is not a string, an `id` with
no `method`) is answered with `InvalidRequest` and its `id`, or `null`. A request whose answer
panics fails with an internal error; the server keeps reading in each case. Tests: `crates/sirene/tests/lsp.rs`, the
unit tests in `crates/sirene/src/lsp.rs`, and the `ide` fuzz target.

## LSP-9 Web editor

The web editor completes through the same engine, exported from `sirene-wasm` (WORKSP-11) as
`complete(lang, offset)` and the loader's `complete(source, offset, { lang })`, with offsets in
UTF-16 units. The docs' editors show the items under the caret after a letter or one of
`\ ! # % : = @`, or on Ctrl+Space. Tests: `scripts/wasm-test.mjs`, the wasm crate's unit tests.

## LSP-10 Markdown

`ide::markdown` answers the same questions about a Markdown text: each diagram block and formula
(MARKDO-5) is read on its own, in its language (a formula as TeX), and the ranges it gives are moved
back into the Markdown past blockquote markers and list indentation. Names and references stay
within their block. After an opening fence's run, completion offers the info words sirene reads
(`mermaid`, `dot`, `graphviz`, `plantuml`, `puml`, `math`, `latex`, `tex`); elsewhere outside a
block it offers nothing. It also gives each block's diagnostics and highlighting spans, the spans
split at line ends; a block that only includes a file (MARKDO-1) has no diagnostics.
`diagnostics_in` also reads the files that PlantUML blocks include (PPRE-6). `sirene lsp` reads a document as Markdown when it is a `.md` or `.markdown`
file or its language id is `markdown`, unless `--lang` is given. Tests:
`ide::tests::markdown_blocks_and_formulas`, `ide::tests::docs_markdown_at_many_offsets`,
`crates/sirene/tests/lsp.rs`, and the `ide` fuzz target.

## LSP-11 Rename

`ide::rename(src, offset, name, lang)` gives the ranges to replace with `name`: every mention of
the name at `offset`. It fails, and nothing is replaced, when there is no name there, when the
diagram already has one called `name`, and when the source with the new name would not read the
same: the same names of the same kinds, labels, and number of mentions, and no more or fewer
diagnostics. `ide::renamable` gives the range of the name at `offset`. `sirene lsp` answers
`textDocument/prepareRename` and `textDocument/rename` with them, a failure as `RequestFailed`
with its message. In Markdown a rename stays in its block. Tests: `renames` and
`mentions_in_every_statement` in `crates/sirene-core/src/ide/tests.rs`, `highlights_and_renames`
in `crates/sirene/tests/lsp.rs`, and the `ide` fuzz target.

## LSP-T Tasks

- [x] LSP-T1 The engine (LSP-1 to LSP-6) and the GUI (LSP-7).
- [x] LSP-T2 `sirene lsp` (LSP-8), with setup notes for common editors in the docs.
- [x] LSP-T3 The web editor (LSP-9).
- [x] LSP-T4 Markdown in `sirene lsp` (LSP-10).
