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
`@startuml`, the kind is picked from the statements, as PlantUML does. In the editor a PlantUML
diagram is read-only on the drawing side. Only the first `@start` ... `@end` block in a file is drawn.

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

`actor` and `database` alone do not pick a kind: a diagram of actors and arrows is a sequence
diagram until a use case or component appears. The [examples](examples.md) include a sequence,
class, activity, and timing diagram. See
`spec/plantuml.md` and the `spec/plantuml-*.md` pages for what each kind reads.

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
`!endwhile`, `!function` and `!procedure` with `!return`, and the builtins `%strlen`, `%substr`,
`%upper`, `%lower`, `%string`, `%intval`, `%not`, `%true`, `%false`, `%newline`,
`%variable_exists`, and `%function_exists`. Expressions have integers, strings, `+ - * /`,
comparisons, `&&`, `||`, and `!`.

`@startdef ID` ... `@enddef` blocks of the same file are included with `!includedef ID` or
`!include !ID`. A file of only `@startdef` blocks draws nothing.

A problem on an expanded line is reported at the directive or call that produced it. Calls nest
at most 64 deep, `!while` runs at most 10,000 iterations in total, and the expanded text is at
most 16 MiB; past a limit expansion stops with an error. A document with preprocessor lines is
drawn but not edited in the drawing.

## Errors

Syntax a kind does not read is an error on its line; a construct that is read but not drawn
(a participant's stereotype, an unknown attribute, `manual time-axis`) is a warning.
`!include`, `!includeurl`, `!includesub`, `!include_many`, `!include_once`, and `!import` are
errors, since sirene reads no other files, and so are the `%` builtins that read the environment
(`%getenv`, `%load_json`, ...); other `!` lines (`!theme`, `!pragma`, ...) are warnings and
skipped. `skinparam` lines are warnings, except `skinparam actorStyle` in use case
diagrams. A second `@start` block in a file is a warning. A `#color` before a sequence frame or
`else` label (`alt#Gold text`) is a warning and left out of the label. In sequence diagrams
`autoactivate on` activates the target of each message until `autoactivate off`.

## Not drawn

Salt (`@startsalt`), ditaa, math (`@startmath`), wire, board, and creole diagrams, and any other
`@start` word, are errors naming the kind. So is the older activity syntax (`(*) --> "First"`);
use `start` and `:action;`. The standard libraries (`!include <C4/C4_Container>`) are not
available, so the macros they define are not either. The layouts are sirene's, not PlantUML's.
