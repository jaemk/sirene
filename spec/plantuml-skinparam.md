# PlantUML Skinparam

Mapping of PlantUML `skinparam`, `<style>` blocks, and `!theme` to sirene's themes and element
styles (PUML-4), in `sirene_core::plantuml`. Reference: <https://plantuml.com/skinparam>. PSKIN-1
lists the settings that are read, and PSKIN-5 those that are ignored; any other is a warning and is
skipped.

## PSKIN-1 Scope

Read: the background, border, and font colors per element kind (`rectangleBackgroundColor`,
`classBorderColor`, `noteFontColor`, ...), and the global `BackgroundColor`, `BorderColor`,
`FontColor`, `FontSize` (each also with `default` before it), and `ArrowColor`
(`sequenceArrowColor` and the like set the same). In
the use case, component, deployment, class, state, and activity diagrams an element setting
becomes a `Style` (`fill`, `stroke`, `color`) ahead of the element's own `#color`, on the nodes
and containers of that kind, and those of `class` on everything a class diagram draws as one, under
those of its own keyword; in sequence diagrams the settings of `participant`, `actor`, `database`, and
the other kinds, and of `note`, set the `color` (the fill), `border`, and `text_color` of those that
have none of their own; the global settings are theme variables (`background`, `nodeBorder`,
`nodeTextColor`, `fontSize`, `lineColor`) in `Parse::lower_themed`. An element's `BorderThickness` (`LineThickness` in a
`<style>` block; a number from 0 to 32) and `LineStyle` (`dashed` is `5 5`, `dotted` `2 3`,
`solid` none, or `dash-gap` separated by `-`, `;`, `,` or a space) become the `stroke-width` and
`stroke-dasharray` styles, in the same kinds as the colors and not in sequence diagrams. An
element's `RoundCorner` (0 to 32) becomes a `border-radius` style, the corner radius in pixels
of a node drawn as a rectangle (square when 0, at most half its shorter side); without an element
it is that of every element but notes. `actorStyle` (`awesome`, `hollow`, `default`, `stickman`) is
read in use case diagrams (PDSC-2); another value is a warning. Not read, and a warning naming the
setting: `monochrome true`, `LineStyle` with no element or in a sequence diagram, and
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
before its `{`, `/* */` comments are skipped, and `</style>` may end a line. Selectors such as
`:hover` are a warning.

`!theme NAME` takes the colors of one of the themes PlantUML comes with, from `plantuml/themes.txt`:
for the page (its background, lines, and text), a box, a note, a package, and the elements a theme
colors in their own way (`database`, `interface`, `storage`, ...) in sequence, use case, component,
and deployment diagrams, a fill, a border, and a text color. Page, box, and package are theme
variables, and the rest are styles as in PSKIN-1, under every setting of the document and the
element's own color, wherever the line is. The text color of an element is dropped where another
fill is set. The other kinds take the colors of the page and the box: a mindmap's branches and a
Gantt chart's bars keep theirs, and where a kind has one color for its text that does not read on
the box's fill, the fill is a quarter of it over the page's color. The ring of an end circle is
filled with the page's color. Only the colors are read: not the fonts, corners, or procedures a theme defines, and not
the colors of `legend`, `title`, or the parts of a class. The file is made from PlantUML's theme files
with these changes: a transparent page is white, or `#1e1e1e` in themes made for a dark one; a text
color with less than a 3:1 contrast to its fill is replaced by one that reads on it; and lines that
do not show on the page are darker or lighter. `sunlust` is left out, as its license is the GPL, and
is a warning with any other unknown name. `!theme NAME from PATH` is a warning. Tests: `themes` in
`tests/plantuml.rs`, `themes_read` in `plantuml/themes.rs`, and `themes_are_under_the_settings` in
`plantuml/skin.rs`.

## PSKIN-5 Settings that are ignored

What only changes the look of a drawing that says the same is ignored without a warning (LANGS-6):
fonts (`...FontName`, `...FontStyle`, and the `FontSize` of an element), line widths and corners where
PSKIN-1 does not read them, `shadowing`, padding and alignment, the routing of lines (`linetype`),
spacing (`nodesep`, `ranksep`), sizes (`dpi`, `wrapWidth`, `maxMessageSize`, ...), the variant of a
shape (`componentStyle`, `packageStyle`, `actorStyle` in other kinds), `handwritten`, `style`, and
`monochrome false`. So are the statements `skin NAME` and `scale ...`. Tests:
`settings_of_the_look_are_quiet` in `plantuml/skin.rs`.

## PSKIN-6 Stereotypes

A setting with `<<name>>` after its element (`skinparam rectangle<<ext>> {`) or its property
(`rectangleBackgroundColor<<ext>>`), or under `.name` in a `<style>` block, is for the elements with
that stereotype, compared without case, spaces, and `_`. With no element it is for every element with
it. It wins over the setting of the kind of element, and the element's own `#color` over it. It is
read where PSKIN-1's element settings are, on packages too, in state diagrams on composite states, and
on notes (PCLS-8; test `stereotypes_of_notes_have_settings`). A state's stereotype that is no shape
or color (PSTA-3) and has no setting is a warning. `hide stereotype` leaves stereotypes out of class,
use case, component, and deployment diagrams. Tests: `stereotype_settings` and `hidden_stereotypes` in
`tests/plantuml.rs`.

## PSKIN-4 Inline styles

After the name of an element, container, state, class, or package, after a note's position or
alias, and after the far end of a link, `#color` and parts separated by `;` style that one thing:
`back:color` (the same as `#color`), `line:color`, `text:color`, `line.dashed`, `line.dotted`,
and `line.bold`. `##color` and `##[dashed]color` (`dotted`, `bold`) set the border. On an element
they are the `fill`, `stroke`, `color`, `stroke-dasharray` (`5 5`, `2 3`), and `stroke-width`
(2 pixels) styles, after the settings of PSKIN-1; on a link `#color` is the line's, and the
strokes are those of `-[dashed]->` (PCLS-4). A `:` ends the style unless it follows a part that
takes a value, so `#pink;line:red : text` has a text. `header:color`, `shadowing:true`, and any
other part are warnings, as is an unknown color. In a sequence diagram the styles of participants and
notes are their `color`, `border`, and `text_color`, and a dashed, dotted, or bold border is a
warning. Tests: `plantuml::inline`.

## PSKIN-3 Open questions

- Which of the roughly 150 parameters real files use most; the subset above comes from the
  language reference, not usage.
- Resolved: `<style>` selectors for stereotypes are read (PSKIN-6). `:hover` and `:depth(n)` are not.
