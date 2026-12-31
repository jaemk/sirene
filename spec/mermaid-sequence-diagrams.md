# Mermaid Sequence Diagrams

`sequenceDiagram`, with its own model, layout, scene builder, and ASCII renderer (LANGS-2).
PlantUML sequence diagrams lower to the same model (PUML-3). Reference:
<https://mermaid.js.org/syntax/sequenceDiagram.html>.

## MSEQ-1 Syntax

- Participants: `participant A`, `actor A`, `participant A as Alice`, and the typed forms
  (`A@{ "type": "database" }`: boundary, control, entity, database, collections, queue).
  Braces in quoted metadata values are literal. The parser also accepts `create participant`
  and `destroy A`. A `box Color Title ... end` block holds only declarations. A participant
  stays in the first `box` that declares it, and a declaration in another is an error.
  Tests include `box_contents` and `quoted_participant_metadata_delimiters`.
- Messages `A->>B: text` with arrows `->`, `-->`, `->>`, `-->>`, `-x`, `--x`, `-)`, `--)`,
  `<<->>`, `<<-->>`; the half arrows `-|\`, `-|/`, `-\\`, `-//` and their reversed forms `/|-`,
  `\|-`, `//-`, `\\-` (each dotted with `--`); `+` and `-` after the arrow activate and
  deactivate the target, and `()` before or after it is a central connection. Tests include
  `half_arrows_and_central_connections`.
- `activate A`, `deactivate A`; `autonumber`, `autonumber START`, `autonumber START STEP`,
  and `autonumber off`. Every message advances the counter, even while numbering is off.
  Bare `autonumber` resumes the current number and step; a nonzero `START` sets the next
  number, and `autonumber START` resets the step to 1. A supplied zero leaves the current
  number or step unchanged (except the single-argument form still resets the step to 1).
  Numbers have up to two decimals (`sequence::Number`, in hundredths). Tests include
  `autonumber_decimals`.
- Notes: `note left of A`, `note right of A`, `note over A,B`.
- Blocks: `loop`, `alt` / `else`, `opt`, `par` / `and`, `critical` / `option`, `break`, `rect`,
  each closed by `end`, nested.
- Comments, `title`, `accTitle`, `accDescr`; `link` and `links` (MSEQ-6); `properties` and
  `details` are warnings (LANGS-6).
- `$$...$$` in a participant alias, message text, note, block label (`loop`, `alt`, `opt`,
  `par`, `critical`, `break`), or section title (`else`, `and`, `option`) is a formula (LEMB-1).
  `box` and diagram titles stay text. `<br>` breaks the line of all but the diagram title, as
  Mermaid does it. `\\` is kept as written. The model keeps the source in
  `Text`; `Sequence::math` is set by this lowering.

## MSEQ-2 Model

Participants in order of declaration or first mention, each with a kind and label. Events in
order: messages (from, to, arrow, label, activation change), notes (side and participants),
block openings, dividers (`else`, `and`, `option`), and closings, creations, and destructions.
PlantUML adds separators, delays, spaces, `ref` frames, `group` blocks, and a hidden footbox
(PSEQ-5). Activations are spans on a participant from activation to deactivation. Deactivating a
participant that is not active is an error; one left active is a warning and closes at the end.
Blocks are balanced: a divider outside its block (`else` in `alt`, `and` in `par`, `option` in
`critical`) and an `end` with nothing to close are errors, and a block left open is an error and
closes at the end. Keywords match in any case. Model: `sequence::Sequence`; tests:
`crates/sirene-core/tests/sequence.rs` and its fixtures.

## MSEQ-3 Layout

Participants are columns. Each column is as wide as its header; the gap between two neighbors
fits the longest message label between them. Every message, note, and block edge takes a row, in
event order; a self-message loops to the right over two rows. Activation bars are offset
sideways when nested. A block is a frame spanning the columns its events touch, with its kind and
label in a tab and dashed lines at its dividers. In an image a Mermaid block's label is centered in
the room beside its tab, and a divider's in the frame; PlantUML's and ZenUML's are at the left, as
all are in text (test: `frame_labels_are_where_the_language_has_them`). Headers are drawn at the top and again at the
bottom; a created participant's header sits at its creation row, and a destroyed one's lifeline
ends at a cross at its next message. One layout (`sequence::layout`) serves the scene and the
text renderer, in pixels or cells.

## MSEQ-4 Drawing

Solid and dashed lines, filled and open arrowheads, crosses, and half heads as the arrow names. A
top half is above the line and a bottom half below it, whichever way the message runs (Mermaid
turns them with the arrow). A reversed arrow has its head at the sender's end, and a central
connection is a small circle on the lifeline. Actors are stick figures, and the typed participants
use their shapes; `autonumber` puts a numbered badge at each message's start, beside the lifeline
when a head, a circle, or the cross of a destroyed sender is there (test
`a_badge_is_beside_the_cross`). In ASCII, lifelines are `│` (`|`) and heavy while active, messages
`────►` and `┄┄┄►` (`--->`, `...>`), with `>` for an open head, `\` and `/` for half heads, `○`
(`o`) for a central connection, and `×` (`x`) for a cross; actors are stick figures and the other
participants boxes; frames use the box characters, `rect` and `box` dotted ones; numbers prefix the
label (`1. `). A participant's headers and lifeline are owned by the participant, a message by the
message, and the rest by the diagram (DISPLA-3).

## MSEQ-5 Editor

`sequence::edit` takes drawing edits (WYSIWY-21): participants and messages are selected,
participants are added, renamed, reordered, and deleted, a message is added by dragging between
two lifelines, and message text and arrows are edited.

## MSEQ-6 Links

`link NAME: TEXT @ URL` and `links NAME: {"TEXT": "URL", ...}` give a participant links, adding it on
first mention. Mermaid lists them in a menu that opens over the header. A drawing has no menu, so the
first is the link of the participant's headers and lifeline (DISPLA-14), in a new tab, with its text
as the tooltip; another is a warning. A statement without a name is an error, and one without a link
a warning. Tests: `sequence_links` in `tests/links.rs`.
