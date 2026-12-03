# PlantUML Wire and Board

PlantUML `@startwire` (wire or block diagrams) and `@startboard` (board or story map) documents
(PUML-2). Both are beta in PlantUML and have no page in its reference: the grammar is in its
Java sources (`net.sourceforge.plantuml.wire` and `net.sourceforge.plantuml.board`) and in the
unofficial wiki. Board is drawn; wire is an error naming the kind.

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
any column.

## PWIRE-2 Wire grammar

Statements read from the command classes (regexes simplified):

- `* NAME [WxH] #color`: a box; the size separator is `x` or `*`; size and color optional.
- `spot NAME(X,Y) #color`: a named anchor; X and Y are `N`, `N%`, or `N%+M` (signed).
- `goto(X,Y)`: unsigned integers; `move(DX,DY)`: signed integers.
- a line of only `-`: starts a new column.
- `print(%TEXT%)`: draws text.
- `A(x,y) STYLE B(x,y) #color : label`: a link, with STYLE one of `-`, `--`, `==`, `->`, `<-`,
  `<->`, and similar; optional port coordinates as in `spot`.

Not read yet: `WireDiagram`, `WOrientation`, `WLinkType`, `WCursor` (the cursor model behind
`goto` and `move`, and which link styles run vertically). The meaning of `goto`, `move`, and
`spot` is inferred from names only, so none of it is specified until those files are read.

## PWIRE-3 Status

Board: built. Wire: research; it needs the cursor model first. Fixtures are written for sirene
(PUML-5).

## PWIRE-4 Until then

`@startwire` stays an error naming the kind, so no source silently draws wrong.

## PWIRE-5 Open questions

- Whether either grammar is stable enough to follow; a beta that changes between releases
  would make a spec go stale.
- Whether `@startwire` and `@startboard` exist in the PlantUML release users run (the start tags
  were not read from `DiagramType`).
