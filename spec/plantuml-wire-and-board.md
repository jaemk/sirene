# PlantUML Wire and Board

PlantUML `@startwire` (wire or block diagrams) and `@startboard` (board or story map) documents
(PUML-2). Both are beta in PlantUML and have no page in its reference: the grammar is in its
Java sources (`net.sourceforge.plantuml.wire` and `net.sourceforge.plantuml.board`) and in the
unofficial wiki. Both are drawn, with `title`, `header`, and the other decorations around them
(PCOM-1) and the settings of the whole diagram read (PUML-4).

## PWIRE-1 Board grammar

One statement, `^(\++)\s*(\S.*)$`. A line with no `+` starts a column (an activity) titled by the
line; a line with N leading `+` adds a card at depth N to the last column. A `+` line before any
column is an error here (PlantUML fails on it). Example:

```
@startboard
Todo
+ Write spec
++ Review
Doing
+ Implement
@endboard
```

Placement, from `BoardDiagram`, `Activity`, and `BNode`: a card's parent is the latest earlier
card of the column with a smaller depth, and its row is its depth (the title is row 0). A first
child shares its parent's sub-column; each later sibling opens a new sub-column right of all so
far. PlantUML draws 150x70 gray cards on a 170x90 grid with dashed row separators and does not
wrap text. sirene draws the grid as a Salt wireframe with a line around every cell, one cell per
card and empty cells elsewhere; a `+` line with no text is an error, as is a `+` card before
any column and a card with more than 32 `+`.

## PWIRE-2 Wire grammar

Statements, from the command classes of `net.sourceforge.plantuml.wire`:

- `* NAME [WxH] #color`: a component, `x` or `*` between the sizes. Leading spaces nest it: a
  level is one space or tab, or each run of four spaces, and a component of level N goes into the
  last component of level N-1. A name is unique within its container; `_` in it draws as a space.
- `spot NAME(X, Y) #color`: a 5 px dot, red by default, at `(X, Y)` from the top left of the
  component `NAME` (a dotted path `A.B` names a nested one). A coordinate is `N` pixels, `N%` of
  the component's width (for X) or height (for Y), or `N%+M` and `N%-M`. With no coordinates it
  is the top left.
- `goto(X, Y)` (whole numbers, not negative) sets the cursor, and `move(DX, DY)` moves it.
- a line of only `-` starts a new column.
- `print("text")` draws text at the cursor, `\n` between lines.
- `A(X, Y) STYLE B #color : label` is a link: STYLE is `-`, `--`, `=`, `==`, each with a `<` before
  or a `>` after for an arrowhead. `-` (or `=`) runs right from `A` to the left edge of `B`; `--`
  (or `==`) runs down from `A` to the top edge of `B`. A `=` style is a bus, a 10 px band, and a
  `-` style a line. Without `(X, Y)` it leaves `A` at `5` px from the top of its right edge (or
  the left of its bottom edge), and each link after the first from the same side starts 15 px
  further on (25 px for a bus).

Layout, from `WBlock` and `WCursor`: every component, the root included, has a cursor starting
at `(10, 10)` in its own corner. A component takes the cursor, 10 px below it, and the cursor
moves 10 px past that; the next component or `print` first moves it past the height of the one
placed last, so components stack with 20 px between them. `goto` clears that pending height and
`move` keeps it. A new column starts at the right edge of the widest component plus 20 px and
10 px from the top. A component is 100x100 unless it has `[WxH]` or components in it, where it is
as large as they need plus 10 px. The root is that size too, and a component's name is drawn 5 px
from its left at the top, in 12 px text, black over any `#color` fill.

A link label is 10 px text: on the line (white behind it) for `-`, on the band for `=`, at 4 px
from the start for `->`, 4 px from the end for `<-`, and centered otherwise. A bus band spans
from the start point to 10 px across it, heads 15 px long; a line has 5 px heads.

sirene follows this, with these differences: PlantUML builds the label of a down link but never
draws it, and sirene draws it beside the line; and the scene grows to hold text, spots, links, and
link labels that fall past the last component, and moves everything right or down when a label
(one wider than a backward or centered link) would start left of or above the scene. The text form
is the same layout on a grid of 8 by 16 pixel cells, with a link's label on the row above it.

A component that exists already, a name no component has, a level with no component to enter,
a size that is not a number from 0 to 20000, and any other line are errors on that line. A link
whose end is before its start (a target left of an `-` link's source, or above a `--` link's)
is a warning and is not drawn.

## PWIRE-3 Status

Done. Fixtures are written for sirene (PUML-5).

## PWIRE-4 Open questions

- Whether either grammar is stable enough to follow; a beta that changes between releases
  would make a spec go stale.
- The delimiter `print` accepts: PlantUML's pattern writes it as `[%g]`, a class that PlantUML
  expands to the double quote; sirene takes `"` only.
