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
break inside the text around them (a written `\n`), never the end of a statement. Not evaluated, and still an error naming the directive:
`!include` forms that read a file, the network, or a standard library other than C4 (PPRE-5),
`!import`, `!exec`, and `%getenv`, `%load_json`, `%date`, `%now`, and the other builtins that
read the environment or the clock. Another `%name(...)` is an error in an expression, and in
text a warning, kept as written. A `%name(...)` call in text is evaluated and reported whether
or not the document has a directive line. An `!if` with no `!endif` is an error at the `!if`
("unclosed `!if`: expected `!endif`"). Lines in a `/' ... '/` comment are not evaluated. An
`!includedef ID` and `!include !ID` of a `@startdef ... @enddef` block in the same file is
evaluated. A `@startdef` document draws nothing and has no diagnostics of its own.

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
  100,000 times"), and defines and `!includedef` blocks are expanded at most 100,000 times
  ("defines and includes are expanded more than 100,000 times").
- The expanded text is at most 16 MiB ("the expanded text is over 16 MiB"), and so is one text
  value ("the text is over 16 MiB").
- Variables, call arguments, and partial results hold at most 64 MiB of text at once ("the
  preprocessor holds more than 64 MiB of text").
- `+` on text, comparisons of text, and builtins copy or read at most 256 MiB of text in total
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
reported at the call (PPRE-2).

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
document that includes the library, an `!include` of another file is a warning: it holds icons.
`C4_Sequence` is not built in, so including it is an error. Tests: `plantuml/c4lib.rs`, and the
`c4_library` fixture.
