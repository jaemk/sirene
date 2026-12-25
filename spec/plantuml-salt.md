# PlantUML Salt Wireframes

PlantUML `@startsalt` documents (PUML-2), drawn as a wireframe in a wireframe model
(`sirene_core::salt`) with its own scene builder (`scene/salt.rs`) and ASCII renderer
(`ascii/salt.rs`) (LANGS-2). Reference: <https://plantuml.com/salt>. Status: partial; the
widgets, grids, tabs, menu bars, trees, and scroll bars below are drawn, the rest is a warning.

## PSALT-1 Widgets

Text, buttons `[ text ]`, radio buttons `( )` and `(X)`, checkboxes `[ ]` and `[X]`, text fields
`"text"`, and droplists `^text^`, each in a cell. A radio button or checkbox takes the text after
it as its label. Tests: `widgets` in `salt/mod.rs`, `draws_every_widget` in `scene/salt.rs`.

## PSALT-2 Containers

`{ ... }` is a grid, with `|` between columns and a line per row; a grid may be written on one
line. The character after `{` picks grid lines: `#` all, `!` vertical, `-` horizontal, `+`
outside only. A nested `{ }` is a sub-grid. `{^"title" ... }` is a group box. The separators
`..`, `==`, `~~`, and `--` alone in a cell draw a rule across the row. Rows without an outer
`{ }` are one plain grid. Nesting deeper than 64 levels is an error.

`{/ a | b }` is a row of tabs (the first drawn selected) over a line; `{* a | b }` is a menu bar
filled across the grid's width. Rows after the first of a menu (its drop-downs) are drawn as
plain rows. `{T` is a tree: each line is a `Widget::Node` whose `+` count is its depth, drawn
indented with a stub. `{S` draws a vertical and a horizontal scroll bar, `{SI` the vertical,
`{S-` the horizontal, in a border around the grid. `GridKind` in the model holds which. A `{T`
or `{S` not followed by a blank is a plain grid whose first cell starts with that letter.
`*` spanning a cell to the left and `.` leaving one empty in a table are text.

## PSALT-3 Not drawn

Icons (`<&name>`) and pseudo-sprites (`<<...>>`) are a warning naming the construct, and the
text is drawn as written. Creole or HTML markup in text is drawn as written, and so is `\n`, as in
PlantUML. `title`, `header`, and the other decorations are drawn around the wireframe (PCOM-1);
one on a line with a `|` is a row of cells. The settings of the whole diagram are read (PUML-4).
A line starting with `'` or a `!` directive is not a row, and a `}` that closes no grid is a
warning. A document with no `@endsalt` warns for that word.

## PSALT-4 Editing

A wireframe draws read-only (LANGS-5), with every widget owned by the diagram.

## PSALT-5 Open questions

- Widget metrics: PlantUML sizes widgets from its font and a fixed padding; sirene's text
  metrics (DISPLA-4) decide the sizes here, so output differs.
- `{{salt ... }}` inside an activity diagram is a node holding a wireframe, which the graph
  model has no shape for.
- Menu drop-downs, tree line styles (`{T!`, `{T-`, `{T+`), and tabs with a body panel.
