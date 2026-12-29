# PlantUML

Status: done; sequence diagrams are specified in `plantuml-sequence-diagrams.md` (PSEQ)
activity diagrams in `plantuml-activity-diagrams.md` (PACT), class diagrams in
`plantuml-class-diagrams.md` (PCLS), state diagrams in `plantuml-state-diagrams.md` (PSTA), and
use case, component, and deployment diagrams in `plantuml-description-diagrams.md` (PDSC), and
mindmaps and WBS in `plantuml-mindmaps-and-wbs.md` (PMIND), Gantt charts in
`plantuml-gantt-charts.md` (PGANTT), JSON and YAML in `plantuml-json-and-yaml.md` (PDATA),
DOT and EBNF in `plantuml-embedded-languages.md` (PEMB), file trees in
`plantuml-file-trees.md` (PFILES), regexes in `plantuml-regex-diagrams.md` (PREGEX),
Chen diagrams in `plantuml-chen-diagrams.md` (PCHEN), network diagrams in
`plantuml-network-diagrams.md` (PNW), chronologies in `plantuml-chronology-diagrams.md`
(PCHRON), and timing diagrams in `plantuml-timing-diagrams.md` (PTIM).
PlantUML (<https://plantuml.com>) has a dozen diagram kinds and no formal grammar; its
reference is the Java implementation and the language reference guide. Full compatibility is
not the goal. The useful subset reuses sirene's models.

## PUML-1 Documents

A document is the text between `@startuml` and `@enduml` (or another `@start...` pair); a file
can hold several, but only the first is drawn and the others are a warning. Text outside them
is ignored. The kind is detected as PlantUML does
(`plantuml::kind`): the `@start` word first (`@startmindmap`, `@startgantt`, `@startwbs`,
`@startjson`, `@startyaml`, `@startsalt`, and the like), then the first line only one kind
accepts (`start` or `:action;` for activity, `class` for class, `[*]` or `state` for state,
`(x)` or `[x]` links for description diagrams, `@0` for timing), then weaker hints (`package`,
`rectangle`), and otherwise sequence. A name and its text (`A : text`), which no sequence diagram
has, is a hint at a class diagram, or a state one beside a `[*]`, `Stop : text` included, and
`actor :A:` one at a description diagram (test `a_name_and_its_text_are_no_message`). `partition`
with a `{` at its end is an activity diagram's, and without one says nothing, as sequence diagrams
have it too. A keyword
that is a link's whole first end is a name, not the keyword: `File --> Server : bytes` and
`Node -> B` are sequence messages. The kinds read names the same way, `Note -> B` and
`State --> B` included. In class and state diagrams a word before a `:` or `::` is a name too
(`Entity : id`, `Entity::id --> B`), and in timing diagrams one before `is`, `has`, `@`, or an
arrow (`Clock is On`). Tests: `keyword_named_senders` in `crates/sirene-core/tests/plantuml.rs`,
`members_and_links_of_keyword_named_classes`, `states_named_like_keywords`, and
`signals_named_like_keywords`. A kind that is not drawn yet is an error naming it.

## PUML-2 Kinds and models

| Kind | Model | Priority |
|---|---|---|
| Sequence | sequence (MSEQ-2) | 1 |
| Activity (the newer syntax: `start`, `:action;`, `if`/`else`/`endif`, `while`, `repeat`, `fork`, `stop`) | graph | 2 |
| Class and object | graph, compartments (MCLASS-2) | 3 |
| State | graph, state shapes (MSTATE-2) | 3 |
| Use case | graph, actor and ellipse shapes | 4 |
| Component and deployment | graph, component, node, and database shapes | 4 |
| Activity swimlanes (`\|Lane\|`) | graph with lane clusters (PACT-7) | 2 |
| Mindmap (`@startmindmap`) | mindmap | 5 |
| WBS (`@startwbs`) | graph | 5 |
| Gantt (`@startgantt`) | gantt (MGANTT-2) | 5 |
| JSON and YAML (`@startjson`, `@startyaml`) | graph, untitled compartments | 5 |
| DOT (`@startdot`) | graph, via the DOT reader | 5 |
| EBNF (`@startebnf`) and regex (`@startregex`) | railroad (MRAIL-2) | 5 |
| Files (`@startfiles`) | tree view (MTREEV-2) | 5 |
| Chen (`@startchen`) and network (`nwdiag`) | graph | 5 |
| Chronology (`@startchronology`) | timeline (TIMELI-2) | 5 |
| Timing (`robust`, `concise`, `@0`, ...) | timing (TIMING-1) | 5 |
| LaTeX (`@startlatex`) | equation (PCREO-3) | 5 |
| Salt (`@startsalt`) | wireframe (`plantuml-salt.md`) | 5 |
| Ditaa (`@startditaa`) | ditaa drawing (`plantuml-ditaa.md`) | 5 |
| Creole (`@startcreole`) | text block, as a header (PCREO-1) | 5 |
| Wire (`@startwire`) and board (`@startboard`) (`plantuml-wire-and-board.md`) | wire diagram, and a wireframe grid | - |
| `@startdef` | draws nothing (`plantuml-preprocessor.md`) | - |

## PUML-3 Sequence

Participants (`participant`, `actor`, `boundary`, `control`, `entity`, `database`,
`collections`, `queue`), messages (`->`, `-->`, `->>`, `->x`, `<->`, colors in arrows), `activate`
and `deactivate`, `++` and `--` shorthands, `return`, notes, `alt`/`else`/`opt`/`loop`/`par`/
`break`/`critical`/`group` ... `end`, dividers (`== title ==`), delays (`...`), spacing (`|||`),
`autonumber`, and `title`, `header`, `footer`, all onto the sequence model. Specified in detail
by PSEQ.

## PUML-4 Preprocessor and settings

`!include`, `!includesub`, `!include_many`, and `!include_once` read the PlantUML files beside the
document (PPRE-6); a URL, a library other than C4 (PPRE-5), and `!import` are errors. `!define`,
`!function`, variables, and conditionals are evaluated (PPRE-1). `!pragma`, `!option`, `!log`,
`!assume`, `!startsub`, and `!endsub` change nothing that is drawn and are skipped; another directive is
skipped with a warning naming it (`` `!foo` is not supported; ignoring the line ``). `skinparam`,
`<style>`, and `!theme` settings are read as `plantuml-skinparam.md` says (PSKIN-1, PSKIN-2);
the others are a warning. `allowmixing`, `set separator none`, `set namespaceSeparator none`, and
`hide footbox` outside sequence diagrams ask for what is drawn anyway and are not reported.

The body of a JSON, YAML, EBNF, regex, Salt, board, or wire document is read by another reader,
and any word may start one of its lines, so there a setting is only `skinparam NAME VALUE` (or its
`{` block), a `<style>` block, `scale` with a size (`1.5`, `2/3`, `200*100`, `max 1024 width`),
`!theme`, `!assume`, and the directives above; in JSON and YAML also `hide` and `skin`, as in
PlantUML. In YAML a setting is unindented and no key (no `: ` and no trailing `:`), in EBNF it is
outside a rule and a comment, and in Salt it has no `|`. A `@startdot` body has none.
`plantuml/decor.rs` `claim` reads them with the decorations (PCOM-1).

Tests: `common_preprocessor_lines` and `settings_in_a_body_of_text` in
`crates/sirene-core/src/plantuml/lines.rs`, and `settings_without_effect_are_quiet` and
`settings_in_every_body` in `crates/sirene-core/tests/plantuml.rs`.

## PCOM-1 Title, header, footer, caption, legend

Status: done. The statements are read where a kind reads its shared statements
(`plantuml/lines.rs` `common`, and the sequence parser) by `plantuml/decor.rs`; the lowered
diagram of any kind is then wrapped as `Diagram::Decorated` (`decor::Decorated`, holding
`decor::Decorations`), and drawn by `scene/decor.rs` and `ascii/decor.rs` around the diagram's
own drawing. A diagram with none is not wrapped. Of each kind the last statement is kept.

- `title text`, and the block `title` up to `end title` or `endtitle`. The kinds that draw their
  title themselves keep it in their model. In JSON, YAML, EBNF, regex, file tree, Salt, board,
  and wire documents it is one of these decorations, centered over the diagram at 1.2 times the
  text size.
- `header text`, `header: text`, `left|right|center header text`, and the block `header` (or
  `header left|right|center`, or `left|right|center header`) up to `end header` or `endheader`;
  the same for `footer`. Default position: header right, footer center. In both, `%page%` and
  `%lastpage%` are `1`: a document is drawn as one page.
- `caption text` (or `caption: text`): centered under the diagram, above the footer.
- `legend [top|bottom] [left|right|center]` and the lines up to `end legend` or `endlegend`: a
  bordered box at that edge or corner of the diagram, default bottom center. The text in the box
  is left aligned. `legend [top|bottom] [left|right|center] [:] text` is a one-line legend.
- `\n` in a line breaks it, except inside a `<latex>` or `<math>` tag. Text is Creole as far as
  `decor::lines` reads it, with the run reader in `plantuml/creole.rs` (`creole::styled`):
  `**bold**`, `//italic//`, `__underline__` (`<u>`), `--strike--` (`<s>`), `""monospace""`,
  `<b>`, `<i>`, `<color:...>` (or `<font color=...>`), `<size:N>`, `<back:color>`, `== heading` (bold), bullet (`*`,
  `**`) and numbered (`#`, `##`) lists, `----` (`====`, `____`, `....`) rules, `|a|b|` tables
  (`|= x` is a bold heading cell), and formulas (LEMB-2). A marker with no closing marker later
  in the line, or followed by a space, is text (`A --> B`). Monospace is read but drawn in the
  normal font (a scene text has no font family), icons and images are left out (PCREO-4), and
  `~~wave~~` is text.
- From the top: header, title, a top legend, the diagram, a bottom legend, caption, footer
  (a title the diagram draws itself is under a top legend); each is
  set apart by 8 px (a blank row in text). The scene draws underline and strike as lines, a
  background as a filled rectangle, a size as the font size (the row grows with it), a rule as a
  line across the block, and a table as bordered cells. In text, bold, italic, color, size,
  underline, strike, and background are not drawn, a bullet is `*` in the ASCII set and a bullet
  character otherwise, a legend is boxed with the set's line characters, a rule is a row of its
  character, and a table is a grid of the set's line characters.
- A formula that does not typeset has one error on its body in the source; without the `math`
  feature each formula has one warning. A replaced statement is not checked.

Drawn for every kind that reads the shared statements: sequence, activity, class, state,
description (use case, component, deployment), mindmap, WBS, Gantt, timing, Chen, nwdiag, files,
and chronology; and for JSON, YAML, DOT, EBNF, Salt, board, and wire, whose bodies are read by
another reader: `plantuml/decor.rs` `claim` reads the statements first and blanks their lines, so
the reader sees only its own syntax. A line that is that syntax is not a statement: in YAML
`header: x` is a mapping and an indented line continues a value, in DOT a line with a brace,
bracket, `;`, `=`, or `->` is a graph's and `title` a node (a graph's title is its `label`), in
EBNF `header = ...` is a rule, and in Salt a line with a `|` is a row of cells. A regex document
reads only `title text` and a block (`title`, `header`, `footer`, or `legend` to its closer,
which must be present), because every other line, `header x` and `caption x` included, is a valid
regex and a regex has no way to tell the two apart. Not drawn: `@startlatex` and `@startmath` (PlantUML draws neither, and every line there
is TeX or AsciiMath, so `header x` is formula text; the model could wrap an equation but the
statements are not read), and `hide`, `scale`, `skinparam`, `mainframe`, `newpage`
(warnings). Tests:
`crates/sirene-core/tests/plantuml_decor.rs` (parser, scene, text, and formula tests),
`crates/sirene-core/tests/titles.rs`,
`decor_*` and `latex_inline_decor_*` fixtures and snapshots, the unit tests in `decor.rs`,
`plantuml/decor.rs`, and `scene/decor.rs` (typeset once).

## PUML-7 Links

`[[url]]`, `[[url{tooltip}]]`, or `[[url text]]` after an element, a package or container, a
connection, a transition, a message, a participant, or an activity's action makes it a link
(DISPLA-14), as does `url of NAME is [[url]]` (or `for`, or without `is`). Without one, the first
`[[url text]]` in the item's own text is its link, whose text is drawn (PCREO-3). It opens in the whole
window (`_top`), as PlantUML's do. In a Gantt chart it is `[Task] links to [[url]]`, and in the C4
library `$link` (PPRE-1). A link in a note or title, of a class's member (`[[[url]]]`), and in
mindmaps, JSON, and YAML is drawn as its text or left out. The link of a whole note or `ref`
(`note right of A [[url]] : text`) is a warning. Tests: `plantuml_links` and the tests
after it in `tests/links.rs`.

## PUML-5 Open questions

- Resolved: the reference is the current language reference guide and plantuml.com, and the
  fixtures are written for sirene rather than copied from PlantUML's examples (PSEQ).
- Resolved: the non-UML kinds draw on the Mermaid models (PUML-2).
- Resolved: an evaluator for `!define`, variables, and conditionals, with `@startdef` blocks
  (`plantuml-preprocessor.md`).
- Open: mapping `skinparam` colors and fonts to the theme (`plantuml-skinparam.md`).

## PUML-6 Remaining work

What is not drawn or read yet, by value and cost. Each has its own spec and feature row.

| Item | Spec | Status | Cost | Notes |
|---|---|---|---|---|
| Preprocessor | `plantuml-preprocessor.md` | done | medium | The standard library is not bundled, C4 aside. |
| Skinparam | `plantuml-skinparam.md` | partial | medium | Colors, themes, borders, and corners are read; fonts and `shadowing` are not. |
| Salt | `plantuml-salt.md` | partial | large | Widgets, grids, group boxes, tabs, menu bars, trees, and scroll bars are drawn; menu drop-downs and tree line styles are not. |
| Creole | `plantuml-creole-and-math.md` | partial | medium | `@startcreole` documents are drawn; labels draw its styles and lists (PCREO-4). |
| Math, LaTeX | `plantuml-creole-and-math.md`, `latex-math.md` | partial | large | `@startlatex`, `@startmath` (AsciiMath), and inline `<latex>` and `<math>` tags are drawn (PCREO-2, PCREO-3). |
| Ditaa | `plantuml-ditaa.md` | partial | medium | Rectangles, lines, arrowheads, text, and color tags are drawn; `{x}` shapes draw as rectangles. |
| Wire, board | `plantuml-wire-and-board.md` | done | small | Beta in PlantUML, grammar only in its sources; both are drawn. |
| `@startdef` | `plantuml-preprocessor.md` | done | small | Draws nothing; goes with `!includedef`. |

Order: skinparam, Salt; the rest as demand shows.

Each kind has its own spec, listed above.
