# PlantUML Skinparam

Mapping of PlantUML `skinparam`, `<style>` blocks, and `!theme` to sirene's themes and element
styles (PUML-4), in `sirene_core::plantuml`. Reference: <https://plantuml.com/skinparam>. Today
each is a warning and is skipped, except `actorStyle` in use case diagrams.

## PSKIN-1 Scope

Read: the background, border, and font colors per element kind (`rectangleBackgroundColor`,
`classBorderColor`, `noteFontColor`, ...), and the global `BackgroundColor`, `BorderColor`,
`FontColor`, `FontSize`, and `ArrowColor` (`sequenceArrowColor` and the like set the same). In
the use case, component, deployment, class, state, and activity diagrams an element setting
becomes a `Style` (`fill`, `stroke`, `color`) ahead of the element's own `#color`, on the nodes
and containers of that kind; in sequence diagrams the `participant` and `actor` settings set the
theme's node colors; the global settings are theme variables (`background`, `nodeBorder`,
`nodeTextColor`, `fontSize`, `lineColor`) in `Parse::lower_themed`. Not read, and a warning naming
the setting: `FontName`, `roundCorner`, `shadowing`, `monochrome`, line styles and thicknesses,
and any element a kind does not have.

## PSKIN-2 Blocks and themes

`skinparam x {` ... `}` (nested too) and `skinparam x y` set the same values. A `<style>` block's
selectors for element names are read for the same subset, with `LineColor` as the border color
and `root`, `document`, and `...Diagram` selecting no element. `!theme NAME` is a warning, as
are stereotype selectors (`.name`) and `:hover`. Local and remote themes are not read (PUML-4).

## PSKIN-3 Open questions

- Which of the roughly 150 parameters real files use most; the subset above comes from the
  language reference, not usage.
- Whether `<style>` selectors beyond element names (`.stereotype`, `:hover`) are worth reading.
