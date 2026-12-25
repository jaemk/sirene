# PlantUML Skinparam

Mapping of PlantUML `skinparam`, `<style>` blocks, and `!theme` to sirene's themes and element
styles (PUML-4), in `sirene_core::plantuml`. Reference: <https://plantuml.com/skinparam>. PSKIN-1
lists the settings that are read; any other is a warning and is skipped.

## PSKIN-1 Scope

Read: the background, border, and font colors per element kind (`rectangleBackgroundColor`,
`classBorderColor`, `noteFontColor`, ...), and the global `BackgroundColor`, `BorderColor`,
`FontColor`, `FontSize`, and `ArrowColor` (`sequenceArrowColor` and the like set the same). In
the use case, component, deployment, class, state, and activity diagrams an element setting
becomes a `Style` (`fill`, `stroke`, `color`) ahead of the element's own `#color`, on the nodes
and containers of that kind; in sequence diagrams the `participant` and `actor` settings set the
theme's node colors; the global settings are theme variables (`background`, `nodeBorder`,
`nodeTextColor`, `fontSize`, `lineColor`) in `Parse::lower_themed`. An element's `BorderThickness` (`LineThickness` in a
`<style>` block; a number from 0 to 32) and `LineStyle` (`dashed` is `5 5`, `dotted` `2 3`,
`solid` none, or `dash-gap` separated by `-`, `;`, `,` or a space) become the `stroke-width` and
`stroke-dasharray` styles, in the same kinds as the colors and not in sequence diagrams. An
element's `RoundCorner` (0 to 32) becomes a `border-radius` style, the corner radius in pixels
of a node drawn as a rectangle (square when 0, at most half its shorter side). `actorStyle`
(`awesome`, `hollow`, `default`, `stickman`) is read in use case diagrams (PDSC-2); another
value there is a warning. `shadowing` turned off (`false`, `no`, `0`) is what is drawn. Not read,
and a warning naming the setting: `FontName`, `shadowing` with another value,
`monochrome`, `linetype` (edges keep their routing), `actorStyle` outside use case diagrams,
`BorderThickness`, `LineStyle`, and `RoundCorner` with no element or in a sequence diagram, and
any element a kind does not draw. Class diagrams style each node by its declaration keyword
(`class`, `interface`, `enum`, ...) and containers as `package`; state diagrams style `state`
nodes and activity diagrams `activity` nodes, not start, end, choice, or fork shapes. Settings
inside a closed block are text: a note (`note`, `hnote`, or `rnote`, after `/` or `floating`,
then a position word, and no `:` label outside quotes and `[[...]]`, up to any of `end note`,
`end hnote`, `end rnote`), a `legend`, `header`, `footer`, or `title` with at most position
words, and `ref over ...`. A block runs to the next closer of its kind; an opener with no closer
after it is not a block, and a line in a class body (a field named `title`) is never an opener.
`skinparam -> B`, `skinparam ..|> B`, and a field `skinparam : String` are not settings. An
unclosed `<style>` block keeps its last property. JSON, YAML, EBNF, regex, Salt, board, and wire
documents read the settings for the theme and leave their lines out of the body (PUML-4).

## PSKIN-2 Blocks and themes

`skinparam x {` ... `}` (nested too) and `skinparam x y` set the same values. A `<style>` block's
selectors for element names are read for the same subset, with `LineColor` as the border color
and `root`, `document`, and `...Diagram` selecting no element. A selector may sit on the line
before its `{`, `/* */` comments are skipped, and `</style>` may end a line. `!theme NAME` is a warning, as
are stereotype selectors (`.name`) and `:hover`. Local and remote themes are not read (PUML-4).

## PSKIN-4 Inline styles

After the name of an element, container, state, class, or package, after a note's position or
alias, and after the far end of a link, `#color` and parts separated by `;` style that one thing:
`back:color` (the same as `#color`), `line:color`, `text:color`, `line.dashed`, `line.dotted`,
and `line.bold`. `##color` and `##[dashed]color` (`dotted`, `bold`) set the border. On an element
they are the `fill`, `stroke`, `color`, `stroke-dasharray` (`5 5`, `2 3`), and `stroke-width`
(2 pixels) styles, after the settings of PSKIN-1; on a link `#color` is the line's, and the
strokes are those of `-[dashed]->` (PCLS-4). A `:` ends the style unless it follows a part that
takes a value, so `#pink;line:red : text` has a text. `header:color`, `shadowing:true`, and any
other part are warnings, as is an unknown color. Tests: `plantuml::inline`.

## PSKIN-3 Open questions

- Which of the roughly 150 parameters real files use most; the subset above comes from the
  language reference, not usage.
- Whether `<style>` selectors beyond element names (`.stereotype`, `:hover`) are worth reading.
