# PlantUML Timing Diagrams

PlantUML timing diagrams (PUML-2), lowered to the timing model (TIMING-1)
(`sirene_core::plantuml`). Reference: <https://plantuml.com/timing-diagram>. Tests: unit tests
in `crates/sirene-core/src/plantuml/timing.rs`, and the fixtures `timing.puml` and
`errors/timing.puml` with `crates/sirene-core/tests/plantuml.rs`.

## PTIM-1 Signals

`robust`, `concise`, `rectangle`, `binary`, `clock`, and `analog` declare a signal:
`robust "Label" as ID`. A clock takes `with period N`, and optionally `pulse N` and `offset N`;
an analog signal takes `between LOW and HIGH`, or `from LOW to HIGH`. `as ID` may also follow these
clauses, as in `analog "VCC" between -4.5 and 6.5 as VCC`. A `#color` after a concise or rectangle
signal fills its states that have none of their own. `compact` before a declaration, `mode compact`,
and stereotypes are accepted and not drawn. `ID has a, b, c` and `ID has "Label" as name`
declare states in order and their labels.

## PTIM-2 Moments

`@100` sets the current moment; `@+50` adds to it; `@100 as :name` names it (a later name
replaces an earlier one), and `:name`, `:name+5`, and `:name-5` refer to it; the offset follows
the last `+` or `-`, so a name may hold `-`. Moments and numbers are within 1e15. `@clk*2` is two periods of the clock `clk`. Dates
(`@2019/07/02`) and times of day (`@1:15:00`) are moments in seconds, labeled on the axis as
written; a day past its month's end (`@2019/02/30`) is not a moment. `@ID` starts lines of `TIME is VALUE` for that signal, up to the next `@` line.

## PTIM-3 Changes

`ID is VALUE` changes a signal at the current moment, and `ID@TIME is VALUE` at another.
`{hidden}` hides it, `{-}` and `{a,b}` make it undefined, `#color` fills a concise or rectangle state,
and `: text` adds a note at the change. In quotes a `#`, an arrow, or a `:` is text. A binary value is
`high` or `low` (`1`, `true`, `on`, and `0`, `false`, `off`; any other is a warning, and low); an
analog value is a number.

## PTIM-4 Messages, constraints, highlights, and notes

- `A -> B : text`, `A -> B@+50 : text`, `A@100 -> B@350 : text`: messages.
- `A@0 <-> @50 : {50 ms}` and `@200 <-> @+150 : {150 ms}`: constraints on a signal or under
  the axis.
- The arrow is the first one outside quotes and before the caption, so `A is x : a -> b` is a change
  with a note; `-->` and `<-->` are the same as `->` and `<->`. A style (`-[#red]>`) is a warning.
  Test: `arrows`.
- `highlight 200 to 450 #Gold;line:DimGrey : caption`, with moments or `:name` anchors. `line:` draws
  dashed lines in that color at the two moments (`Highlight::stroke`).
- `note top of ID : text` and `note bottom of ID` ... `end note`, with the parts of PCLS-8 after the
  name; a note's color is a warning.
- `hide time-axis` hides the axis.

A `<latex>` or `<math>` tag is read as a formula in the title, signal names (quoted), state
labels, change notes, notes, message, constraint, and highlight labels (PCREO-3). Each row grows
to its formula, in the scene and in text; a failing formula is one error on its body.

## PTIM-5 Diagnostics

A redeclared signal, a clock with no period, a bad `between`, an unknown word in a
declaration, an unknown signal or anchor, an unreadable moment, an analog value that is not a
number, a `<<` without its `>>`, text after a statement (`@100 as :a nope`), and an unknown line are
errors. A change to a clock, a clock spanning more than 1000 periods, an unknown color, a part of a
color that is not drawn, and a color on a state of another kind are warnings, and so are the
statements for the axis and the rows that are not drawn: `manual time-axis`, `break A to B`, `use date
format`, `time axis unit`, `ID ticks every N`, `ID ticks num on multiple N`, and `ID is N pixels
height`. Tests: `colors`, `layout_statements_warn`, `leftover_text`.
