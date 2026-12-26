# The editor

`sirene FILE` opens a window with the source on the left and a live drawing on the right.
Secondary below is Cmd on macOS and Ctrl elsewhere. [Keys](keys.md) lists all keys.

The menus are the menu bar on macOS and a bar at the top of each window elsewhere:

| Menu | Items |
|---|---|
| sirene | About, [Settings](settings.md) (secondary-,), Quit |
| File | New, New Diagram, Open, Open Recent, Save, Reload, export |
| Edit | undo and redo, the clipboard, find and replace, selection |
| View | which panes are shown, zoom, light or dark, full screen |
| Diagram | what changes the drawing: add, rename, delete, edges, direction and layout; and the file's other diagrams |
| Help | these docs, the list of keys, the issue tracker |

Right-click the drawing for [more](#the-right-click-menu), such as shapes and line styles.

## Source and drawing

- Mermaid, DOT, PlantUML, and TeX source is syntax highlighted, in light or dark colors.
- Every change to the source redraws the diagram. Errors and warnings are underlined in the
  source and the first one is shown in the status bar (red for an error, yellow for a warning),
  with the zoom. Click it to put the cursor there.
- The source pane completes as you type, or when asked with ctrl-space: diagram headers, keywords, the names
  the diagram defines, shapes, `classDef` names, themes, DOT attributes and values, PlantUML
  directives and settings, colors, and TeX commands in formulas. Hovering a word describes it,
  and secondary-click on a name (or Go to Definition in the right-click menu) jumps to its first
  mention. Other editors get the same through [`sirene lsp`](language-server.md).
- Secondary-e shows or hides the source pane; the divider between the panes drags.
- Secondary-f finds text in the source, and ctrl-h (cmd-shift-f on macOS) replaces it.
- Click the drawing to give it the keyboard. It shows a frame in the accent color while it has
  it; keys such as enter, backspace, the arrows, and tab go to the drawing only then.

## Editing on the drawing

Each change on the drawing is written to the source as one ordinary text edit: comments,
spacing, and statement order are kept. Secondary-z undoes the last change, typed or made on the
drawing, wherever the keyboard is.

- Select: click a node or edge; shift-click adds or removes. Escape or a click on empty space
  clears the selection. Selecting one item highlights its source.
- Rename: double-click an item, or press enter with one selected, to edit its label in place.
  `<br>` is a line break. Enter applies, escape cancels; enter on an unchanged label changes
  nothing. An empty edge label removes it.
- Add: secondary-shift-n adds a node labeled `New node`, linked from the selected node when
  there is one, and opens its label. Double-click empty space to add a node there.
- Shape bar: in a flowchart, the buttons at the top left of the drawing add a node of that
  shape, linked from the selected node when there is one.
- Connect: drag from one node to another (or to itself). Drag from a node to empty space to add
  a new node linked from it.
- Delete: backspace or delete removes the selection, with the edges that touch removed nodes.
  A chain such as `A --> B --> C` that loses its middle is split, and `class`, `style`,
  `click`, and `linkStyle` statements are updated to match.

New nodes get the first unused id of `A` to `Z`, then `n1`, `n2`, ..., and are appended at the
end of the document (or of the subgraph they were added in).

## Diagrams other than flowcharts

Flowcharts take every edit on this page. These take some of them:

| Diagram | Edits on the drawing |
|---|---|
| [Sequence](sequence.md) | add, rename, move, and delete participants and messages; set message arrows |
| [State](state.md) | add, rename, connect, and delete states and transitions; drag a state into a composite state |
| [Class](class.md) | add, rename, connect, and delete classes and relations; set relation kinds; add and remove members |
| [ER](er.md) | add, rename, connect, and delete entities and relationships; set cardinalities |
| [Requirement](requirement.md) | add, rename, connect, and delete requirements, elements, and relationships; set relationship types |
| [Mindmap](mindmap.md) | add, rename, and delete nodes |
| [Timeline](timeline.md) | add, rename, and delete time periods and events |
| [Pie](pie.md), [quadrant](quadrant.md), [journey](journey.md), [gantt](gantt.md), [kanban](kanban.md), [packet](packet.md) | add, rename, and delete slices, points, tasks, cards and columns, or fields |
| [DOT](dot.md) | add, rename, connect, and delete nodes and edges |
| [PlantUML](plantuml.md) use case, component, and deployment | add, rename, connect, and delete elements and links |

The others are edited in the source pane, with the drawing following. An edit a diagram does not
take is disabled in the menus, with the reason.

## The right-click menu

Right-click the drawing for a menu of what applies to the selection, or to what is under the
pointer:

- Nodes: Shape, Add Node Before or After, Connect To and Connect From any other node, and the
  layout hints below.
- Edges: Line (solid, thick, dotted, invisible), Arrows (at either end, both, none, or a circle
  or cross head), Reverse, Longer and Shorter, Move Earlier and Move Later.
- A subgraph: Add Node inside it, its Direction, Ungroup.
- Empty space: Add Node, the diagram's Direction, Select All, Fit Window.
- Rename and Delete, for the selection.

With several items selected, the menu applies to all of them. An item that would change nothing
is disabled with the reason after it, such as `Move Earlier (nothing before it to swap with)`;
from a key, the status bar says `Can't move earlier: ...` instead.

## Layout hints

Mermaid has no positions, so sirene changes the layout through the source:

- Direction (Diagram > Direction, or a right click) sets `flowchart TD`, `LR`, and so on, or a
  subgraph's `direction` line.
- Group (secondary-g) puts the selected nodes in a new subgraph; Ungroup removes one and keeps
  its contents. An edge to the subgraph then goes to each of its members (`A & B --> C`).
- Move To moves a node into another subgraph, or out to the top level. Dragging a node onto a
  subgraph does the same. A statement such as `A --> B` moves with the node, and B keeps a
  mention in the subgraph it was in.
- Keep Together adds an invisible `~~~` edge between two nodes, which places them next to each
  other.
- Move Earlier and Move Later (alt-up, alt-down) swap a statement with its neighbor; the layout
  follows statement order. Edge `linkStyle` numbers are updated to match.

## Styles

View > Styles Panel (secondary-i) opens a panel listing the document's classes:

- Check a class to give it to the selected nodes, uncheck to take it away.
- New Class defines a class with a light fill and a blue stroke, gives it to the selected nodes,
  and opens it for editing.
- Edit shows a class's fill, stroke, and text color pickers, the stroke width, and solid or
  dashed lines.

The panel writes `classDef` and `class` statements, so one change restyles every node with that
class.

With edges selected, an Edge section sets their line color, label color, width, and dashes. It
writes one `linkStyle N ...` per edge, replacing any other `linkStyle` that named it (except
`linkStyle default`).

## Moving around

- Scroll or drag empty space to pan; the arrow keys pan by a step, shift for further. The middle
  button pans from anywhere, over a node too.
- Secondary-scroll zooms at the pointer ([Settings](settings.md) can swap the two), and so does a
  pinch on a trackpad.
- Secondary-= and secondary-- zoom in and out of the middle, secondary-0 is 100%, secondary-9 fits
  the window, secondary-8 fits the selection.
- Tab and shift-tab step through the nodes in source order: participants, mindmap nodes,
  timeline periods, and chart items too.
- A drawing larger than the window is zoomed to fit when it is first shown.

## Files

- Secondary-n opens a new flowchart. File > New Diagram opens a small example of the type you
  choose: Mermaid, PlantUML, or DOT.
- Secondary-s saves, secondary-shift-s saves as. A save replaces the file through a temporary
  file, keeping its permissions and owner, and a symlink stays a symlink.
- The window title says `(edited)` while there are unsaved changes, and closing or quitting asks
  whether to save them.
- A file changed on disk is reloaded when there are no unsaved edits. Otherwise the status bar
  says so until the file goes back to the saved text; Reload (secondary-r) asks before
  discarding the edits, and Save asks before overwriting the newer file. Untitled documents
  have nothing to reload. A change to a file that a PlantUML diagram
  [includes](plantuml.md#including-files) is drawn at once.
- File > Open Recent lists the last 10 files.
- Files dropped on a window open as with Open.

## Markdown files

`sirene notes.md` opens a Markdown file's diagram code blocks (`mermaid`, `plantuml`, `puml`,
`dot`, or `graphviz`) one at a time. The source pane
shows the current block's code, and every edit, typed or made on the drawing, is written back
into that block; the rest of the file is not touched. Save writes the whole file.

- The status bar shows `Diagram N of M (line L)` with buttons for the previous and next block;
  secondary-shift-] and secondary-shift-[ do the same.
- In a file with no diagram blocks, the first edit adds one at the end, named for the
  language typed (`mermaid`, `plantuml`, or `dot`).
- Save As to a diagram file writes the current block on its own, and Save As of a diagram to a
  Markdown file writes it in a block named for its language.
- Export suggests `notes-N.png`, the name `sirene png notes.md` gives block N.

## Export

- File > Export as PNG (secondary-shift-e), Export as SVG, and Export as PDF write the drawing in
  the window's colors, as `sirene png`, `sirene svg`, and `sirene pdf` would.
- Secondary-shift-c copies the drawing to the clipboard as a PNG.
- The Export page of [Settings](settings.md) sets light or dark colors for all of these, whatever the
  window's, a transparent background, and the detail of PNG files.

## Appearance

View > Appearance follows the system's light or dark mode by default, or forces Light or Dark
for every window. See [Settings](settings.md).

## Fonts

The Editor and Diagram pages of [Settings](settings.md) have a searchable list of installed
families and a text size, for the source pane and for the drawing. The diagram's font also applies
to exports and copied images. An exported SVG only names the family, so its viewer needs it
installed.
