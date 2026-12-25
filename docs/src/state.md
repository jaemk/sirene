# State diagrams

sirene draws Mermaid state diagrams (`stateDiagram` and `stateDiagram-v2`) with the same layout,
themes, and outputs as flowcharts:

```mermaid
stateDiagram-v2
  [*] --> Still
  Still --> Moving : push
  Moving --> [*]
```

In the editor the drawing side takes adding, renaming, connecting, and deleting states and
transitions, and dragging a state into a composite state. Other drawing edits say why they are
off.

## What is read

| Syntax | Drawn as |
|---|---|
| `s1`, `state "Description" as s1`, `s1 : Description` | a rounded state; more descriptions add lines |
| `s1 --> s2`, `s1 --> s2 : label` | a transition with an arrow, labeled in the middle |
| `[*]` | a start dot as a source, an end ring as a target, one of each per composite state |
| `state Name { ... }` | a composite state, titled with its name; nested freely |
| `--` inside a composite state | concurrent regions, each in a dashed box |
| `state f <<fork>>`, `<<join>>` | a bar across the direction of flow |
| `state c <<choice>>` | a small diamond |
| `note left of s : text`, `note right of s` ... `end note` | a note beside the state, joined by a dashed line |
| `direction TB\|BT\|LR\|RL` | the diagram's direction, or a composite state's |
| `classDef`, `class s1,s2 name,name`, `s1:::name`, `style` | colors and strokes, as in flowcharts |
| `click s "url"`, `click s href "url" "tip"` | a [link](syntax.md#links) in SVG and PDF output, opened in a new tab unless it names a target |
| `hide empty description`, `scale 350 width` | nothing: Mermaid reads and ignores them too |
| `%%` comments, frontmatter `title`, `accTitle`, `accDescr` | as in flowcharts |

A note left of a state sits above it in a left-to-right diagram, and one on the right sits below.
A note on a composite state sits beside its box.

## Not drawn

These are warnings on the line that has them, and the rest of the diagram is drawn:

- `click` with a callback, or on a composite state
- floating notes (`note "text" as N`), which Mermaid parses but does not draw either
- transitions between two concurrent regions of one composite state
- transitions between a composite state and a state inside it
- `--` outside a composite state (it separates regions only inside one)
- other stereotypes, such as `<<history>>`, which draw as a plain state
