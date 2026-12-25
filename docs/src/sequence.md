# Sequence diagrams

sirene draws Mermaid sequence diagrams (`sequenceDiagram`) as images and as text:

```mermaid
sequenceDiagram
    Alice->>John: Hello John, how are you?
    John-->>Alice: Great!
    Alice-)John: See you later!
```

In the editor the drawing side takes adding, renaming, moving, and deleting participants and
messages, and setting message arrows. Dragging from one participant to another adds a message.

## What is read

| Syntax | Drawn as |
|---|---|
| `participant A`, `participant A as Alice`, `actor A` | a box, or a stick figure, at the top and bottom of a lifeline |
| `participant A@{ "type": "database" }` | `boundary`, `control`, `entity`, `database`, `collections`, or `queue` shapes (boxes in text) |
| `A->>B: text` | a message; participants not declared are added in order of first mention |
| `->`, `-->`, `->>`, `-->>`, `-x`, `--x`, `-)`, `--)`, `<<->>`, `<<-->>` | solid or dotted lines with no head, a filled head, a cross, an open head, or heads at both ends |
| `-\|\`, `-\|/`, `-\\`, `-//` (`--` for dotted) | half heads: the half above the line (`\`) or below it (`/`), filled or, doubled, a single stroke |
| `/\|-`, `\\|-`, `//-`, `\\-` | the same with the head at the sender |
| `A->>()B`, `A()->>B`, `A()->>()B` | a central connection: a small circle on that lifeline |
| `A->>A: text` | a loop back to the same lifeline |
| `A->>+B`, `B-->>-A`, `activate A`, `deactivate A` | activation bars, offset when nested (heavy lifelines in text) |
| `note left of A`, `note right of A`, `note over A,B` | a note beside or across lifelines |
| `loop`, `alt`/`else`, `opt`, `par`/`and`, `critical`/`option`, `break` | a frame with its kind and label, and dashed dividers; frames nest |
| `rect COLOR ... end` | a colored background (a dotted frame in text) |
| `box COLOR Title ... end` | a group around the participants declared inside; it holds only declarations |
| `create participant B`, `destroy B` | a header where the participant is created, and a cross where its lifeline ends |
| `autonumber`, `autonumber 10 5`, `autonumber off` | a numbered badge on each message (`1. ` before the label in text); up to two decimals, as in `autonumber 1.5 .1` |
| `link A: Docs @ https://example.com`, `links A: {"Docs": "https://example.com"}` | a [link](syntax.md#links) on the participant; the first one, when it has more |
| `title text` | the title above (frontmatter `title` too) |
| `accTitle`, `accDescr` | the SVG's title and description ([Accessibility](syntax.md#accessibility)) |
| `<br>`, `#59;` | a line break, and entity codes |
| `$$...$$` in a participant alias, message, or note | a LaTeX formula in display style on the text's baseline; one that does not typeset is drawn as its source with a diagnostic (needs the `math` feature) |
| `participant A; participant B` | `;` ends a statement as a newline does; write `#59;` for a literal one |

Keywords are matched in any case, so `Note over A` works.

Messages advance the `autonumber` counter even while numbering is off. A bare `autonumber`
resumes the current number and step instead of restarting: after `autonumber 10 5`, one numbered
message, `autonumber off`, and one unnumbered message, a bare `autonumber` numbers the next
message 20. See the forms above to set a new start or step.

## Errors

These are errors, and the rest of the diagram is drawn:
- deactivating a participant that is not active;
- `else`, `and`, or `option` outside its block;
- an `end` with nothing to close, or a block left open;
- `create` for a participant already mentioned;
- an `autonumber` that is not `off` or numbers of at most two decimals.

A participant still active at the end is a warning.

## Not drawn

`properties` and `details` are warnings and skipped. `wrap`, `par_over` (drawn as
`par`), and the `sequence` config options are ignored.
