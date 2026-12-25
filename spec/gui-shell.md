# GUI Shell

The app window (`crates/sirene-gui`): one window per diagram file. Tests:
`crates/sirene-gui/src/window_tests/viewer.rs`, the files each section names, and the unit tests in
`document.rs`, `settings.rs`, and `lib.rs`.

## GUISHE-1 Launching

`sirene_gui::run(paths)` starts the app and opens one window per path, or one new document
(WYSIWY-7) when there are none. Files the platform asks the app to open (`file://` URLs, e.g. from Finder) open
in new windows; a URL naming a host other than `localhost` is ignored. A file that a window
already shows (compared after resolving links and `..`) brings that window forward instead of
opening another, however it is opened. The app quits when its last window closes.

## GUISHE-2 Viewer

A window shows its diagram drawn from the display list (`display-list.md`), with labels measured
by gpui's text system, right of the source pane (WYSIWY-1) and over a status bar. The drawing is
placed in a frame 16px in from each edge of the drawing area, and below the shape bar when it
is shown (WYSIWY-15): centered when it fits, and at the frame's top left when it does not. Fit
Window and the fit on opening (GUISHE-8) fit the frame. The window's own lines (pane and bar
borders) are in the GPUI Kit theme's border color. Scrolling pans; scrolling with the secondary
modifier zooms. Zoom is clamped to 10%-800%. The window title is the file name, or `Untitled`.
Tests: `the_bar_is_for_flowcharts` in `crates/sirene-gui/src/window_tests/shape_bar.rs`.

## GUISHE-3 Documents and reload

A document is a file's source, its lowered flowchart, and its diagnostics with 1-based line and
column. A file that cannot be read shows as an empty diagram with the read error. The file is
re-read every 500ms and on the Reload action, and the drawing updates when the contents change.

## GUISHE-4 Painting

Paths are filled and stroked with gpui paths (arcs and cubics included, dashes kept); text is
shaped with the window's default font and centered on its point. Painting scales every length by
the zoom. A primitive whose bounding box (control points, arc ellipses, half the stroke, and two
ems a character of text) lies wholly outside the drawing area is skipped.

## GUISHE-5 Actions and keys

`secondary` is Cmd on macOS and Ctrl elsewhere.

| Action | Keys | Effect |
|--------|------|--------|
| ZoomIn | secondary-= or secondary-+ | zoom by 1.25 |
| ZoomOut | secondary-- | zoom by 1/1.25 |
| ActualSize | secondary-0 | 100%, no pan |
| FitWindow | secondary-9 | zoom so the drawing fits, no pan |
| Reload | secondary-r | re-read the file, asking first when there are unsaved edits; nothing for Untitled (WYSIWY-5) |
| New | secondary-n | open a new document (WYSIWY-7) |
| Open | secondary-o | choose files; an unedited Untitled window shows the first, others open new windows |
| Save | secondary-s | save (WYSIWY-4) |
| SaveAs | secondary-shift-s | save to a chosen path (WYSIWY-4) |
| CloseWindow | secondary-w | close the window (WYSIWY-6) |
| Quit | secondary-q | quit (WYSIWY-6) |
| ToggleSource | secondary-e | show or hide the source pane (WYSIWY-1) |
| ToggleStyles | secondary-i | show or hide the styles panel (WYSIWY-17) |
| NextDiagram | secondary-shift-] (bound as ctrl-} on Linux and FreeBSD, which report the symbol shift types) | a Markdown file's next diagram block (WYSIWY-20) |
| PreviousDiagram | secondary-shift-[ (ctrl-{ on Linux and FreeBSD) | a Markdown file's previous diagram block (WYSIWY-20) |
| AddNode | secondary-shift-n | add a node (WYSIWY-11) |
| Rename | enter on the drawing | edit the selected item's label (WYSIWY-10) |
| Delete | backspace or delete on the drawing | delete the selection (WYSIWY-12) |
| Deselect | escape on the drawing | clear the selection (WYSIWY-9) |
| Undo | secondary-z on the drawing | undo a drawing change (WYSIWY-13), or text (GUISHE-12) |
| Redo | secondary-shift-z on the drawing | redo a drawing change (WYSIWY-13), or text (GUISHE-12) |
| Cut, Copy, Paste | the text field's own keys | edit the focused text (GUISHE-12) |
| ZoomToSelection | secondary-8 | fit the selection (GUISHE-8) |
| Pan | arrow keys on the drawing, shift for further | move the drawing (GUISHE-8) |
| SelectAll | secondary-a on the drawing | select every node and edge (GUISHE-8), or text (GUISHE-12) |
| SelectNext, SelectPrevious | tab, shift-tab on the drawing | select the next or previous node (GUISHE-8) |
| ExportPng | secondary-shift-e | export as PNG (GUISHE-9) |
| ExportSvg | (menu) | export as SVG (GUISHE-9) |
| CopyImage | secondary-shift-c | copy the drawing as an image (GUISHE-9) |
| AppearanceSystem, AppearanceLight, AppearanceDark | (menu) | set the Appearance (GUISHE-6) |
| OpenRecent, ClearRecent | (menu) | open a recent file, or forget them (GUISHE-10) |
| AddNodeBefore | (menu) | add a node with an edge to the selected node (WYSIWY-14) |
| AddShape | (shape bar) | add a node of a shape, linked from the selected node (WYSIWY-15) |
| Group | secondary-g on the drawing | put the selected nodes in a new subgraph (WYSIWY-16) |
| KeepTogether | (menu) | add an invisible edge between the two selected nodes (WYSIWY-16) |
| MoveEarlier, MoveLater | alt-up, alt-down on the drawing | swap the selected item's statement with its neighbor (WYSIWY-16) |
| SetDirection, Ungroup, MoveTo | (right-click menu) | set a direction, remove a subgraph, move nodes in or out of subgraphs (WYSIWY-16) |
| ReverseEdge, LongerEdge, ShorterEdge | (menu) | reverse, lengthen, or shorten the selected edges (WYSIWY-14) |
| SetShape, SetStroke, SetArrows | (right-click menu) | set the selected nodes' shape or edges' line (WYSIWY-14) |
| ConnectTo, ConnectFrom | (right-click menu) | add edges to or from a node (WYSIWY-14) |
| About | (menu) | show the version, license, and home page (GUISHE-15) |
| OpenDocs, OpenKeys, ReportIssue | (menu) | open the docs, the keys page, or the issue tracker (GUISHE-15) |
| Hide, HideOthers, ShowAll | cmd-h, cmd-alt-h, (menu) | hide sirene, hide the other apps, show them (macOS only) |

The same actions are in the app menus (sirene, File, Edit, View, Help; GUISHE-12). The window is built on GPUI Kit
(`gpui-kit`: gpui-pre, gpui-base, gpui-component), whose light or dark theme follows GUISHE-6.

## GUISHE-6 Appearance

With the Appearance setting at Follow System (the default), the window draws with `Theme::DARK`
when the system appearance is dark and `Theme::LIGHT` otherwise, and redraws when the appearance
changes. View > Appearance > Light or Dark draws every window, open or new, with that theme
whatever the system's appearance (GUISHE-10).

## GUISHE-7 Status bar

The status bar shows the first of: the outcome of the last export or copy until the document next
changes (GUISHE-9), a save error (WYSIWY-4), a change on disk under unsaved edits
(WYSIWY-5), the read error, the first error (else first warning) as `LINE:COL: SEVERITY: MESSAGE`
with `(+N more)` when there are others, or the window title (WYSIWY-3); and the zoom as a
percentage. The bar is 32px high, with or without the diagram switcher (WYSIWY-20), and a
message too long for it ends in an ellipsis. A diagnostic is in the GPUI Kit theme's danger
color for an error and its warning color for a warning; clicking it shows the source pane if
hidden and puts its cursor at the diagnostic's start. In the source pane, a diagnostic with an
empty range underlines the character after it, or before it at the end of a line. Tests:
`the_status_bar_shows_its_problem` in `crates/sirene-gui/src/window_tests/viewer.rs`, and
`empty_ranges_underline_a_character` in `viewer.rs`.

## GUISHE-8 Navigation

The first time a document is drawn in a window (on opening, or shown in a blank window), a
drawing larger than the drawing area is zoomed to fit it; smaller drawings stay at 100%.
ZoomToSelection zooms (up to 200%, and no lower than 10%) so the selection's bounds fit the
frame (GUISHE-2) with a 24px margin, centered in it; it does nothing with no selection. The arrow keys pan
by 40px, with shift by 200px, showing more of the drawing on the side the arrow points to.
SelectAll selects every node, then every edge. SelectNext and SelectPrevious select the node
after or before the last selected node in source order, wrapping around (the first or last node
when no node is selected), and pan to center it when any of it is outside the drawing area.
On sequence diagrams, mindmaps, timelines, and lists of items the nodes and edges are their own
items: participants and messages, mindmap nodes, periods and events, list items (WYSIWY-21,
WYSIWY-26..28).
While a label is being edited these keys go to its field. Tests:
`crates/sirene-gui/src/window_tests/navigation.rs`.

## GUISHE-9 Export and copy

ExportPng and ExportSvg ask for a path (in the document's directory; for Untitled, the working
directory, or the home directory when that is the filesystem root, as for an app started from
Finder; named after the document with `.png` or `.svg`, else `diagram`) and write the drawing
there in the window's theme: PNG as `sirene png` writes it at fine quality (DISPLA-12), SVG as
`sirene svg` does. A path that is the document's own file is refused (`cannot export to PATH:
it is the diagram's own file`) and left as it was. CopyImage puts the drawing on the clipboard as a PNG at normal quality.
The status bar shows `exported PATH`, `copied the drawing as an image`, or the error (`cannot
write PATH: REASON`) until the document next changes; a cancelled dialog changes nothing. For a
PNG with characters no font has, `; no installed font has U+XXXX, ...` follows (up to 8). Tests:
`crates/sirene-gui/src/window_tests/export.rs`.

## GUISHE-10 Settings and recent files

`sirene_gui::run` keeps settings in `settings` under `SIRENE_CONFIG_DIR`, else the platform's
configuration directory (`~/Library/Application Support/sirene` on macOS, `%APPDATA%\sirene` on
Windows, `$XDG_CONFIG_HOME/sirene` or `~/.config/sirene` elsewhere), as `key = value` lines:
`appearance` (`system`, `light`, `dark`), `editor_font`, `editor_font_size`, `diagram_font`,
`diagram_font_size` (GUISHE-14), `window` (`WxH`), `source` (`shown`, `hidden`),
`source_width`, and up to 10 `recent` paths, most recent first. A missing or unreadable file gives
the defaults; unknown keys and bad values are skipped; a file that cannot be written is skipped.
A save writes to a unique temporary file beside it and renames it over the file, so a crash never
leaves it half written and simultaneous saves do not share a temporary file. A symlinked settings
file stays a symlink: its target is written, keeping its permissions; a dangling symlink is not
replaced.
The Appearance, the fonts, Clear Recent, and showing or hiding the source pane are saved at once; the window
size and pane width when a window closes and on Quit. Without `run` (as in tests), settings are
kept in memory only.

Opening a file (from the command line, Open, Open Recent, or the platform), showing one in a blank
window, and Save As put its resolved path first in File > Open Recent, once. Open Recent opens the
file as Open does; Clear Recent empties the list. Tests: `crates/sirene-gui/src/window_tests/settings.rs` and
the unit tests in `settings.rs`.

## GUISHE-11 Window layout

New windows open at the last window size (1200x760 at first), shrunk to fit the usable area of
the active window's display (else the primary display's), and with the source pane shown or
hidden as it last was. The first window is centered; later ones open 28px right of and below the
active window, or centered when that would leave its display. Tests: `new_windows_cascade` in
`crates/sirene-gui/src/window_tests/shell.rs`. The divider between the source pane and the drawing can be dragged; the
pane is 480px wide at first, at least 160px, keeps its width when the window is resized, and new
windows use the width it was last dragged to, narrowed (to no less than 160px) when that would
leave the drawing under 240px; the remembered width is kept for wider windows. Tests:
`windows_remember_their_layout` and `remembered_sizes_fit_the_screen` in
`crates/sirene-gui/src/window_tests/settings.rs`.

Windows open one after another, and a file asked for again while its window is still opening
gets no second one. Test: `a_file_asked_for_while_it_opens_has_one_window` in
`crates/sirene-gui/src/window_tests/viewer.rs`.

## GUISHE-12 Menus, text editing, and focus

On macOS the menus are the system menu bar. Elsewhere, where gpui shows no menu bar, each window
draws the same menus (GPUI Kit's `AppMenuBar`) in a 30px bar above the panes, rebuilt when
File > Open Recent changes; a menu item acts on whatever had the keyboard before the menu opened.

Edit > Undo, Redo, and Select All act on the drawing while it has the keyboard (WYSIWY-13,
GUISHE-8). While the source pane or a label field has it, they act on that text, as the field's
own keys do, and leave the drawing's selection alone. Edit > Cut, Copy, and Paste act on the
focused text and do nothing elsewhere.

While the drawing has the keyboard (after clicking it, or hiding the source pane), a 2px frame
in the theme's accent color is drawn just inside it; the keys marked "on the drawing" in
GUISHE-5 go to it only then. Tests: `crates/sirene-gui/src/window_tests/shell.rs`.

## GUISHE-13 Syntax highlighting

The source pane colors keywords, comments, directives and frontmatter, strings, numbers, arrows,
punctuation, names, and style lists, in the light or dark colors of the window. The spans come
from `sirene_core::highlight`: the tokens of the Mermaid and DOT syntax trees, and a line scan for
PlantUML statements and TeX. Link and label text is plain. The language is the document's
(DOT-5): a Markdown block's, a file extension's, or detected. Tests:
`crates/sirene-core/tests/highlight.rs` and the unit test in `crates/sirene-gui/src/highlight.rs`.

## GUISHE-14 Fonts

View > Show or Hide Fonts toggles a panel beside the drawing with a searchable list of the
installed families, headed by `Default`, and a text size for the source pane and for the diagram.
`-` and `+` step a size by 1px within 6 to 72, and Reset restores the default. The diagram's font
and size apply to the drawing, its exports, and CopyImage (DISPLA-13), and leave the shape bar's
icons alone. A saved family that is not installed makes export and copy errors. Changes apply to
every window and are saved at once. Tests: `crates/sirene-gui/src/window_tests/fonts.rs`.

## GUISHE-15 About and Help

The sirene menu starts with About sirene, which shows a dialog over the window titled
`sirene VERSION`, with short lines (the dialog does not wrap on Linux) saying what it is, the
license, and the repository URL, and an OK button. On macOS it then has Hide sirene, Hide Others, and Show All. The Help menu opens in the
browser: sirene Documentation (`https://jaemk.github.io/sirene/`), Keys (its
`guide/keys.html`), and Report an Issue (`https://github.com/jaemk/sirene/issues`). Tests:
`about_and_help` in `crates/sirene-gui/src/window_tests/shell.rs`.
