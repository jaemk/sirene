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
| C4 | `@startuml` with `!include <C4/C4_Container>` or another file of the library |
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
(`alt#gold #aqua text`, `else #pink`); on participants and notes `line:color` and `text:color` may
follow (`#gold;line:red;text:navy`). `& C -> D` draws a message in the row of the one before it, and
`note top` and `note bottom` go above and below the message before them. `partition Name` ... `end`
is a frame like `group`, and `also` divides one like `else`.
`autoactivate on` activates the target of each message until `autoactivate off`.

`autonumber` numbers the messages, `autonumber 10 5` from 10 by fives, and `autonumber 1.1` by parts
(`autonumber inc A` starts the next first part). A format such as `autonumber "<b>[000]"` draws the
number as text before the message's. `autonumber stop` and `autonumber resume` pause it, and
`%autonumber%` in a message or note is the latest number. `hide footbox` drops the headers at the
bottom, and `hide unlinked` the participants nothing names.

```plantuml
@startuml
autonumber "<b>[00]"
actor User
participant Shop [
  =Shop
  orders and stock
]
database Orders
User -> Shop ++ : order
Shop -> Orders : save
note right : kept as %autonumber%
return confirmed
@enduml
```

## Class diagrams

`class`, `interface`, `enum`, `abstract class`, `object`, and the like declare a box, with members
one per line in `{ ... }` or as `A : member`. A member with `(` is a method. `--` or `.. title ..`
in a body starts another compartment. `extends` and `implements` after a name are links, as are
`<|--` (extends), `<|..` (implements), `*--` (composition), `o--` (aggregation), `-->`, `..>`,
and the crow's feet `||--o{`, with quoted multiplicities beside the ends. `package` and
`namespace` draw a frame.

`hide empty members` drops the empty compartments, and `hide members`, `fields`, or `methods` all of
them. A line can be for one class, a keyword, or a stereotype (`show Order fields`,
`hide interface fields`, `hide <<Entity>> methods`), or for a visibility (`hide private members`).

```plantuml
@startuml
interface Payable {
  +total() : Money
}
class Order {
  -id : UUID
  +total() : Money
}
enum Status {
  OPEN
  PAID
}
Payable <|.. Order
Order "1" *-- "many" Item : lines
Order --> Status
@enduml
```

## Activity diagrams

`:text;` is an action, between `start` and `stop` or `end`. `if`/`elseif`/`else`/`endif`,
`switch`, `while`, `repeat`, `fork`, and `split` branch and loop; `|Lane|` starts or returns to a
swimlane, and `partition Name { ... }` draws a frame. After an action, `<<#pink>>` fills it and
`<<procedure>>`, `<<input>>`, `<<output>>`, and the like set its shape; the colors also go after
`start`, `stop`, `if`, `while`, `repeat`, `switch`, and `fork`.

```plantuml
@startuml
start
:Read the order; <<input>>
if (In stock?) then (yes)
  :Ship it; <<#palegreen>>
else (no)
  :Order more;
endif
while (Unpaid?) is (yes)
  :Send a reminder;
endwhile (no)
stop
@enduml
```

## State diagrams

`[*]` is the start as a source and the end as a target. `state Name { ... }` is a composite state,
with `--` lines between concurrent regions, and `<<choice>>`, `<<fork>>`, and `<<join>>` after a
state's name set its shape.

```plantuml
@startuml
[*] --> Idle
Idle --> Running : start
state Running {
  [*] --> Fetch
  Fetch --> Build : ok
}
Running --> Idle : cancel
Running --> [*] : done
@enduml
```

## Use case, component, and deployment diagrams

`:Name:` or `actor` is an actor, `(Name)` a use case, `[Name]` a component, and `() Name` an
interface; `node`, `cloud`, `database`, `queue`, `folder`, `artifact`, and the like draw their
shape, or a frame around the elements in `{ ... }`. `as Id` names an element for its links.
`archimate #Technology "Server" as srv` is a rectangle in the color of one of ArchiMate's layers.

```plantuml
@startuml
actor User
cloud Internet {
  [Web app] as web
}
node Backend {
  [API] as api
  database Orders
}
User --> web
web --> api : HTTPS
api --> Orders
@enduml
```

In class diagrams too, `remove` leaves out elements with their links: by name (`remove test.*`),
stereotype (`remove <<Draft>>`), or a `$tag` written after the name of a declaration, or those with
no link (`remove @unlinked`). `restore` brings some back, so `remove *` and then `restore $v2` draws
only what has the tag. `hide` and `show` do the same:

```plantuml
@startuml
[Web app] as web $v2
[Old API] as old $v1
[API] as api $v2
database Orders $v1 $v2
web --> old
web --> api
old --> Orders
api --> Orders
remove $v1
restore $v2
@enduml
```

In all four, `-->` puts its target on the next rank and `->` to the right of its source;
`-left->`, `-right->`, `-up->`, and `-down->` pick a side, and `-[#red,dashed]->` sets the color and
line. `A -[hidden]right- B` places B without drawing a line.
`note left of X : text` (or `right`, `top`, `bottom`) adds a note, whose text may also be on lines up
to `end note`, or in `{` and `}`. `left to right direction` turns the diagram.

```plantuml
@startuml
[Browser] -right-> [API] : HTTPS
[API] -right-> [Queue] : publish
[API] -down-> [Orders]
[Queue] -down-> [Worker]
[Worker] -left-> [Orders] : save
@enduml
```

Except in activity diagrams, a `#color` after a name fills the element, frame, or note. More parts
follow with `;`: `line:color`, `text:color`, and `line.dashed`, `line.dotted`, or `line.bold`. After
the target of a link they set its line and label. `##[dashed]blue` sets a border alone.

```plantuml
@startuml
node Web #aliceblue;line:blue;text:navy
node Worker ##[dashed]gray
database Orders #palegreen;line:green;line.bold
Web --> Orders : reads
Web --> Worker #line:red;line.dashed;text:red : retries
@enduml
```

## C4 diagrams

The macros of [C4-PlantUML](https://github.com/plantuml-stdlib/C4-PlantUML) are built in. Include
the library as usual, by name (`!include <C4/C4_Container>`) or by its URL; nothing is downloaded.
`C4_Context`, `C4_Container`, `C4_Component`, `C4_Deployment`, and `C4_Dynamic`, whose relations are
numbered, are read; `C4_Sequence` is not.

```plantuml
@startuml
!include <C4/C4_Container>
Person(customer, "Customer", "Has an account")
System_Boundary(bank, "Banking") {
  Container(web, "Web app", "Rust", "Serves the pages")
  ContainerDb(db, "Database", "Postgres", "Accounts and payments")
}
System_Ext(mail, "Mail service")
Rel(customer, web, "Uses", "HTTPS")
Rel(web, db, "Reads and writes")
Rel_R(web, mail, "Sends mail")
SHOW_LEGEND()
@enduml
```

Elements, boundaries, deployment nodes, relations with a direction, `Lay_*`, `LAYOUT_*`, the legend,
and the tag and style macros (`AddElementTag`, `UpdateRelStyle`, ...) are drawn. Icons (`$sprite`),
and properties (`AddProperty`) are left out. For C4 in Mermaid, see
[C4 diagrams](c4.md).

## Gantt charts and mindmaps

`[Task] is colored in Lavender/LightBlue` sets a bar's fill and outline.
Dates may also be written out (`the 5th of january 2026`).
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
(through `====`), `**bold**`, `//italic//`, `__underline__`, `~~wave~~` (a straight
underline), `--strike--`, `<color:red>`,
`<size:18>`, `<back:yellow>`, `*` and `#` lists, `----` rules, `|= a | b |` tables, and
`<latex>`/`<math>` formulas. `<#pink>` first in a table cell colors the cell, and before a row
colors the row.

The text of the other diagrams (labels, messages, class members, notes, titles) reads the same
markup, except in Salt, wire, board, file tree, DOT, EBNF, and regular expression documents.
`""monospace""` is drawn in the normal font, and text output has none of the styles. A `~` before a
marker makes it text (`~**two stars~**`). `[[url text]]` shows its text (see [Links](#links)). `<U+2713>` and
`<:1f600:>` are characters.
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

## Titles, headers, and legends

`title text` is drawn above the diagram, `header text` over that at the right, `caption text`
under the diagram, and `footer text` at the bottom; `left`, `center`, or `right` before `header`
or `footer` sets its side. `legend` and the lines up to `end legend` are a box under the diagram;
`legend top left` names another edge or corner. `title`, `header`, and `footer` alone on a line
also take the lines up to `end title`, `end header`, or `end footer`. The text is Creole, and `\n`
starts a new line, as in labels. A diagram is one page, so `%page%` and `%lastpage%` in a header
or footer are 1.

```plantuml
@startuml
left header Orders
title How an order\nis paid
Client -> Shop : order
Shop -> Bank : charge
legend right
All amounts in EUR
end legend
@enduml
```

They work in every kind but `@startcreole`, `@startditaa`, `@startlatex`, and `@startmath`. The
title of a `@startdot` graph is its `label`, and in `@startregex`, where any other line is an
expression, only a one-line `title` and the forms with an `end` line are read.

## Links

`[[url]]` after an element, package, connection, transition, message, participant, or action makes it
a [link](syntax.md#links) in SVG and PDF output. `[[url{tooltip}]]` also gives it a tooltip, and
`url of A is [[url]]` does the same on a line of its own:

```plantuml
@startuml
participant Client
participant Shop [[https://example.com/shop{The shop's API}]]
Client -> Shop [[https://example.com/orders]] : order
url of Client is [[https://example.com/client]]
@enduml
```

A `[[url text]]` in the text of an item is drawn as its text, and is the link of the whole item when
it has no other. In a Gantt chart write `[Task] links to [[url]]`, and in C4 diagrams `$link`. Links
in notes, titles, and class members, and in mindmaps, JSON, and YAML, are not links in the output.

## Math

`<latex>...</latex>` in a text is a LaTeX formula and `<math>...</math>` an AsciiMath formula,
set in text style on the text's baseline (any case; several per line, mixed freely). They are
read wherever [Creole](#creole) is: in labels, messages, class and state rows, notes, titles,
headers, footers, captions, and legends. An unclosed tag is text, and so is `$$...$$`; a formula
that does not typeset is drawn as its source with a diagnostic. `@startlatex` and `@startmath`
(AsciiMath) each draw one formula. Formulas need the `math` feature of `sirene-core`, which is on
by default.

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

### Including files

`!include style.iuml` reads another PlantUML file, named from the directory of the file it is in, or
for a block of a Markdown file from the directory of that:

```
@startuml
!include style.iuml
!include parts/services.puml
!include diagrams.puml!2
!includesub parts/services.puml!STORES
web --> orders
@enduml
```

| Line | Takes |
|---|---|
| `!include FILE` | the first diagram of the file without its `@start` and `@end` lines, or the whole file when it has none; once, however often it is included |
| `!include FILE!N`, `!include FILE!ID` | diagram N of the file, from 0, or the one started with `@startuml(id=ID)` |
| `!include_many FILE` | the same, as often as it is included |
| `!include_once FILE` | the same, and including it again is an error |
| `!includesub FILE!NAME` | the lines between `!startsub NAME` and `!endsub` |

Only `.puml`, `.plantuml`, `.iuml`, and `.pu` files are read, up to 16 MiB each. URLs are not read:
include a copy of the file. A problem in an included file is reported at the line that includes it,
naming the file. `--watch` and the editor draw again when an included file changes. A file made only
to be included is best named `.iuml`, with no `@start` line: `sirene svg DIR` and `check DIR` pass
over it. The
[playground](playground.md) and `sirene-core`'s `lower` read no files; `lower_in` takes the directory.

## Appearance

`skinparam` (one line, or a `{` block, also nested) and `<style>` blocks set colors. A setting
with no element sets the whole diagram: `BackgroundColor`, `BorderColor` (nodes), `FontColor`,
`FontSize` or `defaultFontSize`, `ArrowColor`, and `RoundCorner`. A setting for an element sets that
kind of element: `rectangleBackgroundColor`, `classBorderColor`, `noteFontColor`, ... in use case,
component, deployment, class, state, and activity diagrams, with `BackgroundColor`, `BorderColor`,
and `FontColor`. In sequence diagrams the elements are `participant`, `actor`, `database`, and the
other kinds of participants, and `note`. In class diagrams
each declaration keyword (`class`, `interface`, `enum`, ...) and `package` is an element, and the
settings of `class` are for the others too; in
state diagrams `state`, and in activity diagrams `activity` (the actions), style no start, end,
choice, or fork shapes. An element the diagram does not draw is a warning. Settings inside a
closed note, legend, header, footer, title, or ref block are text. In a `<style>` block,
`LineColor` is the border color, and `root`, `document`, and `...Diagram` selectors name no
element. A color is a name, `#RRGGBB`, or a gradient (its first color); an element's own
`#color` wins. An element's `BorderThickness` (`LineThickness` in `<style>`, 0 to 32) and
`LineStyle` (`dashed`, `dotted`, `solid`, or `dash-gap` such as `8-3`) set its border width and
dashes, and its `RoundCorner` (0 to 32) sets the corner radius of rectangles, except in
sequence diagrams. In use case diagrams `skinparam actorStyle awesome` or `hollow` sets the actor
shape. JSON, YAML, EBNF, regular expression, Salt, board, and wire documents read the settings of the
whole diagram.

`!theme NAME` draws the diagram in the colors of one of the themes PlantUML comes with:

```plantuml
@startuml
!theme cerulean
actor Customer
participant Shop
database Orders
Customer -> Shop : buy
Shop -> Orders : save
note right : in one transaction
@enduml
```

The names are `amiga`, `aws-orange`, `black-knight`, `bluegray`, `blueprint`, `carbon-gray`,
`cerulean`, `cerulean-outline`, `cloudscape-design`, `crt-amber`, `crt-green`, `cyborg`,
`cyborg-outline`, `hacker`, `lightgray`, `mars`, `materia`, `materia-outline`, `metal`, `mimeograph`,
`minty`, `mono`, `plain`, `reddress-darkblue`, `reddress-darkgreen`, `reddress-darkorange`,
`reddress-darkred`, `reddress-lightblue`, `reddress-lightgreen`, `reddress-lightorange`,
`reddress-lightred`, `sandstone`, `silver`, `sketchy`, `sketchy-outline`, `spacelab`,
`spacelab-white`, `superhero`, `superhero-outline`, `toy`, `united`, and `vibrant`. Any other name, and a
theme `from` a file, is a warning. A theme sets colors, not fonts or corners, and text that would not
read on its fill has a color that does. The branches of mindmaps and the bars of Gantt charts keep
their own colors. Settings and the colors of elements win over it.

Settings can be for the elements with a stereotype. `hide stereotype` draws the elements without the
names of their stereotypes:

```plantuml
@startuml
hide stereotype
skinparam rectangle<<external>> {
  BackgroundColor #eeeeee
  BorderColor gray
}
skinparam databaseBackgroundColor<<shared>> pink
rectangle Shop
rectangle Payments <<external>>
database Orders <<shared>>
Shop --> Payments
Shop --> Orders
@enduml
```

In a `<style>` block these are `.external { ... }`. Settings that only change the look, not what the
diagram says, are ignored: fonts, padding, `shadowing`, `linetype` (edges keep sirene's routing),
`nodesep`, `dpi`, `handwritten`, `scale`, `skin rose`, and the like. Any other is a warning naming it,
such as `monochrome true`.

## Errors

Syntax a kind does not read is an error on its line, as is text after a statement that is no part of
it (`A --> B nope : x`); a construct that is read but not drawn (`newpage`, an unknown attribute,
`manual time-axis`, the link of a note) is a warning.
An `!include` of a file that cannot be read, of a URL, or of a library other than
[C4](#c4-diagrams) is an error, and so are `!import` and the `%` builtins that read the environment
(`%getenv`, `%load_json`, ...); other `!` lines are warnings and skipped, and
`!pragma` is skipped. A second `@start` block in a file is a warning. Blocks (packages, containers, `if`,
`while`, partitions, Salt grids, ...) nest at most 64 deep: a deeper block is left out through its
closer, with one error, and the rest is drawn.

## Not drawn

Any other `@start` word is an error naming the kind. So is the older activity syntax
(`(*) --> "First"`); use `start` and `:action;`. The standard libraries other than
[C4](#c4-diagrams) (`!include <awslib/AWSCommon>`) are not available, so the macros they define are
not either. The layouts are sirene's, not PlantUML's.
