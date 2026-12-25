# Keys

Secondary is Cmd on macOS and Ctrl elsewhere. Keys marked "drawing" act only while the drawing
has the keyboard (click it first). While the source pane or a label field has it, Select All acts
on that text, and in a label field Undo and Redo do too.

## Files and windows

| Keys | Action |
|---|---|
| secondary-n | New document |
| secondary-o | Open |
| secondary-s | Save |
| secondary-shift-s | Save As |
| secondary-r | Reload from disk |
| secondary-shift-e | Export as PNG |
| secondary-shift-c | Copy the drawing as an image |
| secondary-w | Close the window |
| secondary-q | Quit |
| secondary-, | Settings |
| cmd-h, cmd-alt-h, cmd-m | Hide sirene, hide the other apps, minimize the window (macOS) |
| secondary-e | Show or hide the source pane |
| secondary-i | Show or hide the styles panel |
| f11 (ctrl-cmd-f on macOS) | Full screen |
| secondary-shift-] | Next diagram block of a Markdown file |
| secondary-shift-[ | Previous diagram block of a Markdown file |

## Editing

| Keys | Action |
|---|---|
| secondary-shift-n | Add a node, linked from the selected node |
| enter (drawing) | Edit the selected item's label |
| backspace, delete (drawing) | Delete the selection |
| escape (drawing) | Clear the selection |
| secondary-z | Undo the last change, typed or made on the drawing |
| secondary-shift-z | Redo; also ctrl-y except on macOS |
| secondary-a | Select every node and edge (drawing), or all text |
| tab, shift-tab (drawing) | Select the next or previous node |
| secondary-g (drawing) | Group the selected nodes in a subgraph |
| alt-up, alt-down (drawing) | Move the selected statement earlier or later |
| secondary-f | Find in the source |
| ctrl-h (cmd-shift-f on macOS) | Find and replace in the source |
| ctrl-space (source pane) | Show completions; they also show as you type |
| secondary-click (source pane) | Go to the first mention of the name clicked |

## View

| Keys | Action |
|---|---|
| secondary-= or secondary-+ | Zoom in |
| secondary-- | Zoom out |
| secondary-0 | Actual size |
| secondary-9 | Fit the window |
| secondary-8 | Fit the selection |
| arrows (drawing) | Pan; shift for further |
| secondary-scroll | Zoom, or pan when scrolling zooms ([Settings](settings.md)) |

## Mouse

| Gesture | Action |
|---|---|
| click | Select a node or edge, or clear the selection on empty space |
| shift-click | Add to or remove from the selection |
| double-click | Edit a label; on empty space, add a node |
| right-click | The menu for the item under the pointer or the selection |
| drag from a node to a node | Connect them |
| drag from a node to empty space | Add a node linked from it |
| drag a node onto a subgraph | Move it into the subgraph |
| drag empty space, or scroll | Pan |
| drag with the middle button | Pan, from anywhere |
| secondary-scroll, or pinch | Zoom at the pointer |
| drop files on the window | Open them |
