# WYSIWYG Editing

Editing a diagram in its window: the source text in a pane beside the drawing, and edits made on
the drawing itself, written back to the source. Tests: `crates/sirene-gui/src/window_tests/editor.rs`,
`crates/sirene-gui/src/window_tests/drawing.rs`, and the unit tests in `crates/sirene-gui/src/document.rs`.

## WYSIWY-1 Source pane

Each window has a source pane to the left of the drawing: a code editor (gpui-component's
`Editor`) with line numbers, undo/redo, and search over the document's text. ToggleSource
(secondary-e) shows and hides it; it is shown by default, and new windows show or hide it as it
last was (GUISHE-11). Hiding it keeps its text, undo history,
and cursor.

## WYSIWY-2 Live drawing

Every change to the source text re-parses the document and redraws the diagram. Diagnostics are
shown in the editor at their source ranges, with their severity, and in the status bar as in
GUISHE-7.

## WYSIWY-3 Unsaved edits

A document is edited when its text differs from the text last read from or written to its file,
or for Untitled, from the text it opened with. An edited document shows `NAME (edited)` as its window title and in
the status bar.

## WYSIWY-4 Saving

Save (secondary-s) writes the text to the document's file, replacing it through a temporary file
in the same directory, and the document is no longer edited. The text is synced to disk before
the rename, the file keeps its permissions, owner, and group, and a symlinked file stays a symlink
(its target is written). An unresolvable symlink is not replaced. Each save creates its own
temporary file without disturbing existing files. When the owner cannot be kept (another user's file), or the directory does not allow a new file,
the file is overwritten in place instead. A read-only file is not saved: `cannot write PATH: the file is read-only`. Save As (secondary-shift-s), and
Save on an Untitled document, ask for a path first (starting in the directory an export would,
GUISHE-9, with `diagram.mmd` for Untitled, or `diagram.puml` or `diagram.dot` when that is its
language); the window then shows that file. A failed
write leaves the document edited and shows the error in the status bar.

## WYSIWY-5 Changes on disk

The file poll of GUISHE-3 keeps running. When the file changes and the document is not edited, the
new text replaces the editor's text, keeping the cursor line where it still exists. When the
document is edited, the editor keeps its text and the status bar says the file changed on disk;
Reload replaces the edits with the file's text; undoing the edits takes the file's text too, and
the status clears when the file goes back to the saved text. Reload on an edited document first
asks ("Discard your changes to NAME?", Reload or Cancel); on an Untitled document it does nothing.
Save after the file changed on disk
first checks the current file and asks before overwriting changes or a file that could not be read (Overwrite or Cancel); Cancel changes nothing. The check also applies before the next poll and when Save As selects an alias of the current file. A file that could not be read may instead be saved to a different path. A confirmed save checks again that the file has not changed while the prompt was open.

A change to a file that a PlantUML document includes (PPRE-6) draws the document again, edited or
not.

A poll reads the file only when its metadata moved since the last read: size, modification time,
and on Unix device, inode, and change time. A file modified within 2 seconds of the last read is
read on every poll, since a same-size write in that window may leave the time unchanged; a
modification time more than 2 seconds in the future is trusted, since no write since the last
read can have landed on it. A file that changed under unsaved edits is read once per change, not
on every poll. A Visio package's bytes are compared before it is drawn again.

## WYSIWY-6 Closing with unsaved edits

CloseWindow, and Quit for each window, ask whether to save an edited document: Save writes it (as
in WYSIWY-4) and closes, Don't Save closes, and Cancel keeps the window open. Quit stops at the
first Cancel.

## WYSIWY-7 New documents

New (secondary-n), and launching with no files, open a window with an Untitled document whose
text is a starter flowchart: `flowchart TD` and one `A --> B` edge. File > New Diagram opens one
that starts as a small diagram of the type chosen: a Mermaid type (those less used under More
Mermaid), a PlantUML type, or DOT. Open (GUISHE-5) shows its first file in such a window while it is
not edited. The documents are in `crates/sirene-gui/src/starters.rs`. Tests: `starters_are_drawn`
there, and `new_diagram_of_a_type` in `crates/sirene-gui/src/window_tests/editor.rs`.

## WYSIWY-8 Source edits

`sirene_core::flowchart::edit` turns a change to the diagram into one `TextEdit` (a byte range of
the source and its replacement), the smallest that makes the change. Text outside the statements
it touches, including comments and formatting, is kept byte for byte. Tests:
`crates/sirene-core/tests/flowchart_edit.rs`.

- `set_node_label`: replaces the label of the node's last mention with a shape, or adds `[...]`
  after its first mention. Nodes whose label comes from `@{ label: ... }` are not edited.
- `set_edge_label`: replaces a `|...|` label in place; otherwise rewrites the edge's stroke in
  canonical form (keeping its stroke kind, arrowheads, and length) with a `|...|` label, or
  without one when the label is empty. Edges written in one statement with `&` share a label.
- `add_node` and `add_edge`: append a statement at the end of the document, indented like the
  last top-level statement. New node ids are the first of `A` to `Z`, then `n1`, `n2`, ..., that
  the source does not use or name (a `class` statement can name a node not written yet).
- `delete`: removes nodes, edges, and every edge touching a removed node. A chain that loses a
  middle edge or node is split into one statement per remaining piece, on its own line. A piece
  left as a single bare node is dropped when the node was already mentioned before it in the same
  subgraph (or at the top level), so node order, subgraph membership, and what later `class` and
  `style` statements apply to stay the same. `class` lists drop
  removed ids, `style` and `click` statements for removed nodes go, `linkStyle` indexes are
  renumbered, and the `id@{ ... }`, `class`, and `style` statements of removed edges go,
  including edges removed with a node. A statement that ends up empty
  is removed with its line when it was alone on it, otherwise with the `;` between it and its
  neighbor.
- `set_node_shape`: a shape with classic delimiters (`[...]`, `(...)`, `{...}`, and the other 12)
  replaces the delimiters of the node's last mention that has them, or adds them with the label
  after its first mention, and drops `shape` from the node's `@{ ... }` (the whole `@{ ... }` when
  nothing else is in it). Any other shape sets `shape: NAME` in the `@{ ... }` of the node's last
  mention with delimiters or metadata (or its first mention), adding `@{ shape: NAME }` when there
  is none. A label written as unquoted text is rewritten as for `set_node_label`; quoted labels
  are kept.
- `set_edge_line`: rewrites the edge's stroke in canonical form with the given stroke, arrowheads,
  and length (clamped to 1..=10), keeping its label as `|...|`.
- `reverse_edge`: an edge alone in its statement swaps its two ends in place. An edge in a chain is
  deleted (as `delete` does) and appended reversed, with its stroke and label, as its own
  statement. Edges that share a stroke (`A & B --> C`), and edges with an id in a chain, are not
  reversed.
- Labels are written bare when they are one line of letters, digits, spaces, and `_.,!?'`;
  otherwise quoted, with `"`, `#`, `&`, `<`, and (outside markdown) `` ` `` as entity codes and line
  breaks as `<br>`. Markdown labels stay markdown strings. Parsing the written label gives back
  the text with control characters as spaces and each line trimmed. Setting a label to the text
  it already has makes no edit.

## WYSIWY-9 Selection

Clicking a node or an edge (or its label) on the drawing selects it; shift-click adds it to the
selection or removes it. Clicking empty space or a subgraph clears the selection, as does
Deselect (escape). Selected items are outlined in the theme's accent color. Selecting one item
selects its source in the pane (a node's first mention, an edge's stroke and label) without
taking focus. Nodes stay selected by id and edges by index while the document changes, as long
as they exist. Clicking the drawing gives it focus.

## WYSIWY-10 Label editing

Double-clicking a node or an edge, or Rename (enter) with one item selected, opens a text field
over it holding its label, with line breaks shown as `<br>`. Enter applies the label (WYSIWY-8),
turning `<br>` back into line breaks; escape or leaving the field cancels. Enter on the text the
field opened with makes no edit, so a label holding a literal `<br>` keeps it. An empty edge
label removes the label.

## WYSIWY-11 Adding and connecting

AddNode (secondary-shift-n) adds a node labelled `New node`; with one node selected, it also adds
an edge from that node to the new one. The new node is selected and its label opens for editing.
Dragging from a node and releasing on another node (or the same one) adds an edge between them;
a line follows the pointer while dragging; releasing on empty space in the drawing adds a node
(WYSIWY-15). Dragging from empty space pans.

## WYSIWY-12 Deleting

Delete (backspace or delete, with the drawing focused) removes the selected nodes and edges
(WYSIWY-8) and clears the selection.

## WYSIWY-13 Drawing edits and undo

Changes made on the drawing are applied to the source pane's text as one edit each, so they mark
the document edited and the pane's own undo reverts them. The document has one history, the pane's:
Undo (secondary-z) and Redo (secondary-shift-z) step through what was typed and what was changed on
the drawing in the order it was done, from the drawing and from the pane, shown or hidden. Showing
another document or Markdown block starts a new history.

## WYSIWY-14 Right-click menu

A right press on the drawing selects the item under it (keeping the selection when the item is
already in it; clearing it over empty space) and opens a menu for the selection. Its items act on
every selected item of their kind, as one drawing change (WYSIWY-13):

- Nothing selected: Add Node, Select All, Fit Window.
- One item: Rename.
- Nodes: Shape (the 15 classic shapes, then More with the rest; the current shape of one selected
  node is checked), Add Node After and Add Node Before (one node: a new node with an edge from
  or to it, selected with its label open), Connect To and Connect From (an edge from or to each
  other node, named by its label's first line and id).
- Edges: Line (Solid, Thick, Dotted, Invisible), Arrows (at end, at start, at both ends, none,
  circle at end, cross at end), Reverse, Longer and Shorter (one rank more or fewer, 1 to 10;
  disabled at the limit for one edge).
- Delete.

The same edits are actions (GUISHE-5). Tests: `crates/sirene-gui/src/window_tests/context_menu.rs`.

## WYSIWY-15 Shape bar and quick adds

In a Mermaid flowchart, whose nodes take shapes, a bar at the top left of the drawing has a
button for each of rect, rounded, stadium, diamond,
hexagon, circle, cylinder, and lean right, each showing that shape as the drawing draws it, with
an "Add SHAPE" tooltip. A button runs AddShape: like AddNode (WYSIWY-11), a node labelled
`New node`, linked from the one selected node if there is one, then selected with its label
open, but in that shape (written as `set_node_shape` writes it, WYSIWY-8). Presses on the bar
do not reach the drawing.

Double-clicking empty space on the drawing (or a subgraph) adds an unlinked node the same way.
Dragging from a node and releasing on empty space inside the drawing adds a node with an edge
from the dragged node; releasing outside the drawing, or on an edge, adds nothing. Each is one
drawing change (WYSIWY-13). Tests: `crates/sirene-gui/src/window_tests/shape_bar.rs` and
`dragging_connects_and_pans` in `crates/sirene-gui/src/window_tests/drawing.rs`.

A node added by a double-click or a drag that ends inside a subgraph is added to that subgraph
(`move_to_subgraph`, WYSIWY-16), except that a drag ending on another subgraph than the dragged
node's moves the dragged node into it instead.

## WYSIWY-16 Layout hints

Edits that steer the layout without positions, as source edits (WYSIWY-8) and actions (GUISHE-5):

- `set_direction`: replaces the header's direction or adds one after `flowchart`/`graph`. For a
  subgraph, it replaces the last `direction` statement or adds one after the subgraph header.
  It uses semicolons for a semicolon-terminated header and the body's indentation after a
  newline-terminated header. Directions are written as `TD`, `BT`, `LR`, or `RL`. The edit is
  skipped when the statement already gives the requested direction.
- `keep_together`: appends `A ~~~ B`, an invisible edge.
- `group`: appends `subgraph groupN [TITLE]` with a bare mention of each node and `end`, at the
  end of the subgraph the nodes share (so it nests there) or of the document. `groupN` is the
  first unused. No edit when the nodes are in different subgraphs.
- `ungroup`: removes the `subgraph` and `end` lines, takes one indent level off the lines
  between, and removes the subgraph's own `direction`, its `style` statements, and its id from
  `class` lists. Other mentions of the subgraph in node and edge statements become its members
  joined with `&`, so `s --> C` becomes `A & B --> C`, and `linkStyle` indexes of an edge that
  became several list them all. No edit when an edge at the subgraph has an id or the subgraph
  has no members, or the `subgraph` or `end` line has another statement on it.
- `move_to_subgraph`: from the top level, adds a bare mention at the end of the target; from a
  subgraph, moves the node's statements in it to the end of the target or of the document. A
  moved statement's other nodes that would no longer be in the subgraph get a bare mention at
  its end. `linkStyle` indexes follow the moved edges. No edit when the result would change
  another node's subgraph (a target before the subgraph would take them first).
- `move_node` and `move_edge`: swap the statement with the node's first mention, or the edge,
  with the statement before or after it in the same subgraph or document, when that is a node
  or edge statement or a subgraph. `linkStyle` indexes follow their edges.

On the drawing: a right press on a subgraph (not on a node or edge inside it) opens a menu with
Add Node, Direction (for the subgraph, its current one checked), Ungroup (disabled when
`ungroup` makes no edit), Select All, and Fit Window; on empty space, Direction is the
diagram's. The node menu adds Group (secondary-g), Keep Together (two nodes), Move To (Top Level
and each subgraph, the one node's place checked), and for one node Move Earlier (alt-up) and
Move Later (alt-down), disabled when they make no edit; the edge menu adds Move Earlier and Move
Later for one edge, which stays selected. Move To acts on each selected node in turn as one
change. Tests: `crates/sirene-gui/src/window_tests/layout_hints.rs`, and `directions`, `keeping_together`,
`grouping`, `ungrouping`, `moving_into_subgraphs`, and `moving_statements` in
`crates/sirene-core/tests/flowchart_edit.rs`.

## WYSIWY-17 Styles panel

Styling from the drawing writes classes, not one-off `style` statements:

- `set_class_style`: sets or removes one property of a class in its last `classDef` that names
  only that class, keeping the other declarations (and any without `:`) in order; appends
  `classDef NAME PROPERTY:VALUE` when there is none; removes a `classDef` left empty.
- `apply_class`: appends `class IDS NAME` for the nodes that do not have the class yet.
- `remove_class`: drops the nodes from `class` statements naming the class, removing a statement
  left empty, and removes their `:::NAME` shorthands.
- `fresh_class_name`: the first `styleN` not used.

ToggleStyles (View > Styles Panel, secondary-i) shows a 240px panel right of the drawing.
It lists the document's classes, each with a checkbox (checked when every selected node has the
class; checking applies it to the selected nodes, unchecking removes it), a swatch of its fill
and stroke, and Edit. New Class defines `styleN` with `fill:#e8f1fb,stroke:#3b6ea5`, applies it
to the selected nodes, and edits it, as one change. The class being edited (on showing the
panel, the first class of the selected nodes) has Fill, Stroke, and Text color pickers (written
as `#rrggbb`, or `#rrggbbaa` when translucent; clearing one removes the property), Width 1 to
4 (`stroke-width:Npx`), and Line Solid or Dashed (`stroke-dasharray:5 5`). Each change is one
drawing change (WYSIWY-13). Tests: `crates/sirene-gui/src/window_tests/styles.rs`, and `class_styles` and
`applying_classes` in `crates/sirene-core/tests/flowchart_edit.rs`.

## WYSIWY-18 Edge styles

Edges are styled with `linkStyle`, which replaces an edge's earlier `linkStyle` declarations:

- `set_link_style`: sets or removes one property of edge N, starting from the declarations in
  effect for it. It rewrites the last `linkStyle` naming only N (removing one left empty, or
  only its declarations when it has `interpolate`), or appends `linkStyle N ...`. Every other
  `linkStyle` that styles N drops N from its list (a statement naming only N loses its
  declarations, keeping `interpolate`); a curve from a shared statement moves into the new one.
  `linkStyle default` is not changed.

With edges selected, the styles panel (WYSIWY-17) has an Edge section, filled from the first
selected edge: Color (`stroke`) and Text (`color`) pickers, Width 1 to 4, and Line Solid or
Dashed. Each applies to every selected edge as one drawing change. Tests: `edges_get_link_styles`
in `crates/sirene-gui/src/window_tests/styles.rs`, and `link_styles` in
`crates/sirene-core/tests/flowchart_edit.rs`.

## WYSIWY-19 Refused edits

An edit from the menus or keys that would change nothing says why (`sirene_gui::refusal`). In
the right-click menu, Group, Ungroup, Move Earlier, Move Later, Longer, and Shorter are disabled
with the reason after the name, e.g. `Ungroup (an edge to it has an id)`. From a key or the menu
bar, the status bar shows `Can't ACTION: REASON` until the document changes. The reasons:

- Group: no nodes are selected; the nodes are in different subgraphs.
- Ungroup: an edge to it has an id; it is empty and has edges; its first or last line has
  another statement.
- Move Earlier or Later: select one node or edge; nothing before (or after) it to swap with.
- Longer or Shorter: no edges are selected; already the longest (or shortest).
- Move To, or a drag onto a subgraph: it would move other nodes too. A node already in the
  target is not refused.

Tests: `crates/sirene-gui/src/window_tests/refusals.rs`.

## WYSIWY-20 Markdown files

A `.md` or `.markdown` file opens as its diagram blocks (MARKDO-1), one at a time. The source pane
shows the shown block's code, and the drawing draws it; every edit to it, from the pane or the
drawing, goes back into that block (MARKDO-3), so the rest of the file is never changed. The
document is edited while the whole file differs from the text last read or saved; Save writes
the whole file, and disk changes and Reload work on the whole file, keeping the block shown.

- The status bar has previous and next buttons around `Diagram N of M (line L)`, L being the
  block's first code line. Diagram > Next Diagram (secondary-shift-]) and Previous Diagram
  (secondary-shift-[) do the same, wrapping around. Showing another block clears the selection
  and the drawing's undo history, and fits the drawing.
- A file with no diagram blocks shows an empty source and says so in the status bar; the first
  edit adds a block at the end of the file (MARKDO-4), named `dot`, `plantuml`, or `mermaid` for
  the language its code is detected as. The name is detected again on each later edit, so it
  follows the code as it is typed.
- Save As to a diagram file (`.mmd`, `.puml`, `.dot`, ...) writes the shown block alone and
  edits that file from then on, after asking when the Markdown file has unsaved edits; Save As
  of a diagram to a Markdown file writes it in a block named for the diagram's language (its
  file extension's, or else detected). After Save As the diagram is read as the new file's
  language; a Save As that fails leaves the document on its old file, still edited.
- Export suggests `STEM-N.png`, `.svg`, or `.pdf`, as `sirene png FILE.md` names block N.

Tests: `crates/sirene-gui/src/window_tests/markdown.rs`.

## WYSIWY-21 Sequence diagrams

A Mermaid sequence diagram takes drawing edits through `sirene_core::sequence::edit`;
participants are selected as nodes (by id) and messages as edges (by their place among the
messages, as lowering counts them).

- Clicking selects a participant (its header or lifeline) or a message, and selects its source:
  the participant's first mention, or the message statement.
- Double-click or Rename edits a participant's label (the alias of its last declaration, or a new
  `participant ID as LABEL` before its first mention; a label equal to the id drops the alias) or
  a message's text. `;`, `#`, and `<` are written as entity codes, and line breaks as `<br>`.
- Dragging from a participant to another adds a message `FROM->>TO:` at the end, selected with
  its text open; to empty space it adds a participant too. Add Node, or a double-click on empty
  space, adds a participant `P1`, `P2`, ..., with a message to it from the one selected node.
- Delete removes the selected messages, and the selected participants with every statement that
  mentions them.
- Arrow sets the arrow of the selected messages (`->>`, `-->>`, `->`, `-->`, `-x`, `--x`, `-)`,
  `--)`, `<<->>`, `<<-->>`), the current one checked.
- Move Earlier and Move Later swap the one selected participant with its neighbor: the later
  one's one-line declaration, or a new `participant ID`, goes before the earlier one's first
  mention. A swap that would change a `box`, a `create`, or the messages is refused.
- Each is one undoable drawing change (WYSIWY-13). The flowchart-only edits (shapes, subgraphs,
  layout hints, styles) stay refused, with the reason `sequence diagrams take only adding,
  renaming, moving, and deleting participants and messages, and setting message arrows`. The
  right-click menu holds Add Participant, Rename, Arrow, Move Earlier, Move Later, Delete,
  Select All, and Fit Window.

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-core/src/sequence/edit.rs`.

## WYSIWY-22 State diagrams

A Mermaid state diagram takes drawing edits through `sirene_core::state::edit`; states and
transitions are selected as the flowchart's nodes and edges are. A start or end state (`[*]`)
has the id `CONTAINER:[*]start` or `CONTAINER:[*]end`, with an empty container at the top level.

- Double-click or Rename edits a state's label (the quoted label of `state "..." as ID`, or the
  text of its first description, with later descriptions removed; or a new `ID : TEXT` at the
  end, or `state ID : TEXT` for an id that is a statement keyword such as `note`; a label equal
  to the id, or empty, drops them) or a transition's label. `#`, `"`, `&`, `<`, and the `\` of
  `\n` are written as entity codes, and line breaks as `<br>`, so the label reads back as typed.
  A label added after a transition goes before a trailing `%%` comment, which moves to its own
  line. Start and end states have no label.
- Dragging from a state to another adds a transition `FROM --> TO` at the end, selected with its
  label open; one at a composite's start or end state goes inside the composite. A transition
  into a start state, out of an end state, between different composites' start and end states,
  at a concurrent region's start or end, or out of a state whose id is a statement keyword
  (`direction`, `classDef`, `class`, `style`, `accTitle`, `accDescr`, `click`, `note`, `state`)
  is refused. Dragging to empty space adds a state too.
  Add Node, or a double-click on empty space, adds a state `S1`, `S2`, ... labeled `New state`,
  with a transition to it from the one selected state.
- Dragging a state to empty space in another composite state moves it in: the one-line
  statements naming it (declarations, descriptions, notes, and transitions) outside that
  composite move to its end. A move that would also move another state, change a start or end
  state, or that meets a statement over several lines, is refused with the reason `moving the
  state with its transitions would move other states or change the transitions`.
- Delete removes the selected transitions, and the selected states with every statement that
  names them (their ids are dropped from `class` and `style` lists); a start or end state takes
  its transitions. Clearing the label of a state named only by its descriptions leaves
  `state ID`.
- Each is one undoable drawing change (WYSIWY-13). The flowchart-only edits stay refused, with
  the reason `state diagrams take only adding, renaming, connecting, and deleting states and
  transitions`. The right-click menu holds Add State, Rename, Delete, Select All, and Fit Window.

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-core/src/state/edit.rs`.

## WYSIWY-23 Class diagrams

A Mermaid class diagram takes drawing edits through `sirene_core::class::edit`; classes and
relations are selected as the flowchart's nodes and edges are. A note on its own is a node with
an id starting `note:`.

- Double-click or Rename edits a class's label (the `["..."]` of its first declaration, with
  later ones removed; a bare declaration gains `class`, and a class with none gets a new
  `class ID["..."]` at the end; a label equal to the id, or empty, drops them), a lone note's
  text, or a relation's label. The field leaves out the class's annotation. `#`, `"`, `&`, and
  `<` (and in a note the `\` of `\n`) are written as entity codes, and line breaks as `<br>`, so
  the label reads back as typed. A label added after a relation goes before a trailing `%%`
  comment, which moves to its own line.
- Dragging from a class to another adds an association `FROM --> TO` at the end, selected with
  its label open; one at a note is refused. An id that is not plain, or that is a statement
  keyword (`note`, `class`, `namespace`, `style`, ...), is written in backticks.
  Dragging to empty space adds a class too. Add Node, or a double-click on empty space, adds a
  class `C1`, `C2`, ... labeled `New class`, with a relation to it from the one selected class.
- The right-click menu on relations holds Kind (Association, Inheritance, Composition,
  Aggregation, Dependency, Realization, Link, Dashed Link), which rewrites the relation's
  symbol with the marker on the side it had (the right when it had none), e.g. `<|--` becomes
  `*--` and `-->` becomes `..|>`. A relation with markers at both ends has none checked.
- The right-click menu on one selected class holds Add Attribute and Add Method, which open the
  label field over the class with `+attribute` or `+method()`; Enter adds the text as a member
  (on a new line before the `}` of the class's last body when that is on its own line,
  otherwise as `ID : member` at the end), and Escape adds nothing. Remove Member lists the
  class's members and removes the one picked (a class named only by that `ID : member` keeps a
  `class ID`).
- Delete removes the selected relations and notes, and the selected classes with every
  statement that names them (declarations, members, annotations, relations, notes, and clicks;
  their ids are dropped from `style` and `cssClass` lists).
- Each is one undoable drawing change (WYSIWY-13). The flowchart-only edits stay refused, with
  the reason `class diagrams take only adding, renaming, connecting, and deleting classes and
  relations, setting relation kinds, and adding and removing members`. The right-click menu holds Add Class, Rename, Kind (on
  relations), Add Attribute, Add Method, and Remove Member (on one class), Delete, Select All,
  and Fit Window.

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-gui/src/window_tests/context_menu.rs`,
`crates/sirene-core/src/class/edit.rs`.

## WYSIWY-24 ER diagrams

A Mermaid ER diagram takes drawing edits through `sirene_core::er::edit`; entities and
relationships are selected as the flowchart's nodes and edges are. An entity's id is its name,
without quotes.

- Double-click or Rename edits an entity's alias (every `[...]` it has is set to `["..."]`, or
  its first mention gains one; a label equal to the name, or empty, drops them) or a
  relationship's label, written quoted. An alias is shown as written, so it goes on one line
  with `"` as `'`; a relationship label writes `#`, `"`, `&`, and `<` as entity codes, so it
  reads back as typed.
- Dragging from an entity to another adds `FROM ||--o{ TO : ""` at the end, selected with its
  label open. A name that is not plain, or that is a statement keyword (`direction`,
  `classDef`, `class`, `style`, `accTitle`, `accDescr`), is quoted. Dragging to empty space
  adds an entity too. Add Node, or a double-click on empty space, adds an entity `E1`, `E2`,
  ... with the alias `New entity`, with a relationship to it from the one selected entity.
- The right-click menu on relationships holds Start and End (Exactly One, Zero or One, One or
  More, Zero or More) and Identifying (a solid line; unchecked, a dotted one). Each rewrites the
  relationship as symbols, so `one to many` becomes `||--o{`.
- Delete removes the selected relationships, and the selected entities with every statement
  that names them (their names are dropped from `class` and `style` lists).
- Each is one undoable drawing change (WYSIWY-13). The flowchart-only edits stay refused, with
  the reason `ER diagrams take only adding, renaming, connecting, and deleting entities and
  relationships, and setting cardinalities`.

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-gui/src/window_tests/context_menu.rs`,
`crates/sirene-core/src/er/edit.rs`.

## WYSIWY-25 Requirement diagrams

A Mermaid requirement diagram takes drawing edits through `sirene_core::requirement::edit`;
requirements, elements, and relationships are selected as the flowchart's nodes and edges are.
A node's id is its name, without quotes.

- Double-click or Rename on a requirement or element edits its name, which is rewritten in every
  statement that names it. A name that is not a plain word is quoted; one already taken, or one
  that would go in a `class` or `style` list and is not a plain word, is refused.
- A relationship is labeled by its type, so it has no label field; the right-click menu on
  relationships holds Type (Contains, Copies, Derives, Satisfies, Verifies, Refines, Traces).
- Dragging from a node to another adds `FROM - traces -> TO` at the end, selected. Dragging to
  empty space adds a requirement too. Add Node, or a double-click on empty space, adds
  `requirement "New requirement" {}` (numbered when taken), with a relationship to it from the
  one selected node.
- Delete removes the selected relationships, and the selected nodes with every statement that
  names them (their names are dropped from `class` and `style` lists).
- Each is one undoable drawing change (WYSIWY-13). The flowchart-only edits stay refused, with
  the reason `requirement diagrams take only adding, renaming, connecting, and deleting
  requirements and relationships, and setting relationship types`.

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-gui/src/window_tests/context_menu.rs`,
`crates/sirene-core/src/requirement/edit.rs`.

## WYSIWY-26 Mindmaps

A Mermaid mindmap takes drawing edits through `sirene_core::mindmap::edit`; nodes are selected
by their index in the lowered mindmap (as `Item::Node("0")`, `"1"`, ...), the root first.
Edges are not selectable.

- Clicking selects a node and its line in the source pane.
- Double-click or Rename edits a node's label: the text inside its shape, written as a quoted
  string, or for a node without a shape its text, written alone when it reads back as written
  and as `["..."]` otherwise. `#`, `<`, and `"` are written as entity codes, and line breaks as
  `<br>`. An empty label is refused.
- Add Node, a double-click on empty space, or a drag from a node to empty space adds a node
  `New idea` as the last child of the dragged node, the one selected node, or the root (or the
  root of an empty mindmap), selected with its label open. It goes after the parent's subtree,
  indented as the parent's first child is.
- Delete removes the selected nodes, each with its subtree and the `::icon` and `:::` lines
  after it.
- Each is one undoable drawing change (WYSIWY-13). The other edits stay refused, with the reason
  `mindmaps take only adding, renaming, and deleting nodes`. The right-click menu holds Add Node
  (Add Child Node with one node selected), Rename, Delete, Select All, and Fit Window.

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-core/src/mindmap/edit.rs`.

## WYSIWY-27 Timelines

A Mermaid timeline takes drawing edits through `sirene_core::timeline::edit`; time periods are
selected as nodes by their place among the periods (`Item::Node("0")`, `"1"`, ...), and events
as edges by their place among every period's events, in order.

- Clicking selects a period (its line in the source pane) or an event (its text).
- Double-click or Rename edits a period's label or an event's text, with line breaks written as
  `<br>`. Timelines have no escapes, so text that would not read back as written (empty, a `:`
  before whitespace or at the end of a line, or a period starting with a keyword) is refused.
- Add Node with one period selected, or a drag from a period to empty space, adds an event
  `New event` at the end of its events; otherwise Add Node, or a double-click on empty space,
  adds a period `New period` at the end. The new item is selected with its label open.
- Delete removes the selected periods, each with its `: EVENT` lines, and the selected events
  (a `: EVENT` line holding only that event goes whole).
- Each is one undoable drawing change (WYSIWY-13). The other edits stay refused, with the reason
  `timelines take only adding, renaming, and deleting time periods and events`. The right-click
  menu holds Add Period (Add Event with one period selected), Rename, Delete, Select All, and
  Fit Window.

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-core/src/timeline/edit.rs`.

## WYSIWY-28 Lists of items

A diagram that is a list of labeled items takes drawing edits through
`sirene_core::items::Items`, which calls the diagram's own edit module; each item is selected as
a node by its index in the lowered model (`Item::Node("0")`, `"1"`, ...) and drawn as
`Owner::Node(index)`. The lists so far:

- pie charts (`pie::edit`): slices, each its wedge, percentage, and legend row. A label is
  quoted with `"`, or `'` when it holds `"`; one with both quotes, a line break, or another
  slice's label is refused. A new slice takes the mean value (at least 1), so that it shows.
- quadrant charts (`quadrant::edit`): points, each its circle and name. A name is written as
  is, or quoted when that does not read back (e.g. it holds `: `); a line break is refused. A
  new point is `NAME: [0.5, 0.5]`.
- user journeys (`journey::edit`): tasks, by their place among every section's tasks, each its
  box, text, and actor dots. A name with a line break, `#`, `:`, or `;` is refused. A new task
  takes the score and actors of the task it follows, or a score of 3 at the end.
- gantt charts (`gantt::edit`): tasks, by their place among every section's tasks, each its bar
  or milestone, name, and `vert` line. A name with a line break, `:`, `#`, or `;` is refused.
  A new task is `NAME : 1d`, after the task before it (today's date when the chart has none).
  Deleting a task another one is `after` is refused, since that one would no longer be drawn.
- kanban boards (`kanban::edit`): every column and card, in order (a column, then its cards),
  each its box and text. Labels are written as mindmap labels are (WYSIWY-26). A new item is a
  card: after a card, first in a selected column, or last in the last column; in an empty board,
  a column. Deleting a column deletes its cards.
- packet diagrams (`packet::edit`): fields, each its boxes, labels, and bit numbers. A label is
  quoted with `"` and `\` escaped; a line break is refused. A new field takes 8 bits, written
  as the field before it is (`START-END` or `+8`). Fields written with bit numbers after an
  added or deleted field are renumbered so they still follow on.

For every list:

- Clicking selects an item and its statement in the source pane.
- Double-click or Rename edits an item's label; text that would not read back as written is
  refused.
- Add Node, a double-click on empty space, or a drag from an item to empty space adds an item
  after the dragged or one selected item, or at the end; it is selected with its label open.
- Delete removes the selected items.
- Each is one undoable drawing change (WYSIWY-13). The other edits stay refused, with the reason
  `pie charts take only adding, renaming, and deleting slices` (and so on). The right-click menu
  holds Add Slice (Add Slice After with one item selected), Rename, Delete, Select All, and Fit
  Window.

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-core/src/pie/edit.rs`,
`crates/sirene-core/src/quadrant/edit.rs`, `crates/sirene-core/src/journey/edit.rs`,
`crates/sirene-core/src/gantt/edit.rs`, `crates/sirene-core/src/kanban/edit.rs`,
`crates/sirene-core/src/packet/edit.rs`.

## WYSIWY-29 DOT graphs

A Graphviz DOT graph takes drawing edits through `sirene_core::dot::edit`; its nodes and edges
are selected as the flowchart's are. A node is named by its DOT id, an edge by its index in the
lowered graph. Each edit is checked by lowering the result, and refused when it would not read
back.

- Double-click or Rename on a node sets its `label`: the last `label` among its node
  statements is rewritten, else one is added to its last node statement, else `ID [label=...]`
  is added at the end of the graph. Labels are quoted, with `\` and `"` escaped and a line
  break written `\n`. In a record only the first field is rewritten, and a node drawn from an
  HTML table is refused.
- Double-click or Rename on an edge sets the `label` of its statement; an edge whose statement
  makes several edges (`a -> b -> c`, `a -> {b c}`) is refused.
- Dragging from a node to another adds `FROM -> TO` (`--` in a `graph`) at the end of the
  graph, selected. Add Node, or a double-click on empty space, adds `nK [label="New node"]` with
  the first free `nK`, with an edge to it from the one selected node.
- Delete removes the selected edges, and the selected nodes with their node statements and
  edges. An edge statement keeps the edges it still makes, each run of them written as its own
  statement with the statement's attributes, and a node left on no edge and named nowhere else
  as a bare statement. Removing an edge to or from a subgraph is refused.
- Each is one undoable drawing change (WYSIWY-13). The flowchart-only edits stay refused, with
  the reason `DOT graphs take only adding, renaming, connecting, and deleting nodes and edges`.

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-gui/src/window_tests/refusals.rs`,
`crates/sirene-core/src/dot/edit.rs`.

## WYSIWY-30 PlantUML use case, component, and deployment diagrams

A PlantUML use case, component, or deployment diagram (PDSC) takes drawing edits through
`sirene_core::plantuml::edit`; its elements and links are selected as the flowchart's nodes
and edges are. An element is named by its id, a link by its index in the lowered graph. Each edit
is checked by lowering the result, and refused when it would not read back with the same
elements and links, adds an error, or reads as another PlantUML kind (a lone `actor` reads as
a sequence diagram).

- Double-click or Rename on an element rewrites the name in its last declaration as
  `"text" as ID` (a short form such as `(Use)` gains its keyword), or adds `KEYWORD "text" as ID`
  before `@enduml` when it has none. A label with `"` is refused; a line break is written `\n`.
- Double-click or Rename on a link sets the text after ` : `, or removes it when empty.
- Dragging from an element to another adds `FROM --> TO` before `@enduml`, selected. Add Node,
  or a double-click on empty space, adds `usecase "New element" as nK` (`rectangle` in a
  diagram with no use cases) with the first free `nK`, with a link to it from the one selected
  element.
- Delete removes the selected links, and the selected elements with every line naming them. An
  element named only on a removed line stays, declared in its place.
- Each is one undoable drawing change (WYSIWY-13). The flowchart-only edits stay refused, with
  the reason `PlantUML diagrams take only adding, renaming, connecting, and deleting elements and
  links`. The other PlantUML kinds stay read-only (LANGS-5).

Tests: `crates/sirene-gui/src/window_tests/drawing.rs`, `crates/sirene-gui/src/window_tests/refusals.rs`,
`crates/sirene-core/src/plantuml/edit.rs`.
