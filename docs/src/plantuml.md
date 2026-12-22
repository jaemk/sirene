# PlantUML

sirene draws PlantUML diagrams as images and as text, with its own layouts:

```plantuml
@startuml
actor User
participant Server
User -> Server : log in
Server --> User : token
@enduml
```

A `.puml`, `.plantuml`, `.pu`, or `.iuml` file, a `plantuml` or `puml` block in Markdown, and any
source given with `--lang plantuml` is PlantUML; so is stdin or another file with an `@start`
line (text before it is ignored). Directories are scanned for those extensions. Inside
`@startuml`, the kind is picked from the statements, as PlantUML does; a keyword written as a
message's sender (`File -> Server`, `Node -> B`) is a participant name. In the editor the drawing
side of a use case, component, or deployment diagram takes adding, renaming, connecting, and
deleting elements and links; other PlantUML kinds are read-only there. Only the first `@start`
... `@end` block in a file is drawn.

## Kinds

| Kind | Start |
|---|---|
| Sequence | `@startuml` with participants and messages, and anything no other row matches |
| Activity, with swimlanes | `@startuml` with `start`, `:action;`, `if`, `while`, `fork`, `\|Lane\|` |
| Class and object | `@startuml` with `class`, `interface`, `enum`, `object`, `map` |
| State | `@startuml` with `state`, `[*]` |
| Use case, component, and deployment | `@startuml` with `usecase`, `(Name)`, `component`, `[Name]`, `node`, `cloud`, ... |
| Timing | `@startuml` with `robust`, `concise`, `clock`, `binary`, `analog` |
| Network | `nwdiag { ... }` in `@startuml` or `@startnwdiag` |
| Mindmap and WBS | `@startmindmap`, `@startwbs` |
| Gantt | `@startgantt`, or `@startuml` with `[Task] lasts ...` or `Project starts ...` |
| JSON and YAML | `@startjson`, `@startyaml` |
| DOT | `@startdot` |
| EBNF and regular expressions | `@startebnf`, `@startregex` |
| Chen entity-relationship | `@startchen` |
| Chronology | `@startchronology` |
| File trees | `@startfiles` |
| Salt wireframes | `@startsalt` |
| Ditaa | `@startditaa` |
| Creole text | `@startcreole` |
| Board | `@startboard` |
| Wire | `@startwire` |

`actor` and `database` alone do not pick a kind: a diagram of actors and arrows is a sequence
diagram until a use case or component appears. The [examples](examples.md) include a sequence,
class, activity, and timing diagram. See
`spec/plantuml.md` and the `spec/plantuml-*.md` pages for what each kind reads.

## Sequence diagrams

Colors are read on participants (`participant A #gold`), arrows (`A -[#red,bold]> B`), activation
bars (`A -> B ++ #pink`, `activate A #pink`), notes (`note left #yellow : text`), and frames
(`alt#gold #aqua text`, `else #pink`). `& C -> D` draws a message in the row of the one before it.
`autoactivate on` activates the target of each message until `autoactivate off`.

## Gantt charts and mindmaps

`[Task] is colored in Lavender/LightBlue` sets a bar's fill and outline.
`2026-01-05 to 2026-01-09 are colored in salmon`, `2026-01-05 and 9 days are ...`,
`then 10 days are ...`, and `saturday are ...` color days behind the bars. Mindmap lines take
`*`, `#`, `+`, or `-` marks, and `**[#orange] text` fills a node.

```plantuml
@startgantt
Project starts 2026-01-05
[Design] lasts 4 days
[Design] is colored in Lavender/SlateBlue
then [Build] lasts 6 days
2026-01-08 to 2026-01-09 are colored in salmon
@endgantt
```

## File trees

`@startfiles` takes paths from the root (`/src/main.rs`), indented names, or the output of `tree`
pasted as it is. `:::highlight`, `icon(name)`, and `## text` may follow a name.

```plantuml
@startfiles
.
├── src/
│   ├── main.rs :::highlight ## the entry point
│   └── lib.rs
└── Cargo.toml
@endfiles
```

## Salt

`@startsalt` draws a `{ ... }` grid: `|` between columns and a line per row. Cells are text,
buttons `[ OK ]`, checkboxes `[X] text` and `[ ] text`, radio buttons `(X) text` and `( ) text`,
text fields `"text"`, droplists `^text^`, and nested grids. The character after `{` picks the
lines: `#` all, `!` between columns, `-` between rows, `+` around the grid; `{^"Title"` is a
group box. `..`, `==`, `~~`, and `--` alone in a cell draw a rule across the row. `{/ a | b }`
draws tabs, `{* File | Edit }` a menu bar, `{T` a tree (one item per line, `+` per level), and
`{S`, `{SI`, and `{S-` scroll bars (both, vertical, horizontal). Menu drop-downs are not drawn;
icons and sprites are drawn as text.

```plantuml
@startsalt
{#
Login | "user"
Password | "****"
[X] Remember me | [ OK ]
}
@endsalt
```

## Ditaa

`@startditaa` reads ASCII art: a closed outline of `+`, `-`, and `|` is a box (`/` and `\`
corners round it, `=` and `:` dash it), `-` and `|` runs are lines, `>`, `<`, `^`, and `v` end
them as arrowheads, and other text stays where it is. `cRED`, `cGRE`, `cBLU`, `cPNK`, `cYEL`,
`cBLK`, `cGRY`, `cWHT`, and `cXXX` (hex) in a box fill it. A shape tag in a box sets its outline:
`{c}` diamond, `{d}` document, `{io}` parallelogram, `{mo}` and `{tr}` trapezoids, `{o}`
ellipse, `{s}` cylinder. `scale=N` follows `@startditaa`.

```plantuml
@startditaa
+--------+    +--------+
| Client |--->| Server |
| cBLU   |    | cGRE   |
+--------+    +--------+
@endditaa
```

## Creole

`@startcreole` draws its lines as formatted text, read as a `header`'s are: `= heading`
(through `====`), `**bold**`, `//italic//`, `__underline__`, `--strike--`, `<color:red>`,
`<size:18>`, `<back:yellow>`, `*` and `#` lists, `----` rules, `|= a | b |` tables, and
`<latex>`/`<math>` formulas.

The text of the other diagrams (labels, messages, class members, notes) reads the same markup.
Bold, italic, `<color:red>`, headings, lists, and table rows are drawn; underline, strike,
monospace, size, and background are read and dropped. `<U+2713>` and `<:1f600:>` are characters.
Icons (`<&key>`), sprites (`<$name>`), named emoji, and `<img:...>` are left out with a warning.

```plantuml
@startcreole
= Release notes
* **Faster** layout
* //New// themes
@endcreole
```

## Board

`@startboard` draws columns of cards as a grid. A line with no `+` starts a column, and `+ text`
adds a card under it; `++` nests a card under the latest card with fewer `+`. A card after the
first at the same level opens a new sub-column. A `+` line before any column is an error.

```plantuml
@startboard
Todo
+ Write spec
++ Review
Doing
+ Implement
@endboard
```

## Wire

`@startwire` places components with a cursor. `* NAME [WxH] #color` adds a box below the last
one (100x100 without a size), a leading space nests it in the box above, and a line of `-` starts
a new column. `goto(X, Y)` and `move(DX, DY)` move the cursor, and `print("text")` draws text at
it. `spot NAME(X, Y)` marks a point of a box, as pixels or `N%`. `A -> B : label` links the
right edge of `A` to the left edge of `B`, and `A --> B` the bottom edge of `A` to the top edge
of `B`; `=` styles draw a wide bus.

```plantuml
@startwire
* Client
* Server [120x60] #lightblue
-
* Database
Client -> Database : query
@endwire
```

## Math

`<latex>...</latex>` in label text is a LaTeX formula and `<math>...</math>` an AsciiMath
formula, set in text style on the text's baseline (any case; several per line, mixed freely). It is read in sequence participants, messages, and notes, and in
the node, edge, and note labels of activity, class, state, component, use case, deployment,
WBS, Chen, and network diagrams. An unclosed tag is text; a formula that does not typeset is
drawn as its source with a diagnostic. `$$...$$` is text. Class and state rows,
edge-end labels, and titles are not read. It needs the `math` feature. `@startlatex` and
`@startmath` (AsciiMath) each draw one formula.

## Preprocessor

These are evaluated before the diagram is read: `!define NAME value`, `!define NAME(a, b) body`,
`!definelong` ... `!enddefinelong`, `!undef`, `$variable = value` (also `!$variable = value`,
`?=`, and `!global`), `!if`, `!ifdef`, `!ifndef`, `!elseif`, `!else`, `!endif`, `!while` ...
`!endwhile`, `!function` and `!procedure` with `!return` (also the one-line
`!function $f($a) !return $a + 1`), and the builtins `%strlen`, `%substr`, `%strpos`, `%upper`,
`%lower`, `%string`, `%intval`, `%boolval`, `%not`, `%true`, `%false`, `%chr`, `%ord`, `%mod`,
`%dec2hex`, `%hex2dec`, `%newline` (also `%n` and `%breakline`), `%variable_exists`, and
`%function_exists`. Expressions have integers, strings, `+ - * /`, comparisons, `&&`, `||`, and
`!`. Another `%name(...)` is an error in an expression and a warning in text, where it is kept
as written. A `%name(...)` call in text is evaluated whether or not the document has other
preprocessor lines. Lines in a `/' ... '/` comment are not evaluated. An `!if` with no `!endif`
is an error.

`@startdef ID` ... `@enddef` blocks of the same file are included with `!includedef ID` or
`!include !ID`. A file of only `@startdef` blocks draws nothing.

A problem on an expanded line is reported at the directive or call that produced it. Calls,
defines, includes, and `!while` loops nest at most 64 deep, expressions at most 64 deep,
`!while` runs at most 10,000 iterations in total, functions are called and defines expanded at
most 100,000 times each, the expanded text is at most 16 MiB, variables hold at most 64 MiB of
text, and `+`, comparisons, and builtins copy or compare at most 256 MiB of text in total; past a
limit expansion stops with an error. A document with preprocessor lines, or with a `%name(...)`
call that changes its text or is reported, is drawn but not edited in the drawing.

## Appearance

`skinparam` (one line, or a `{` block, also nested) and `<style>` blocks set colors. A setting
with no element sets the whole diagram: `BackgroundColor`, `BorderColor` (nodes), `FontColor`,
`FontSize`, and `ArrowColor`. A setting for an element sets that kind of element:
`rectangleBackgroundColor`, `classBorderColor`, `noteFontColor`, ... in use case, component,
deployment, class, state, and activity diagrams, with `BackgroundColor`, `BorderColor`, and
`FontColor`; `ParticipantBackgroundColor` and the same in sequence diagrams. In class diagrams
each declaration keyword (`class`, `interface`, `enum`, ...) and `package` is an element; in
state diagrams `state`, and in activity diagrams `activity` (the actions), style no start, end,
choice, or fork shapes. An element the diagram does not draw is a warning. Settings inside a
closed note, legend, header, footer, title, or ref block are text. In a `<style>` block,
`LineColor` is the border color, and `root`, `document`, and `...Diagram` selectors name no
element. A color is a name, `#RRGGBB`, or a gradient (its first color); an element's own
`#color` wins. An element's `BorderThickness` (`LineThickness` in `<style>`, 0 to 32) and
`LineStyle` (`dashed`, `dotted`, `solid`, or `dash-gap` such as `8-3`) set its border width and
dashes, and its `RoundCorner` (0 to 32) sets the corner radius of rectangles, except in
sequence diagrams. In use case diagrams `skinparam actorStyle awesome` or `hollow` sets the actor
shape. Every other setting is a warning naming it (`linetype` included: edges keep sirene's
routing), and so are `!theme` and `<style>` selectors other than element names.

## Errors

Syntax a kind does not read is an error on its line; a construct that is read but not drawn
(an `autonumber` format, an unknown attribute, `manual time-axis`) is a warning.
`!include`, `!includeurl`, `!includesub`, `!include_many`, `!include_once`, and `!import` are
errors, since sirene reads no other files, and so are the `%` builtins that read the environment
(`%getenv`, `%load_json`, ...); other `!` lines (`!theme`, ...) are warnings and skipped, and
`!pragma` is skipped. A second `@start` block in a file is a warning. Blocks (packages, containers, `if`,
`while`, partitions, Salt grids, ...) nest at most 64 deep: a deeper block is left out through its
closer, with one error, and the rest is drawn.

## Not drawn

Any other
`@start` word is an error naming the kind. So is the older activity syntax (`(*) --> "First"`);
use `start` and `:action;`. The standard libraries (`!include <C4/C4_Container>`) are not
available, so the macros they define are not either. The layouts are sirene's, not PlantUML's.
