# ASCII Renderer

Renders a flowchart as terminal text using the layout (`layout.md`) with one cell per character.

## ASCIIR-1 Output

The output is the diagram's rows, one line each, with trailing spaces removed and a final newline.
A character as wide as two cells (per Unicode East Asian width) takes two cells. An empty diagram
renders as an empty string.

A drawing of more than 2^22 cells keeps its full width (up to 2^22 columns) and as many top rows
as fit, and ends with the line `... cut off: the drawing is <columns> columns by <rows> rows`.
Tests: `cuts_off_past_the_limit` in `ascii/canvas.rs`.

Text set in columns (a label, then a bar or value) is padded by at most 256 spaces to line up
with the other rows, and a decoration indents the drawing by at most 256 spaces; a longer label
runs its own row's columns to the right. Tests: `padding_is_bounded` in `ascii/pie.rs`,
`ascii/journey.rs`, `ascii/gantt.rs`, `ascii/sankey.rs`, and `ascii/treeview.rs`;
`a_wide_footer_does_not_indent_every_row` and `block_padding_is_bounded` in `ascii/decor.rs`.

## ASCIIR-2 Charsets

`ascii` (the default, for `Options::default()` and `sirene ascii`) draws lines, arrowheads, and
marks with only `-`, `|`, `+`, `.`, `'`, `:`, `=`, `/`, `\`, `<`, `>`, `(`, `)`, `^`, `v`, `x`,
`o`, `*`, `@`, `?`, `1`, and `#`. Labels are printed as given,
except that the stereotypes sirene adds (`«interface»`, `«include»`) are written `<<interface>>`
and `<<include>>`, sized before layout. `unicode` draws with box-drawing characters (`Options::UNICODE`,
`sirene text`), and `unicode-math` (as `unicode` outside formulas) adds math glyphs in formulas.
Tests: `fixture_prefixes_draw` in `crates/sirene-core/tests/prefixes.rs` (no drawing characters
outside the source's own text), `unicode_math_draws_as_unicode` in `ascii/gantt.rs`, and the
`ascii` snapshots.

A control character in a label (C0, DEL, or C1, other than the line breaks between rows) is
written as a space and takes one column, in every diagram type, so the text never holds a
terminal escape sequence. In drawings laid out on a grid, a combining mark is written after the
character before it and takes no column; other zero-width characters (joiners, direction marks,
variation selectors) are dropped. Clearing cells (under a sequence note or header) drops their
marks cell by cell, so it costs the cells cleared, not the marks drawn (LANGS-8). Tests:
`control_characters_never_reach_the_output`, `sanitize_keeps_line_breaks_and_marks`, and
`combining_marks_are_kept_in_labels` in `ascii/tests.rs`; `combining_marks_go_with_their_character`
and `clears_among_many_marks_are_linear` in `ascii/canvas.rs`.

## ASCIIR-3 Nodes

A node is a box one cell of padding wider than its label on each side, one row per label line.
The border marks the shape:

| Shapes | Unicode | ASCII |
|---|---|---|
| `rect` and shapes not listed | `┌┐└┘` | `+` corners |
| `rounded`, `event` | `╭╮╰╯` | `.` and `'` corners |
| `stadium`, circles, `ellipse` | `╭╮╰╯` with `(` `)` sides | `.` `'` corners, `(` `)` sides |
| `dbl-circ` | double lines | `=` lines, `+` corners |
| `diam` | `╱╲` corners | `/` `\` corners |
| `hex` | `╱╲` corners with `<` `>` sides | `/` `\` corners, `<` `>` sides |
| `odd` | `>` left side | `>` left side |
| `lean-r`, `lean-l`, `trap-b`, `trap-t` | `╱` / `╲` sides by slant | `/` `\` sides |
| `fr-rect` | inner vertical bars | inner `\|` bars |
| `cyl` and cylinders | rounded, with a line under the top | same with `-` |
| `text` | no border | no border |

Label lines are centered. Markdown labels drop `**` and `*` emphasis markers.

## ASCIIR-4 Edges

Edges are drawn along their routes. Normal strokes use light lines, thick strokes heavy lines
(`=` in ASCII), and dotted strokes dashed lines (`.` and `:` in ASCII); invisible edges and their
labels are not drawn. Arrowheads sit in the cell before the border: `▼▲►◄` (`v^><`) for points,
`x` for crosses, `o` for circles, `⊕` (`+`) for a circle with a plus, `■` and `□` (`#`) for
squares, and `┴┬┤├` (`-` and `|`) for bars. Lines that meet merge into junction characters, and an edge
without an arrowhead at a node joins that node's border. Edge lines are gathered as straight
spans and merged before drawing, so edges over the same cells cost those cells once and the
time grows with the canvas, not with the sum of the edges' lengths (LANGS-8). Tests:
`overlapping_edges_draw_in_linear_time`, `spans_match_cells`, and `spans_draw_as_cells` in
`ascii/mod.rs`.

A note's dotted connector runs from its node, or from the note before it on the same side, to
the note, so it never crosses another note's box. Tests: `notes_on_one_side_chain_their_connectors`
in `ascii/mod.rs`.

## ASCIIR-5 Edge labels

An edge label is drawn over its route in the label rect, lines centered.

## ASCIIR-6 Clusters

A cluster is a light box with its title, padded by a space on each side, on the top border where
the layout places it (LAYOUT-11), and the title's further lines under the first. Edges crossing
the border join it.

## ASCIIR-7 Title

A diagram title is printed first, each of its lines centered, followed by a blank line. A blank
title prints nothing.

## ASCIIR-8 Spacing

| | Top-bottom | Left-right |
|---|---|---|
| Gap between nodes in a rank | 3 columns | 1 row |
| Gap between ranks | 2 rows | 4 columns |
| Cluster padding | 2 columns, 1 row | 1 row, 2 columns |
