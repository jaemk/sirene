# PlantUML Preprocessor

Evaluation of PlantUML's `!` preprocessor lines before a document is parsed (PUML-4), in
`sirene_core::plantuml`. Reference: <https://plantuml.com/preprocessing>.

## PPRE-1 Scope

Evaluated: `!define NAME value` and `!define NAME(args) body`, `!definelong` ... `!enddefinelong`,
`$variable = value`, `!if`, `!ifdef`, `!ifndef`, `!elseif`, `!else`, `!endif`, `!function` and
`!procedure` with `!return` and `!endfunction` (and the one-line `!function $f($a) !return ...`),
`!while` ... `!endwhile`, and `%` builtins that need no environment (`%strlen`, `%substr`,
`%strpos`, `%upper`, `%lower`, `%string`, `%intval`, `%boolval`, `%not`, `%true`, `%false`,
`%chr`, `%ord`, `%mod`, `%dec2hex`, `%hex2dec`, `%newline`, `%n`, `%breakline`,
`%variable_exists`, `%function_exists`). `%newline()`, `%n()`, and `%breakline()` are a line
break inside the text around them (a written `\n`), never the end of a statement. `!include` and its
kin read files as PPRE-6 says. Not evaluated, and an error naming the directive: an include of a URL
or of a standard library other than C4 (PPRE-5), `!import`, `!exec`, and `%getenv`, `%load_json`, `%date`, `%now`, and the other builtins that
read the environment or the clock. Another `%name(...)` is an error in an expression, and in
text a warning, kept as written. A `%name(...)` call in text is evaluated and reported whether
or not the document has a directive line. An `!if` with no `!endif` is an error at the `!if`
("unclosed `!if`: expected `!endif`"). Lines in a `/' ... '/` comment are not evaluated. An
`!includedef ID` and `!include !ID` of a `@startdef ... @enddef` block in the same file is
evaluated. A `@startdef` document draws nothing and has no diagnostics of its own.

A call of a procedure may be anywhere in a line. The text before it joins the first line it outputs,
and the text after it the last one, as in PlantUML: `$box("A") {` opens what `$box` declares. Test:
`text_around_a_procedure_call`.

## PPRE-2 Positions

The parser reads the expanded text. Every diagnostic's range is in the source the user wrote: a
problem on an expanded line is reported at the directive or call that produced it, and a line
that came from the source keeps its own range. So do the nodes, edges, subgraphs, and notes of a
graph, which the editor and the language server select and rename by. The syntax tree stays
lossless over the source.

## PPRE-3 Limits

Expansion is bounded as LANGS-8 bounds other expansion. A source past a limit reports one error
at the line or call that crossed it and keeps what it had expanded. The limits and their errors:

- Calls, define expansions, includes, and `!while` loops nest at most 64 deep in total: "calls
  nest more than 64 deep", or "`!while` loops and calls nest more than 64 deep" at a `!while`.
- Expressions nest at most 64 deep, across calls: each evaluated expression or argument, `(`,
  and unary `!` or `-` is a level ("expressions nest more than 64 deep"). A function called in
  an expression evaluates its `!return` one level deeper, so recursion through expressions
  stops at this bound. The bounds keep the expansion within a 1 MiB stack.
- `!while` runs at most 10,000 iterations in total ("`!while` runs more than 10,000
  iterations").
- Functions and procedures are called at most 100,000 times ("functions are called more than
  100,000 times"), and defines, `!includedef` blocks, and files are expanded at most 100,000
  times ("defines and includes are expanded more than 100,000 times").
- An included file is at most 16 MiB ("it is over 16 MiB"), and the text of all of them counts
  against the 256 MiB below.
- The expanded text is at most 16 MiB ("the expanded text is over 16 MiB"), and so is one text
  value ("the text is over 16 MiB").
- Variables, call arguments, and partial results hold at most 64 MiB of text at once ("the
  preprocessor holds more than 64 MiB of text").
- `+` on text, comparisons of text, builtins, and includes copy or read at most 256 MiB of text in total
  ("the preprocessor copies or compares more than 256 MiB of text").

A line of unclosed `name(` calls, and `!if`s nested to any depth, are read in linear time.
Reading a variable or passing it to a call does not copy its text, and `$s = $s + ...` appends
to `$s` in place, so N appends cost the text they add. The fuzz targets cover the preprocessor
(LANGS-11).

## PPRE-4 Open questions

- Open: real diagrams also `!include` the icon libraries (AWS, Azure). Evaluating `!define` does
  not draw them, and bundling them is a separate decision.
- Resolved: `Parse::syntax` is the source's own tree. A document with directives also keeps the
  tree of its expanded text, which lowering reads, and a source map from expanded ranges to
  source ranges for diagnostics and node mentions. Drawing edits are refused on such a document.
  A document whose only preprocessor use is `%name(...)` calls in text that leave every line as
  written, with nothing to report (an unclosed `%f(`), has no expansion and stays editable.

## PPRE-5 The C4 library

`!include <C4/C4_Context>`, `C4_Container`, `C4_Component`, `C4_Deployment`, and `C4_Dynamic`, by
that name or by the URL or path of the file (the last part of it, in any case, with or without
`.puml`), read no file: the macros of C4-PlantUML
(<https://github.com/plantuml-stdlib/C4-PlantUML>) are built in (`plantuml/c4lib.rs`), all of
them whichever file is named. A call at the start of a line becomes the lines of a component
diagram, so notes, links, `together`, and the layout work as in one, and a problem in them is
reported at the call (PPRE-2). Text after a call, such as `{` or `#pink`, joins the last of the lines;
after a macro that draws nothing it is an error. Test: `text_after_a_macro`.

- `Person`, `System`, `Container`, and `Component`, with `Db`, `Queue`, and `_Ext`: a person,
  rectangle, database, or queue in the library's colors, with its label in bold, `[technology]`
  (`[type]` for people and systems) in italics, and its description, wrapped at 26 columns. The
  kind is its stereotype, unless the document asks for a legend or hides stereotypes.
- `Boundary` and the other boundaries, with a dashed border, and `Deployment_Node` and `Node`:
  containers in the theme's colors.
- `Rel`, `BiRel`, `RelIndex`, and their `_Back`, `_Neighbor`, `_Back_Neighbor`, and direction
  forms: links. With `C4_Dynamic` each has a number, which `$index`, `Index()`, `LastIndex()`,
  `SetIndex()`, `increment()`, and `setIndex()` change.
- `Lay_*` and `Lay_Distance` are hidden links; `LAYOUT_LEFT_RIGHT`, `LAYOUT_LANDSCAPE`, and
  `LAYOUT_TOP_DOWN` set the direction.
- `SHOW_LEGEND`, `SHOW_FLOATING_LEGEND`, and `LAYOUT_WITH_LEGEND` add a legend of the kinds and
  tags drawn, each in its colors, at the lower right.
- `AddElementTag` and the other tag macros, `UpdateElementStyle`, `UpdateBoundaryStyle`,
  `AddRelTag`, and `UpdateRelStyle` set colors and line styles, for the calls after them.

Arguments are given by position or by name (`$tags="v2"`). `$link` is the link of an element,
boundary, deployment node, or relation (PUML-7). Icons (`$sprite`) and
shapes (`$shape`) are not drawn, nor are the properties of `AddProperty`, which is a warning. In a
document that includes the library, an `!include` of a URL or of another library, or of any file
when none can be read (PPRE-6), is a warning: it holds icons.
`C4_Sequence` is not built in, so including it is an error. Tests: `plantuml/c4lib.rs`, and the
`c4_library` fixture.

## PPRE-6 Included files

`diagram::lower_in(src, lang, dir)` and `plantuml::parse_in(src, dir)` read the files a document
includes; `lower`, `lower_as`, and `parse` read none, and an include is then an error ("`!include`
reads a file, and this diagram is in no directory to read it from"). So the wasm module, which has no
files, and an Untitled document read none. A name is joined to the directory of the file that names
it: `dir` for the document, and an included file's own for the names in it. It may be in quotes, and
its variables and defines are expanded.

- `!include FILE` runs the lines between the `@start` and `@end` lines of the file's first diagram, or
  all of them when it has no `@start` line, as if they were in the document. A file is taken once;
  a later `!include` of it does nothing.
- `!include FILE!N` and `!include FILE!ID` take the diagram numbered N from 0, or the one whose
  `@start` line has `(id=ID)`, or a `@startdef` block of the file.
- `!include_many` takes a file each time, and `!include_once` is an error on a repeat.
- `!includesub FILE!NAME` runs the lines between `!startsub NAME` and `!endsub`, every such part.
- `@startdef` blocks of an included file can be included by name from then on, as the document's own.

Only files with a PlantUML extension (`.puml`, `.plantuml`, `.iuml`, `.pu`) are read, so a diagram
from elsewhere cannot draw the text of any other file its reader has. A file that is missing, not a
regular file, not UTF-8, or too large (PPRE-3), or that has no such part, is an error at the include,
and the rest is drawn. A problem inside a file is reported at the document's include line with "in
`FILE`: " before its message, since every range is in the document (PPRE-2).

`Lowered::files` lists the files read and those that could not be, each with the modification time and
length it had just before (`plantuml::Included::changed`). The command line reads the files beside
the input, or for stdin those of the current directory; a Markdown file's blocks, those beside it;
and `--watch` draws again when one changes (CLI-10). A directory run passes over `.iuml` files with
no `@start` line (CLI-9). The editor polls them with the document and
draws again, keeping unsaved edits. `sirene lsp` reads the files beside a `file:` document, as they
are on disk, on each change of the document.

Tests: `crates/sirene-core/tests/includes.rs`, `plantuml/include.rs`, `includes` and
`watch_an_included_file` in `crates/sirene/tests/cli.rs`, `included_files` in
`crates/sirene/tests/lsp.rs`, and `included_files_are_polled` in `crates/sirene-gui/src/document.rs`.
