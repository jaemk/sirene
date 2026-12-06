# PlantUML Ditaa

PlantUML `@startditaa` documents (PUML-2): ASCII art read as shapes, in `sirene_core::ditaa`
with `scene/ditaa.rs` and `ascii/ditaa.rs`. Reference: <https://plantuml.com/ditaa>. Status:
partial.

## PDITAA-1 Shapes

A closed outline of `+`, `-`, and `|` is a box (the smallest outline from each `+` or `/`
corner; boxes nest and share edges); `/` and `\` corners round it. A tag in the box
sets a shape: `{c}` choice, `{d}` document, `{io}` input and output, `{mo}` manual operation,
`{o}` ellipse, `{s}` storage, `{tr}` trapezoid. Tags are read and removed from the text, and
the scene draws the outline: a diamond, a rectangle with a wavy bottom, a right-leaning
parallelogram, a trapezoid narrower at the bottom (`{mo}`) or the top (`{tr}`), an ellipse, and
a cylinder. The text renderer keeps the rectangle, as it redraws the grid as read. `cRED`, `cGRE`, `cBLU`, `cPNK`, `cYEL`,
`cBLK`, `cGRY`, `cWHT`, and `cXXX` (three hex digits) fill a box, and the text inside is its
label. Lines of `-`, `|`, `=`, and `:` join boxes, with `>`, `<`, `^`, and `v` as arrowheads;
`=` and `:` are dashed. A single `-` or `|` is text. Text is split into runs at two spaces.

## PDITAA-2 Options

`-E` and `--no-separation`, `-S` and `--no-shadows` are read and have no effect; `scale=N` (up
to 10) scales the drawing. An option sirene does not read is a warning naming it.

## PDITAA-3 Drawing

Boxes and lines are drawn at their character-grid positions, scaled to a cell size; there is no
layout pass, since the source is the layout. ASCII output redraws the grid as read, without the
tags. A drawing is at most 400 characters wide and tall, and a search budget bounds the work on
adversarial input; past either the document is an error.

## PDITAA-4 Open questions

- Ditaa's recognizer handles arbitrary closed outlines, text that overlaps lines, and corner
  heuristics. This covers rectangles and orthogonal lines first, and a shape it cannot close is
  a warning with the text left in place.
- The output is a picture of ASCII art; the value is mostly in the SVG and PNG exports.
