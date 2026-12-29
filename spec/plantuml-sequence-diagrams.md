# PlantUML Sequence Diagrams

PlantUML sequence diagrams (PUML-3), lowered to the sequence model (MSEQ-2) and drawn by its
layout, scene builder, and ASCII renderer (`sirene_core::plantuml`). Reference: the PlantUML
language reference guide and <https://plantuml.com/sequence-diagram>; the fixtures are written
for sirene, not copied from it. Tests: unit tests in `crates/sirene-core/src/plantuml/`, the
fixture corpus in `crates/sirene-core/tests/fixtures/plantuml/` with
`crates/sirene-core/tests/plantuml.rs`, and property tests in
`crates/sirene-core/tests/plantuml_props.rs`.

## PSEQ-1 Documents

The diagram is the first `@startuml` ... `@enduml` document (PUML-1); text before it is
ignored, a missing `@enduml` is a warning and the document runs to the end, and a second
document is a warning ("only the first diagram in a file is drawn"). A source with no `@start`
line (a Markdown block, or `--lang plantuml`) is the diagram's statements without them. `@startuml` may name the
diagram (`@startuml name`), which is ignored. Other `@start...` kinds are an error naming the
kind, or the one it is an edit from (`@startum`). Comments are a line starting with `'` and `/' ... '/`, which may span lines. Blank lines
are ignored. Keywords match in any case; participant names match exactly.

A document is a sequence diagram unless a statement only another kind accepts comes first
(PUML-1): `start` or `:action;` is an activity diagram (PACT), `class`, `enum`, or `object` a
class diagram (PCLS), `state` or `[*]` a state diagram (PSTA), `usecase`, `component`, `(x)`,
or `[x]` a use case, component, or deployment diagram (PDSC), and `robust`, `concise`, and the
like a timing diagram (PTIM).

## PSEQ-2 Participants

- `participant`, `actor`, `boundary`, `control`, `entity`, `database`, `collections`, and
  `queue` declare a participant of that kind (MSEQ-4) in declaration order; a message to an
  undeclared name declares a `participant`.
- Names are a word or a `"quoted string"`; `participant "Long name" as L` and
  `participant L as "Long name"` give an id and a label. `\n` in a label breaks the line.
- `order N` sorts participants by `N` (stable; unordered ones keep their place after the
  ordered ones before them, as PlantUML does). A `#color` fills the header, with its label in a
  color that reads on it, and `line:` and `text:` parts (PSKIN-4) color its border and label; a
  `<<stereotype>>` is a line `«stereotype»` above the label, without its `(S,#color)` spot. The
  alias, `order`, and the color are each read once: a second one is an error. `participant A [`
  starts the lines of `A`'s label, up to a `]` line, in which `= text` is bold.
- `hide unlinked` leaves out the participants no message, note, frame reference, or activation
  names; `show unlinked` draws them again.
- `box "Title" #color` ... `end box` (or `endbox`) groups participants (MSEQ-1's `box`); `\n`
  in the title breaks the line. A
  `box` inside another (`Group::parent`) is drawn inside it, up to the nesting limit (LANGS-8).
  Tests: `boxes_nest`, `a_group_is_inside_its_parent`, and the fixture `nested_boxes`.
- `create A` before a message, or `**` after its target, draws `A`'s header at that message
  (MSEQ-2 creations); `destroy A`, or `!!` after the target, ends its lifeline there.
- `hide footbox`, or `footbox off`, drops the headers at the bottom; `show footbox` and `footbox on`
  bring them back. Test: `footbox_and_pages`.

## PSEQ-3 Messages

`FROM ARROW TO [: text]`, with optional spaces. An end may be `"Long name" as L` or
`L as "Long name"`, which labels a participant not named before:

- The line is `-` (solid) or `--` (dashed); the head is `>` (filled), `>>` (open), `\` or `/`
  (the half of a filled one above or below the line), `\\` or `//` (half of an open one), and `x`
  before or after the head (cross). An `o` at either end is a circle on that lifeline, as
  Mermaid's `()` is (MSEQ-4). `<-` and `<<-` point back: the message runs from `TO` to `FROM`.
  `<->` has a head at both ends.
- `-[#color]>` colors the line, its heads, and its number; `bold` (or `thickness=2` and up)
  draws it thick, and `dashed` and `dotted` dashed. Styles are separated by `,` or `;`; another
  one is a warning.
- `&` before a message or note puts it in the row of the message or note before it, with the
  arrows level; before a frame it is read and changes nothing.
- `[->`, `[o->`, and `[x->` come in from the left edge of the diagram, and `->]` (and `->o]`,
  `->x]`) go out to the right edge; the edges are hidden participants (MSEQ-2's hidden kind)
  at the start and end. `?->` and `->?` are the same, short.
- Read and not drawn: a slant beside the arrow (`->(10)`, `(10)<-`) and an anchor before the message
  (`{start} A -> B`). A `[[url]]` after a participant or a message's target, and `url of A is
  [[url]]`, are links (PUML-7); one after the names of a note or `ref` is a warning, as is a duration
  between two anchors (`{start} <-> {end} : text`).
- After the target, `++` activates it, `--` deactivates the source, `**` creates the target,
  `!!` destroys it, and `++` with a `--` (`++--`, in either order) does both. A `#color` after
  them fills the bar `++` opens.
- `return text` is a dashed message from the participant activated last to the one whose
  message activated it, and deactivates it; with nothing active it is an error.
- `autoactivate on` makes each following message activate its target, as `++` does (except
  one with `!!`), until `autoactivate off`; `return` then closes the activation. Any other
  argument is an error.
- `activate A`, `deactivate A`; `activate A #red` fills the bar. Deactivating a participant that
  is not active is a warning.
- `autonumber [start] [step]` numbers the following messages; `autonumber stop` and
  `autonumber resume [step]` pause and continue. A plain number is a badge, as in Mermaid. With a
  format after them (`autonumber 15 "<b>[000]"`) the number is Creole text before the message's:
  the format's first run of `0` and `#` outside a tag is the number, with a digit at least for
  each `0`, and a tag it leaves open closes after it. A start with parts (`1.1.1`, with anything
  but letters and spaces between them) is bold text and counts its last part; `autonumber inc A`
  adds one to the first part (`B` the second, ...; none, the one before the last) and starts the
  parts after it at 1. `%autonumber%` in a message or note is the latest number. A start over 64
  bytes, a format without its closing quote, and text after the format are errors, and a format over
  256 bytes is a warning.

## PSEQ-4 Notes and frames

- `note left`, `note right` (of the previous message's source or target, as PlantUML places
  them), `note left of A`, `note right of A` (the `of` may be left out), `note over A[, B]`, and
  `note across` or `accross` (over every participant), each with `: text` on one line or the
  following lines up to `end note` (`end hnote` and `end rnote` for those keywords). `/ note` draws it
  beside the note before it, as `& note` does, or under it where the two would overlap (`note across :
  a`, then `/ note over A : b`). `hnote` and `rnote` are notes.
- `note top` and `note bottom` go above and below the row of the message before them, over its ends;
  of two on a side the later one is further from it, and one with no message before it is an error.
  Test: `notes_above_and_below_a_message`.
- After the side or the names of a note are, in any order, an inline style (PSKIN-4: the fill,
  `line:`, and `text:`; a dashed, dotted, or bold border is a warning), `<<stereotype>>`s, which are
  read and not drawn (also right after `note`), and a `[[url]]`, a warning. Test:
  `notes_have_styles_and_stereotypes`.
- `alt`, `opt`, `loop`, `par`, `break`, `critical`, and `group` open frames, each closed by `end`
  (MSEQ-2 blocks), or `end` and one of these words, whichever it is; `group A [B]` is labeled `A`,
  with `B` after it. `partition Name` is drawn as a `group`, and `par2`, whose branches PlantUML draws
  side by side, as a `par`. `\n` breaks the line of a label, as it does in an `else`, a separator, and
  a delay. `else`, or `also`, is the only divider, in any frame, as PlantUML allows. Test:
  `frames_have_more_keywords`. In `alt#Gold #LightBlue text` the color
  joined to the keyword fills the frame's tab and the one after a space its body, up to the
  first `else`; `else #Pink text` fills the part below it. A body color the theme's text does
  not read on is thinned (in the scene; text output has no colors).
- An unknown color is a warning, and the default is drawn. Tests: `sequence_colors` and
  `parallel_messages` in `tests/plantuml.rs`.
- `== text ==` is a separator: a rule across the diagram with the text in the middle.
- `...` is a delay: a gap with dotted lifelines; `... text ...` labels it.
- `|||` is a blank row; `||N||` is `N` pixels of space, at least one row in ASCII.
- `ref over A[, B] : text` (or the lines up to `end ref`) is a frame tagged `ref` over the
  participants, holding the text. Its colors (`ref#gold over A #pink`) and its `[[url]]` are
  warnings.

## PSEQ-5 Model additions

The sequence model gains the events PSEQ-4 needs, drawn by MSEQ-3 and MSEQ-4 as described
there: `Event::Separator(text)`, `Event::Delay(Option<text>)`, `Event::Space(Option<pixels>)`
(`None` for `|||`), and `Event::Ref { participants, text }`; `BlockKind::Group` for `group`,
whose tab holds its label (`BlockKind::tab`); and `Sequence::hide_footbox`. Mermaid never
produces them. A separator and a delay take a row across the whole diagram and widen it to fit
their text; a separator is a double rule with its text in a box (`══ text ══` in ASCII, with
further lines under the rule), and a delay dashes the lifelines (`┆`). A space is `N` pixels, or a text line for `|||`; in ASCII it
is one row per 20 pixels, at least one. A `ref` is placed as a note over its participants, with
a `ref` tab. Done: tests `plantuml_events` in `crates/sirene-core/tests/sequence.rs`.

## PSEQ-6 Not drawn yet

`title text`, and `title` ... `end title`, is the diagram's title, with the line breaks written
in it. `header`, `footer`, `caption`,
and `legend` ... `endlegend` are drawn around the diagram (PCOM-1). `skinparam` and `!theme` are
read as PSKIN-1 and PSKIN-2 say. `newpage` is a warning and ignored (everything is on one page), or
ignored without one after `ignore newpage`; `autonewpage N` changes nothing, as in PlantUML. Text is
Creole (PCREO-4). Preprocessor
lines are evaluated (PUML-4, PPRE-1).
Unknown lines are errors, as in Mermaid (LANGS-6).

## PSEQ-7 Choosing the language

PlantUML is detected by its `@start` line, its extension, its Markdown block name, or
`--lang plantuml` (LANGS-1); `Lang::PlantUml` names it. Drawing edits are read-only, as for
Mermaid sequence diagrams (MSEQ-5).
