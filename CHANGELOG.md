# Changelog

All notable changes to `sirene` are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to
follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.16.0] - 2026-12-30

### Added

- `sirene-core`: the `flowchart::Arrow` variants `HollowCircle`, `CirclePlus`, `Square`, `HollowSquare`, `Tee`, `Inverted`, and `HollowInverted`.

### Changed

- `-o` with an image's name (`-o out.png`) is a usage error for a directory or a Markdown file, whose diagrams are written into a directory. It made a directory of that name.
- A flowchart node's `icon` and `img` (`A@{ icon: ... }`), which are not drawn, are a warning. They were ignored.

### Fixed

- The ends of edges are drawn as the languages have them: DOT's `odot`, `box`, `obox`, `tee`, and `inv`, a hollow circle for the lollipop `()` of Mermaid and PlantUML, and a circle with a plus for PlantUML's `+--` and a requirement diagram's `contains`. `box` and `tee` were two bars, `inv` was an arrow, and the others were filled circles. PlantUML's `#--` is a hollow square, and was a warning.
- Several edges from a node or a subgraph to itself (`s --> s: tick`, `s --> s: tock`) are drawn one after another, each with its label, and the box grows for them. They were drawn on top of each other, with only the last label.
- A node with several edges on one side is wide enough for their arrowheads, which overlapped on a small box. Circles, dots, and figures keep their size. An end is no longer moved onto the line of a near-aligned node when that puts its arrowhead over the one beside it.
- The labels of a frame in a sequence diagram's image are where the language has them: both the `alt` and the `else` label centered in Mermaid, and both at the left in PlantUML and ZenUML. The first was at the left and the others centered in all three.
- A group in a block diagram is as wide as its title, which was cut off in text output and reached past the group in an image.
- An edge into a group of a block or an architecture diagram no longer strikes through the group's title, and services narrower than the title of their architecture group are centered in it.
- The labels at the ends of an edge from a node to itself, such as the multiplicities of `Node "1" --> "0..1" Node : next`, are inside the loop, which is large enough for them. They were drawn over the loop and its label, and cut off in text output.

## [0.15.0] - 2026-12-29

### Added

- `sirene-core`: `markdown::Part::code`, `lang`, `position`, and `lower`, for a program that treats a Markdown file's diagrams and formulas alike.
- `sirene-core`: `diagram::Included`, the type of `Lowered::files`, which had no public name; `ide::SymbolKind::name`; and `Hash` on the small enums that lacked it, such as `Kind`, `Lang`, and `Severity`.
- PlantUML notes have a `#color`, `<<stereotype>>`s with their own settings, `$tag`s, and their text in `{` and `}`, in any order and in every kind of diagram that has notes. Most were errors, or became part of the text.
- More of PlantUML's sequence diagrams: `note top` and `note bottom` of a message, `line:` and `text:` colors on participants and notes, `also`, `par2`, `partition`, `end loop` and the like, `footbox on|off`, and `ignore newpage`. Each was an error or a warning.
- PlantUML `state A begin` ... `end state` and `frame A {` in state diagrams, `archimate` elements and the colors of ArchiMate's layers, and an alias after a stereotype (`component "Long name" <<s>> as Id`). Each was an error.
- More of PlantUML's timing diagrams: a `#color` for all the states of a signal, `line:` colors on highlights, `-->`, and `from LOW to HIGH` for an analog signal. Each was an error, or left out.

### Changed

- Breaking: `sirene-core`'s `Lowered::png` and `Lowered::png_with_font` take `&scene::png::Options` in place of a quality and a scale, and `scene::png::write` and `write_with_font` take the options by reference. `Options` is not `Copy`, and its `scale` is an `Option`: without one, the quality's own scale is shrunk for a drawing too large for one image, which only the `Lowered` methods did.
- Breaking: `sirene-core`'s `scene::svg::write_with_font`, which takes a family's name, is `write_in_family`, as on `Lowered`.
- Breaking: `sirene-core`'s `Lang::of_info` reads a whole info string (`mermaid title=x`, `{.dot #fig}`) in any case, and `markdown::info_lang`, which did, is gone.
- Breaking: `sirene-core`'s `flowchart::edit::direction_text(d)` is `Direction::text`.
- Breaking: `sirene-core`'s `markdown::Part`, `MathKind`, and `MathBlock` are `#[non_exhaustive]`, and `MathBlock::range` is a method, as on `Block` and `Part`.
- Breaking: `flowchart::Parse::other_diagram` and `scene::png`'s font constants are gone from `sirene-core`, and `ascii::render`, `flowchart::Parse::debug_tree`, `flowchart::Compass::parts`, `markdown::Block::strips`, `scene::TextMetrics::monotonic_prefixes`, and the `unread` fields of `theme::ThemeConfig` are no longer part of its documented API.
- The JavaScript library's `render` throws for a `page` that is not a whole number from 0, as it does for a wrong `fontSize`. `-1` was page 4294967295, and `1.5` page 1.
- A warning about a whole file has its severity in the CLI's output, as the documentation says: `notes.md: warning: no diagram blocks`. It was `notes.md: no diagram blocks`.
- Update `zbus` (via gpui, used by the editor on Linux) to 5.19.2 and 6.10.0 for RUSTSEC-2026-0724 and RUSTSEC-2026-0740.

### Fixed

- `sirene-core`: `Lowered::kind` of a source that could not be read (a Visio package given as text, bytes that are not UTF-8) is its language's. It was always a flowchart.
- The JavaScript library's `render` always returns `pages`; it was left out after a crash, and optional in the TypeScript types.
- PlantUML names spelled like keywords are read as names in more places: `Entity : id`, `Entity::id --> B`, `Entity o-- B`, and `Entity ==> B` in class diagrams, `State --> B`, `Note --> B`, and `Note : text` in state diagrams, `Note -> B` in sequence diagrams, and `Clock is On` in timing diagrams. They were errors.
- A PlantUML diagram whose only hint at its kind is a name and its text (`A --> B`, then `A : text`) is a class diagram, or a state one with a `[*]`, `Stop : text` included. It was read as a sequence or an activity diagram, with errors.
- PlantUML `backward :text;` works in a `while` loop as in a `repeat`, takes the labels of its arrows (`(in) backward :text; (out)`), and a note after it is its own. `backward` without an action is an error.
- PlantUML activity diagrams take a `;` after any statement (`stop;`, `endif;`), the other spellings of the words that close a block (`endfork`, `forkagain`, `while end`), and tests and labels that run over lines. They were errors.
- In PlantUML activity diagrams, the label of `end fork {and}` is drawn, as are those of `if (c) equals (yes) then` and of an arrow after `repeat while (c)`, which were dropped, and `else (-[#red]->no)` styles its edge. Text after a statement that is not part of it, such as `if (c) thne (yes)`, is an error. It was ignored.
- In PlantUML activity diagrams, an arrow's text after a loop's label (`endwhile (done)`, then `-> next;`) or after the arrow that ended a branch is drawn below it. It replaced the other text.
- Text that no part of a PlantUML statement takes is reported rather than ignored: after the end of a link (`A --> B nope : x`), a note's place, a stereotype that is not closed, a color or a scale in a Gantt chart, an `autonumber` format, and in the statements of a timing diagram. So are the parts that are read and not drawn, such as the `[[url]]` of a note, and unknown colors in timing and network diagrams.
- `<<stereotype>>` after the end of a PlantUML link (`A --> B <<s>> : x`) is not part of the name of `B`.
- The text around a call of a PlantUML procedure (`$box("A") {`) or a C4 macro (`Node(a, "A") #pink`) joins the lines of the call. The text after it was dropped, and a call in the middle of a line was drawn as text.
- An arrow or a `#` in the quotes, note, or caption of a PlantUML timing diagram's statement (`A is x : a -> b`) is text.
- A word of a Mermaid Gantt chart's `excludes` or `includes` that names no day (`Weekend`) is a warning. It was ignored.
- Text between the cells of a table in a DOT HTML label is drawn, as is the rest of the table, with a warning. It was dropped.
- `|a|` after `|a| Title` in a PlantUML activity diagram goes back to that swimlane. It started another one.
- A `->` in the name or the link of a PlantUML Gantt task (`[A -> B] lasts 3 days`) is text. It was read as an arrow between tasks, an error.
- PlantUML class diagrams with thousands of association classes (`(A, B) .. C`) are read in time linear in their length.
- Megabytes of text in a PlantUML diagram's labels and messages take as long as in a Mermaid one. They took about 20 times as long.
- The `autonumber` number of a message that destroys its sender is beside the cross. The cross was drawn over it.
- A quoted value in a Mermaid sankey row (`A,B,"10"`) is read.

## [0.14.0] - 2026-12-26

### Added

- A Settings window (sirene > Settings..., secondary-,) that edits the settings file: the appearance, fonts, and text sizes, and the new settings below. It shows the file's path and the lines it cannot use, and opens the file in a text editor.
- Settings for the source pane (`line_numbers`, `wrap`, `tab_size`, `completion`), for scrolling to zoom (`scroll`), and for the colors of exports and copied images (`export_theme`) and the quality of exported PNGs (`png_quality`).
- The settings file can have comments, and an edit to it is applied to open windows.
- A Diagram menu with the items that change the drawing, which were in Edit, and the diagram's direction, which only the right-click menu had.
- File > New Diagram opens a small example of the Mermaid, PlantUML, or DOT type chosen, and Save As offers a new document's name with its language's extension (`diagram.puml`, `diagram.dot`); it was always `diagram.mmd`.
- Find (secondary-f) and Find and Replace (ctrl-h, cmd-shift-f on macOS) in the Edit menu. They worked only in the source pane, and nothing named them.
- Full screen (View > Full Screen, f11, ctrl-cmd-f on macOS), and a Window menu on macOS.
- Files dropped on a window open.
- The middle mouse button pans the drawing from anywhere, and a pinch on a trackpad zooms it.
- `--background COLOR` for `sirene svg` and `sirene png`: what to draw on instead of the theme's or the diagram's background, such as `transparent`. The `export_background` setting (`transparent`) does the same for exports and copied images, and the `background` option for the web module.
- `sirene pdf`, and File > Export as PDF... in the editor: a one-page PDF the size of the drawing, with embedded fonts, text that can be selected and searched, and links that work.
- `sirene-core`: `Lowered::pdf`, `Lowered::pdf_with_font`, and `scene::pdf`, with the new `pdf` feature.
- More links in SVG and PDF output, which were read and left out, or were a warning: `URL`, `href`, and an edge's `labelURL` and the like in DOT, with `tooltip` and `target`; `[[url{tooltip}]]` and `url of A is [[url]]` in PlantUML, and `links to [[url]]` in its Gantt charts; `$link` in C4 diagrams; `link` and `links` in Mermaid sequence diagrams; and the tickets of a kanban board with a `ticketBaseUrl`.
- PlantUML settings for the elements with a stereotype (`skinparam rectangle<<external>> { ... }`, `skinparam componentBackgroundColor<<external>> red`, and `.external { ... }` in a `<style>` block), `hide stereotype`, `RoundCorner` for the whole diagram, and `defaultFontSize`. Each was a warning.
- `!include` of local PlantUML files, with `!include_many`, `!include_once`, `!includesub`, and `FILE!ID`, from the command line, the editor, Markdown files, and `sirene lsp`; each was an error. `--watch` and the editor draw again when an included file changes. `sirene svg DIR` and `check DIR` pass over `.iuml` files with no `@start` line, which are made to be included.
- `sirene-core`: `diagram::lower_in`, `plantuml::parse_in`, and `ide::markdown::diagnostics_in`, which read the files a diagram includes from a directory, and `Lowered::files`.
- PlantUML class, use case, component, and deployment diagrams read `hide`, `show`, `remove`, and `restore` with a name, a `*` pattern, a `$tag`, a `<<stereotype>>`, or `@unlinked`, and class diagrams hide the members of one class, keyword, stereotype, or visibility (`hide interface fields`, `hide private members`). Each was a warning.
- Notes on the packages of PlantUML class diagrams (`note top of Billing : text`), which were left out with a warning.
- PlantUML's `!theme NAME`, with the colors of 42 of the themes it comes with, such as `cerulean`, `plain`, and `vibrant`. It was a warning. Completion lists the names.
- In PlantUML sequence diagrams, `skinparam` colors for notes and for each kind of participant (`noteBackgroundColor`, `databaseBorderColor`). They were a warning.
- `~` before a style marker in PlantUML text makes it text, as in `~**not bold**`; it was drawn.
- Underline (`__a__`, `~~a~~`), strikethrough, `<size:20>`, and `<back:yellow>` in PlantUML labels, messages, notes, class members, and titles, and the text of a link is underlined. They were drawn only in headers, footers, captions, and legends.
- DOT: `<B>`, `<I>`, `<U>`, `<S>`, and `<FONT>` (`COLOR`, `POINT-SIZE`) in HTML labels and table cells, `peripheries` of 2 and more around every shape (with `doubleoctagon` and `tripleoctagon`), and a node's `xlabel`. Each was a warning.
- `sirene-core`: `click` and `tooltip` on `flowchart::Edge`, `flowchart::Subgraph`, `sequence::Participant`, and `sequence::Message`, and `scene::Link::first_run`.
- `sirene-core`: `border` and `text_color` on `sequence::Participant` and `sequence::Note`, and `flowchart::Node::peripheries` and `flowchart::Note::bare`.
- `sirene-core`: `scene::Theme::page` and `Theme::with_page`, a page color that may be translucent.
- Redo with ctrl-y on the drawing and ctrl-shift-z in the source pane, on Linux and Windows. Each had only the other one.

### Changed

- Saving a setting changes only its line in the settings file. The whole file was rewritten, which dropped comments and unknown keys.
- The window size, the source pane's width, and the recent files are in a `state` file (`~/.local/state/sirene/state` on Linux, beside `settings` elsewhere). They move there from `settings` by themselves.
- The Settings window replaces the fonts panel (View > Show or Hide Fonts).
- Scrolling to zoom keeps what is under the pointer in place, and the zoom keys what is in the middle of the drawing. Both moved it toward the drawing's own center.
- The View menu checks the panes shown and the appearance chosen, and items that cannot do anything, such as Next Diagram in a file with one diagram, are disabled.

### Fixed

- PlantUML settings that only change the look (fonts, padding, `shadowing`, `linetype`, `nodesep`, `dpi`, `handwritten`, `scale`, `skin rose`, and the like) are ignored without a warning, as DOT's are.
- `header` and `footer` with text that starts with a word such as `top` are one line of text in PlantUML, not the start of a block.
- A PlantUML title, header, footer, or caption with a `--` or an arrow in its text no longer decides the kind of the diagram: `title Plan -- draft` over component elements was read as a class diagram.
- `skinparam participantFontColor` in PlantUML sequence diagrams colors the names of participants; it colored all text, so messages could be white on white. The settings of `participant` and `actor` are each for their own kind.
- The settings of `class` in PlantUML class diagrams (`classBackgroundColor`) are for interfaces, enums, and the like too, as in PlantUML.
- The name of a PlantUML actor filled with a dark color is dark on a light page; it had a color that reads on the fill, though it is under the figure.
- `sirene-core` builds on Rust 1.92 again, the minimum it names; 0.13.0 needs a newer one.
- Text output draws the whole label of an edge's end (`headlabel`, `A "1..*" --> B`) where it is the rightmost text; it was cut off.
- A new document opened with secondary-n is placed below and right of the window it was opened from; it could be over another window, or centered.
- Several running sirenes keep each other's recent files; the last one to save replaced the others'.
- Undo and Redo step through typed changes and changes made on the drawing in the order they were made, from either pane. On the drawing, Undo did nothing after typing in the source, and in the source it brought back a change undone on the drawing.
- Rename, Delete, Deselect, Pan, and Select Next and Previous Node in the menus act on the drawing while the source pane has the keyboard; they did nothing.
- The last items of the Edit menu, Select All to Deselect, were below its edge with nothing to show it.
- A diagram with a transparent background (`background: transparent` in Mermaid, `skinparam backgroundColor transparent`, DOT's `bgcolor=transparent`) keeps its theme's colors. They were mixed with black, so some lines were too dark and some text too light to read.
- The Edit menu shows the usual keys for Copy and Paste, not ctrl-insert and shift-insert, and those of Undo, Redo, and Select All from the source pane too.

## [0.13.0] - 2026-12-25

### Added

- PlantUML sequence `box` groups nest: a `box` inside another is drawn inside it (`sequence::Group::parent`); it was a warning, and its participants stayed in the outer one.
- PlantUML `<<junction>>` states are drawn as a filled circle; they were plain states with a warning.
- C4-PlantUML diagrams are drawn: `!include <C4/C4_Container>`, and the context, component, deployment, and dynamic files, by name or by URL. The macros are built in, so nothing is downloaded. The include was an error.
- More of PlantUML's sequence diagrams: `autonumber` formats (`"<b>[000]"`) and parts (`1.1.1`, with `autonumber inc A`), `%autonumber%`, `hide unlinked`, `participant A [` ... `]` labels, `"Long name" as L` at a message's end, and `/ note`. Links (`[[url]]`) after a participant, message, or note, slanted arrows (`->(10)`), and `{anchor}` marks are read and not drawn. Most were errors.
- Stereotypes in PlantUML activity diagrams: `:text; <<#pink>>` fills an action (also with `line:` and `text:` colors, and a `<<##[dashed]blue>>` border), and `<<procedure>>`, `<<input>>`, `<<output>>`, and the others set its shape; both were ignored. The colors are read after `start`, `stop`, `if`, `while`, `repeat`, `switch`, and `fork`, where they were an error, and after a state, where they were a warning. `- text` lists of actions, and a `[[url]]` after an action.
- PlantUML activity arrow texts over several lines, `()` and `<>` in class diagrams, `<font color=red>`, and `%page%` and `%lastpage%` in headers and footers (both 1).
- PlantUML Gantt dates with a month's name (`the 20th of september 2026`), lengths such as `1 week and 4 days`, and styled links (`[A] -[#red]-> [B]`), whose style is dropped.
- PlantUML table cells and rows have colors: `|<#pink> a | b |` and `<#pink>|a|b|`. The color was drawn as text.
- Mermaid links are links in SVG output, with their tooltip and target: `click` in flowcharts, class, state, and Gantt diagrams, and `link` in class diagrams. Only relative, `http`, `https`, `mailto`, and `tel` URLs are written; any other is a warning. In state and Gantt diagrams `click` was a warning.
- `sirene-core`: `scene::Scene::links`, `scene::Link`, and `gantt::Task::link`.
- PlantUML inline styles in class, state, use case, component, and deployment diagrams: `#fill;line:color;line.dashed;text:color` after an element, frame, note, or link, and `##[dashed]color` borders. Only the fill was read; on states and links the rest became part of the text or the name.
- PlantUML `title` in JSON, YAML, EBNF, regular expression, file tree, Salt, board, and wire documents; `header`, `legend`, and the like in the last three. In JSON, YAML, and wire a `title` was an error, in Salt and boards part of the drawing, and in the others left out.
- SVG output has a Mermaid diagram's `accTitle` and `accDescr` as its `title` and `desc`, and the web module's `renderAll` uses `accTitle` as the image's `alt`. They were read and dropped. `Lowered` and `Scene` have them as `accessible`.
- `classDef`, `style`, and `linkStyle` draw `font-weight` and `font-style`, and `rx` and `ry` round the corners of rectangles and subgraphs.
- DOT `peripheries` (`2` for a double circle, `0` for no border), an edge's `xlabel`, and `cluster=true` on a subgraph.

### Changed

- Graph layouts (flowcharts, state, class, ER, use case, component, and DOT diagrams) are tidier: long edges run straight instead of stepping at each rank, edges cross and overlap less, and gaps leave room for arrowheads, so a label does not cover an edge's turn or an ER marker.
- Sideways edges (PlantUML `A -> B` and `A -right-> B` in class, state, use case, component, deployment, and C4 diagrams, and DOT edges in a rank) run from left to right, so `A -left-> B` puts B on the left of A, and they are straight with their label on the line. The label was above the nodes, on a line that went up to it and down again, and either end could be on the left.
- `sirene check DIR` also checks the diagram blocks of the Markdown files under DIR. Directory scans skip `node_modules`.
- `sirene check` and `sirene lsp` pass over Markdown blocks that only include a file (mdBook's `{{#include flow.mmd}}`, and those of Hugo, Jekyll, and Material for MkDocs); they were errors. `sirene-core` has `markdown::Block::is_include`.
- A Mermaid Gantt task that starts with `until ID` says that `until` can only be an end; it was reported as an unreadable date.
- The minimum Rust version of `sirene` and `sirene-gui` is 1.100, which GPUI Kit 1.1 needs. `sirene-core` stays at 1.92.
- The window is built on GPUI Kit 1.1, and PNGs on `resvg` 0.49.
- A Mermaid class link without a target has the target `_blank`, as in Mermaid, and `click A "url"` is a link; it was a callback.
- `sirene render a.mmd`, or any other unknown word before files, is an error; it opened a new file named `render`. `sirene FILE` in a build without the GUI names the commands that draw.
- The percentage of a pie slice too thin to hold it is drawn outside the circle, so the percentages of small slices no longer cover each other.
- DOT clusters with `style=rounded` have round corners; they were square, with a warning.
- The name of a quadrant chart point keeps off the lines between quadrants where another side of the point has room, and an architecture diagram has no blank space under a row of a tall group and a labeled service.
- DOT attributes that set fonts, sizes, spacing, or tune Graphviz's layout (`fontname`, `splines`, `nodesep`, `width`, `weight`, ...) are ignored without a warning, as links and tooltips are; other tools write them into every file. Unknown attributes and those whose content is lost are still warnings.
- The relations of a C4 diagram place its elements, as in a flowchart, and go around the boxes; they were straight lines over rows of elements. `UpdateLayoutConfig()` gives Mermaid's rows back.

### Fixed

- Deactivating a PlantUML participant that is not active is a warning, not an error. `json` objects in PlantUML state, use case, component, and deployment diagrams, and `note` blocks in Gantt charts, are skipped with one warning; each of their lines was an error.
- PlantUML text over a `<back:yellow>` is black or white, whichever reads on it; in the dark theme it was light on light.
- The text of a PlantUML `person` no longer touches its head.
- Names in a PlantUML document with both preprocessor lines and a `header`, `footer`, `caption`, or `legend` could crash the language server and the editor on rename, hover, and the outline, and in one with preprocessor lines a click on a link of the drawing selected the wrong line.
- A PlantUML link in text (`see [[https://example.com the docs]]`) shows its text, or its URL when it has none. The brackets and URL were drawn.
- The URL of a PlantUML link between classes or states (`A --> B [[https://example.com]] : uses`) is left out, as are a member's `[[[url]]]` and `url of A is [[url]]`. They were drawn as part of a name or a member, or were an error.
- Titles and labels with several lines are drawn on several lines, each centered: the title of every kind, titles of subgraphs, clusters, packages, and composite states, and in PlantUML (`\n`) `box` titles, frame labels, `==` separators, delays, class members, map cells, Gantt names, and timing states. In Mermaid sequence diagrams `<br>` breaks the lines of `box` titles, block labels, and `else`. Their lines were joined by a space, or the `\n` or `<br>` was drawn.
- A frontmatter `title` over several lines, or in a `|` or `>` block, is read whole.
- A sequence diagram narrower than its title is centered under it.
- PlantUML `set namespaceSeparator none` is read without a warning, as `set separator none` is.
- `!theme`, `scale`, `hide`, and `skin` lines in PlantUML JSON and YAML documents are not errors that keep the data from being drawn. EBNF, regular expression, Salt, board, and wire documents read `skinparam`, `<style>`, `scale`, and `!` directives, which were drawn as part of the diagram or were errors.
- The relations of a `C4Dynamic` diagram are numbered, as in Mermaid.
- The glibc Linux binaries, the `.rpm`, and the AppImage need glibc 2.35 instead of 2.39. They run on Ubuntu 22.04 and Debian 12, and `dnf` installs the `.rpm` on RED OS 8.

### Removed

- `sirene-core`: `markdown::mermaid_blocks`, deprecated in 0.12.0. Use `markdown::diagram_blocks`.

## [0.12.0] - 2026-12-22

### Changed

- `sirene-core`: the `flowchart` model, the `scene` display list and `Theme`, and the `ascii` and `png` options are `#[non_exhaustive]`, so later fields and variants are not breaking. Match them with a `_` arm or `..`, and build them with the new `Scene::new`, `Element::new`, `Primitive::path`, `Primitive::text`, `scene::Stroke::new`, `Label::markdown`, `ascii::Options::new`, and `png::Options::with_scale`.
- `markdown::mermaid_blocks` is now `markdown::diagram_blocks`, as it also finds DOT and PlantUML blocks; the old name is deprecated.
- The `sequence` model's structs and `Event` are `#[non_exhaustive]` and gain colors; `Event::Start` and `Event::Divider` hold a `Block` and a `Divider`, and `Event::Activate` the bar's color.
- `flowchart::Parse::syntax`, `flowchart::formula`, `flowchart::clean`, `flowchart::Measure`, `Flowchart::layout_graph`, `Flowchart::placed_notes`, `diagram::DRAWN`, and `diagram::NO_TEXT_FORM` are hidden from the docs and not covered by semver.
- JavaScript library: `render` draws in the `light` theme by default, as `renderAll` and the CLI do; it was `dark`.
- `check --json` gives the name of a file it cannot read, or a directory without diagrams, as `file`; it was `null`.
- `--watch` on stdin and `ascii` or `text` on a directory exit 2, as other usage errors do, and `--link` with an input that is not Markdown is a usage error instead of being ignored.
- JavaScript library: a `fontSize` outside 4 to 200 throws; it was ignored.
- Clearer errors for common mistakes: a misspelled diagram type or `@start...` line (which names the one it is like), a missing `@startuml`, a Markdown fence, `A -> B` in a flowchart, and unquoted text with brackets (`A[f(x)]`), whose text and edges are now read.
- An unclosed block, note, or attribute list is one error on what opens it, as in flowcharts; it was at the end of the file, sometimes with others after it. A DOT attribute list without its `]` ends before the next statement.
- DOT `a --> b`, `a => b`, `a -> b, c`, and names without quotes (`my-node`, `a.b`) are one error that names the fix, and are read as meant.
- An unknown `@{ shape }` name and a PlantUML Gantt clause that cannot be read name what they are like or what is expected.

### Added

- Mermaid sequence half arrows (`-|\`, `-|/`, `-\\`, `-//`, dotted with `--`), the reversed ones (`/|-` and the like), central connections (`A->>()B`), and decimal `autonumber` starts and steps. PlantUML's half heads and `o` ends draw the same way instead of as open and filled heads.
- Mermaid ER `subgraph ... end`, nested, with titles, directions, styles, and relationships to a subgraph; cardinalities such as `1--o{` and `u--o{`; several classes in `class A,B x,y` and `A:::x,y`; types with spaces.
- Mermaid class `class A <<interface>>`, `class A["Label"]:::name`, `namespace N["Label"]`, and notes and labels over several lines.
- `class a, b x, y` takes spaces and several classes in state, requirement, and block diagrams.
- Mindmap shapes whose text runs over several lines, and architecture diagrams with `title` on the header line and escaped quotes in labels.
- Frontmatter indented as a whole is read.
- `@{ shape }` takes the names Mermaid reads and does not document: `note`, `choice`, `state`, `anchor`, and `doublecircle`.
- PlantUML association classes (`(A, B) .. C`), and the lollipop ends `()` and `0`.
- DOT record nodes are drawn as Graphviz lays them out: fields across in top-down graphs and stacked in left-right ones, turned by `{...}`, with edges to a port joining its field in every direction.
- DOT `\l` and `\r` align label lines in boxes and records; `shape=polygon` with `sides`, `house`, `invhouse`, and `style="setlinewidth(N)"` are read.
- PlantUML text reads Creole everywhere: bold, italic, and `<color:red>` in sequence text and class members, colors in other labels, and headings, lists, and table rows in labels and notes, whose lines are aligned at their left. `<U+2713>` and `<:1f600:>` are characters.
- PlantUML sequence diagrams: colors of participants, arrows, activation bars, notes, and frames, `bold`, `dashed`, and `dotted` arrows, participant stereotypes, and `&` before a message or note to draw it in the row of the one before it.
- Colors of PlantUML notes in class, state, component, and activity diagrams (`note right of A #red`, `skinparam noteBackgroundColor`), and of activity tests, loops, partitions, and swimlanes (`#pink:if (a)`, `partition #cyan P`).
- PNGs draw characters the embedded font lacks: arrows, relations, and check marks in the embedded formula fonts, and Chinese, Japanese, Korean, Hebrew, emoji, and others in an installed font. They were empty boxes. `sirene png`, the app, and the JavaScript library warn about characters no font has, and `scene::png::missing_glyphs` lists them.
- Label formulas in every language, and PlantUML `@startlatex`, warn about characters the math fonts lack.
- `sirene lsp` renames nodes, clusters, participants, and git branches, and highlights a name's mentions. A rename that would change the diagram is refused. `sirene_core::ide::rename` and `renamable` do the same.
- `@jaemk/sirene` and the `sirene-wasm` tarball include TypeScript types.
- JavaScript library: `renderAll` takes `font` and `fontSize`, and `load` takes any `Response`-like object or a `Blob`.
- PlantUML Gantt colors of tasks (`[A] is colored in Lavender/LightBlue`) and days (`2026-01-05 to 2026-01-09 are colored in red`, `then 5 days are ...`, `saturday are ...`), and mindmap node colors and `#` lines.
- PlantUML `<<inputPin>>`, `<<outputPin>>`, `<<expansionInput>>`, and `<<expansionOutput>>` states, and the builtins `%strpos`, `%chr`, `%ord`, `%mod`, `%dec2hex`, `%hex2dec`, `%boolval`, `%n`, and `%breakline`.
- PlantUML `@startfiles` reads indented names and the output of `tree` (Unix and Windows), with `:::highlight`, `icon(name)`, and `## text` after a name, and `endbox` closes a `box`.

### Fixed

- Labels at the ends of an edge (multiplicities such as `"1" --> "0..*"`, DOT `headlabel`) no longer run under the edge's label, into each other, or across lines: the layout keeps room for them.
- A quadrant chart's point names no longer cover each other, other points, or the labels: a name moves above or beside its point.
- A venn label too long for its region is wrapped to it, and drawn smaller if needed, instead of running over other labels.
- A PlantUML Salt menu bar has room around its entries, and tabs stay inside their grid.
- PlantUML class links and notes that name a member (`A::id --> B::owner`, `note right of A::id`, `user --> Map::key`) join its class, at the member's row in a left-right diagram, instead of drawing a new class.
- An edge below an actor stops at the actor's name instead of running through it.
- The label of a PlantUML timing message is beside its arrow in a lane of its own, clear of the signals' lines, and the bullet of a list item in a legend is not in the style of the bold or underlined text after it.
- PlantUML `%newline()` breaks the line inside its message, label, or note instead of cutting the statement in two.
- Text on pie slices, timeline and mindmap sections, git branches, treemap boxes, and Gantt bars is dark where white has a contrast under 3:1, and a venn label is in the text color where its set's color has.
- PlantUML `!pragma`, `skinparam shadowing false`, `allowmixing`, and `set separator none`, which change nothing here, no longer warn, and `//` comments in nwdiag are read.
- DOT attributes that change nothing here (`URL`, `tooltip`, `size`, `dpi`, and the `pos` and `bb` Graphviz writes into its output) no longer warn.
- PlantUML `sprite` definitions are skipped with a warning instead of read as statements, and icons and sprites in text (`<&key>`, `<$name>`) are left out with a warning instead of printed.
- A PlantUML `box` inside another `box` is a warning and its participants stay in the outer one; it was an error that split the outer box.
- `**` and `//` with no closing marker stay text in PlantUML labels (`2 ** 3`).
- Every CSS color name (`lightcyan`, `orchid`, `skyblue`, ...), `hsl()`, and `rgb()` with spaces or percentages are read; only 37 names were. In PlantUML, `green`, `gray`, `maroon`, and `purple` are the CSS colors, not X11's.
- Nested `rect` blocks in a sequence diagram: the outer one no longer covers the inner one.
- Edges with ports are ordered by where the ports are, so a node's edges cross less.
- Ports of a DOT table with an empty first row join the right rows.
- Renaming a DOT record node in the editor no longer drops its other fields.
- References find a name in `style`, `class`, `click`, and note statements, skip titles, frame labels, and note bodies, and give only the name in PlantUML instead of its whole statement.
- Font Awesome icons in labels (`fa:fa-car Car`) are left out with a warning instead of printed as text; a label with nothing else shows the icon's name.
- Edges between shapes a few pixels out of line are drawn straight instead of with a small bend.
- Railroad rule names no longer touch the drawing's left edge, and a packet field's word that is a little too long for its bits is drawn smaller instead of broken.
- `sirene lsp` lists `[*]` states, notes, and activity steps by their text instead of made-up ids such as `note:0`.
- With `--font`, a character the font lacks no longer changes the font of the text beside it in a PNG.
- A gantt task whose end cannot be read is drawn with no duration and a warning, as in Mermaid, and a repeated task id is a warning; both tasks were left out before. A `%%` comment after a task's data is not part of its end.
- An `autonumber` badge no longer covers the head of a two-headed arrow, and fits numbers of four or more digits.
- Parsing no longer slows down with many distinct names that start alike (`n1`, `n2`, ...): a pie chart of 1,000,000 slices is read a third faster, in linear time.
- `hide empty description` and `scale N width` in a state diagram, and a data block's `{` on its own line in an event model, are no longer errors.

## [0.11.0] - 2026-12-16

### Changed

- `sirene_core::ascii`'s per-diagram renderers (`ascii::pie`, `ascii::sequence`, ...),
  `ascii::decorated`, and `ascii::CONFIG` are hidden from the docs and not covered by semver;
  `Diagram::ascii` and `ascii::render` draw text.

### Fixed

- The AppImage build downloads musl's source from Alpine's distfiles when musl.libc.org does not answer.
- Layout assigns edge tracks in near-linear time: dense graphs (every node of one rank to every node of the next), stars, and nwdiag networks no longer take minutes.
- SVG clip path ids are unique per drawing, so two inlined drawings with formulas no longer clip each other; SVG and PNG text keeps runs of spaces.
- JSON and YAML tables with many nested values, long wrapped labels, text sequence notes with combining marks, repeated notes on one side of a node, and many overlapping text edges no longer grow quadratically.
- Block diagrams bound `padding` and report a drawing too large to draw instead of overflowing; architecture edges and `in` find services and groups declared further down, and edge labels get room between boxes.
- Mermaid class namespaces, use case boundaries, journey actors, and xychart series lower in linear time.
- A sequence frame holds a participant created inside it; quadrant axis arrows are ASCII under `--charset ascii`; treemap text leaves out empty sections; venn `text` naming an undeclared set is an error.
- Nested `\pmb`, many dashed table rules, and AsciiMath `text(...)` retries are bounded by the formula's work limits instead of running for minutes or exhausting memory; an unclosed `\verb` no longer makes lexing quadratic.
- A `.tex` file that starts with a byte order mark reads its `$$...$$` wrapper.
- Text in scripts the math fonts lack (Cyrillic, CJK, and others) gets a warning naming the characters instead of drawing nothing silently.
- ASCII formulas convert `in`, `cm`, `mm`, and other absolute units, draw `\not` before wide characters without an extra cell, and draw the outer and ragged-row rules of arrays.
- `\cr` and `\def` at the start of a table body now apply inside the table; `mspace(1em)` is 18mu.
- Mirrored glyphs stay inside their node's box.
- The install script uses the glibc build only when a release lists no musl build; a failed download is now an error instead of a switch to the glibc build. Ctrl-C now removes its temporary files under `dash`.
- The PlantUML preprocessor bounds nested expressions (no stack overflow), define and `!includedef` chains, unclosed calls, nested `!if`, and the memory held by variables.
- PlantUML directives inside `/' ... '/` comments are ignored; one-line `!function $f($a) !return ...` works; an unclosed `!if` and an unknown `%builtin(...)` in text are reported.
- Creole tags before non-ASCII text are recognized.
- PlantUML JSON, YAML, and regex bodies lower in linear time.
- PlantUML object fields containing `(` are kept; `extends`/`implements` with generic arguments make one parent.
- PlantUML gantt dates must be full dates; timing dates past the month's end are errors.
- Editing PlantUML use case, component, and deployment diagrams quotes ids containing `-`, labels `-up->` links, and keeps actor styles.
- A PlantUML sequence participant named like a keyword (`File`, `Node`, `State`) no longer turns the diagram into another kind.
- PlantUML `%builtin(...)` calls in text are evaluated without other preprocessor lines; repeated string appends and timing `has` lists no longer grow quadratically.
- PlantUML timing `analog ... between LOW and HIGH as ID` reads the id.
- PlantUML blocks past 64 deep report one error and skip to their closer; Salt keeps drawing the rest.
- `skinparam linetype` is a warning instead of silently ignored.
- The release workflow publishes to npm before it moves `main` to the next `-dev` version, so a failed npm publish can be retried.
- Gantt `excludes` dates and week `tickInterval` no longer make large charts slow.
- A composite state declared twice keeps its regions inside it; a use case relationship to an edge id is a warning instead of a failed drawing; a namespace and a class with one id both stay in place.
- ER `1<TAB>to<TAB>1` is a solid line; label edits on a statement with a trailing `%%` comment set the label and move the comment to its own line.
- Ditaa text placement, salt text after a nested grid, sankey hub nodes, architecture layout, and block group lookup no longer grow quadratically.
- Kanban and mindmap `@{ ... }` metadata reads `}` inside quotes; gitGraph auto ids never repeat a written id.
- Venn diagrams cap unions at 128 and refuse a union that repeats a set.
- One-line flowchart `@{ ... }` metadata reads an apostrophe inside a plain value as text.
- Editing a flowchart edge's arrowheads or label no longer glues the stroke onto a following `o` or `x` id; metadata edits keep a multi-line `@{ }` body one entry per line.
- Frontmatter YAML `# comments` are ignored.
- Markdown formula scanning and PlantUML legend tables with formulas no longer grow quadratically; fences in list items accept tab-indented lines.
- The docs pages for diagram kinds with drawing edits list those edits instead of calling the drawing side read-only.
- State, class, and ER label edits escape `<`, `&`, and (state) `\`, keep a trailing `%%` comment out of the label, and quote ids that are statement keywords.
- Sequence edits keep participant order when declaring one, drop the matching deactivation when deleting an activating message, and drop every alias when renaming a participant back to its id.
- Mindmap and kanban renames keep Markdown labels; timeline edits count events as lowering does after a section.
- Formulas inside Markdown HTML blocks and comments are not drawn.
- Flow-style frontmatter `config: {...}` is read, and an unreadable value is a warning.
- `bin/check-versions.sh` requires every published crate to carry the root version.
- Collapsed subgraphs with long titles draw one dashed rule; formulas keep their clip when the scene grows; selection bounds and hit tests respect clips and brace bodies.
- PlantUML wire diagrams grow to hold spots and link labels.
- Text no longer overflows c4, journey, kanban, and event model boxes; railroad rule names, treeview highlights, radar rings with no axes, and out-of-range stroke widths draw correctly.
- git cherry-picks, pie slices, and wardley pipeline links are drawn in linear time.
- Text output replaces terminal control characters in labels, keeps combining marks, bounds row padding, and no longer panics on an empty salt tab or wire text left of the page; gantt text uses Unicode under `--charset unicode-math`.
- Layout bounds the total rank span of long edges with an error, and no longer overflows with tens of thousands of ports or slows down with many clusters or lanes.
- DOT named subgraphs repeated many times and large node defaults or `\N` labels no longer grow memory quadratically; expanded labels share a byte budget with a warning.
- Visio packages are checked for XML depth before parsing, budget NURBS points and master text sections, look up master shapes by id, skip out-of-range geometry and text cells with a warning, and count only geometry rows against the per-shape row limit.
- The browser loader no longer fails when choosing a font grows the module's memory.
- The language server answers malformed requests with `Invalid Request`, ignores notifications before `initialize`, treats a lone `\r` as a line break, and computes semantic tokens, Markdown highlighting, and completions in linear time.
- `sirene tetx` is refused as a mistyped `text`; a directory batch reports a Visio page output that collides with another file's output.
- The editor reads a file changed on disk under unsaved edits once, not on every poll, and no longer re-reads a file with a future modification time.
- Renaming a label without changes makes no edit; Select All and Tab work on sequence diagrams, mindmaps, timelines, and lists.
- The editor opens a ZIP file without a `.vsdx` extension as Visio, makes a Visio source pane read-only, and does nothing on Reload of an untitled document.
- The status clears "changed on disk" when the file returns to the saved text; saving settings keeps a symlinked settings file.
- The docs build checks mdBook's archive against a pinned SHA-256.
- Diagnostics escape terminal control and bidi characters from the source.
- Visio page outputs never overwrite the input file; `ascii` and `text` on a drawing of several pages report that a Visio drawing has no text form.
- `--scale` must be a finite number above 0 and is checked before reading (exit 2); `--page` with a Markdown file is a usage error.
- Writing over a read-only output file fails as a shell redirect would; write errors name the missing directory instead of a temporary file.
- Directory batches name the file in page and render errors.
- The man page documents every subcommand's options; completions leave out the hidden `man` command.
- A leading byte order mark no longer counts as a column on line 1; the wasm module reports diagnostic columns in UTF-16 units, as `highlight` and `complete` do.
- docs.rs documents the `png` feature's API; the library page depends on `sirene-core` 0.11.

## [0.10.1] - 2026-12-15

### Added

- Give the agent skill install command, `mind meld jaemk/sirene`, on the homepage, in the README, and on the Install page, with a link to mind's install guide.

### Fixed

- Install `sirene` from the `sirene:render` skill with the install guide's commands: the Homebrew steps now include `brew trust`, and the skill says to run `~/.local/bin/sirene` when the install script's directory is not on the PATH.

## [0.10.0] - 2026-12-15

### Added

- Complete as you type in the GUI's source pane: diagram headers, each Mermaid type's keywords, the names a diagram defines, `@{ shape }` names, `classDef` names, themes, DOT attributes, values, and colors, PlantUML keywords, `!` directives, `%` builtins, `skinparam` settings, and colors, and TeX commands in formulas. Hovering a word describes it, and go to definition jumps to a name's first mention.
- Add `sirene lsp`, a Language Server Protocol server with the same completion, hover, go to definition, references, document symbols, semantic highlighting, and diagnostics, for other editors. See the docs' Editor integration page for setup.
- Complete in the docs' editors and playground, and add `complete(source, offset, { lang })` to the JavaScript library.
- Add `sirene_core::ide`, the engine behind it: `complete`, `hover`, `definition`, `references`, and `symbols`.
- Add a `render` fuzz target that draws each input as SVG and text, run in CI.
- Read Markdown files in `sirene lsp`: completion, hover, references, symbols, highlighting, and diagnostics in each Mermaid, DOT, and PlantUML block and each formula, and the block names after an opening fence. Add `sirene_core::ide::markdown`.
- Add an `ide` fuzz target that checks completion, hover, references, and symbols at any offset, run in CI.
- Color the GUI status bar's error red and warning yellow; clicking it puts the source pane's cursor there.
- Add About sirene to the GUI's sirene menu, showing the version, and a Help menu that opens the docs, the keys page, or the issue tracker. On macOS, add Hide sirene (cmd-h), Hide Others (cmd-alt-h), and Show All.
- Add `sirene completions SHELL`, which prints a completion script for bash, zsh, fish, PowerShell, or elvish.
- Ship the man page `sirene.1` and bash, zsh, and fish completions in the release tarballs, and install them with the Homebrew formula.

### Changed

- Show the GUI's shape bar only for flowcharts, the diagrams whose nodes take its shapes.
- Draw the GUI's pane and bar borders in the window theme's border color instead of the diagram's subgraph color.
- Keep a margin around the drawing in the GUI, and keep a fitted drawing below the shape bar.
- `sirene_core`'s documented API is the crate root and the `ascii`, `diagnostic`, `diagram`,
  `error`, `flowchart`, `highlight`, `ide`, `markdown`, `scene`, `source`, and `theme` modules.
  The per-diagram parser and model modules, `layout`, `math`, `syntax`, and `scene`'s
  per-diagram painters are hidden from the docs and not covered by semver.
- `Kind`, `Lang`, `Diagram`, `Lowered`, `Severity`, `Diagnostic`, `highlight::Class`,
  `markdown::Block`, `theme::ThemeConfig`, and `ide::{Completion, Hover, Symbol}` are
  `#[non_exhaustive]`: matches on them need a `_` arm, and they cannot be built with struct
  literals outside `sirene_core`.
- `sirene_gui` exports only `run`; its modules, actions, and helpers are private.

### Fixed

- Show which Width, Line, and Edit buttons are on in the GUI's styles panel.
- Make secondary-shift-] and secondary-shift-[ step through a Markdown file's diagrams on Linux.
- Underline a diagnostic at the end of a line in the GUI's source pane, where an empty range had nothing to underline.
- Keep the GUI status bar's height when the diagram switcher shows.
- List PlantUML and Graphviz DOT in the Homebrew formula and cask descriptions.
- Keep edges between lanes of a left-right swimlane chart off the lane titles: the lanes start with a band as long as the widest title, as Mermaid's do.
- Draw a PlantUML activity's `end` as a crossed circle, distinct from `stop`.
- Draw Mermaid's `cross-circ` shape without its label, at Mermaid's size, and as `⊗` in text.
- Warn about members written after a PlantUML class's `{` on the same line, and read them, instead of dropping them.
- Keep the web editor's colored text aligned with its cursor when an editor font is chosen.
- Keep the web editor's colored text over its source in mdBook themes other than the default.
- Color PlantUML preprocessor `$variables`, and more PlantUML keywords, in the editors.
- Keep PlantUML wire components, text, and the drawing's size within its extent, so deeply nested `goto`s no longer give hundreds of megabytes of text.
- Cut off the text form of a Salt grid past 4,194,304 characters, as other drawings are, instead of building it whole; rows without separators are no longer padded across wider rows.
- Read Creole `<color:...>`, `<size:...>`, and `<back:...>` tags of at most 64 characters, so a line of unclosed tags is read in linear time.
- Draw Creole `<size:N>` text at most 200 pixels high, the largest theme `fontSize`.
- Draw at most 64 sets in a venn diagram, with an error for the rest; the layout's work grows with the fifth power of the sets (200 took 16 s). Also find the missing pairs of sets in quadratic time.
- Give wide characters (CJK, emoji) two columns in the text form of wire diagrams, so names stay inside their boxes and rows keep their width.
- Skip a remembered window size or source pane width over 32,768 pixels in the GUI settings file.
- Read deeply nested `skinparam` and `<style>` blocks in linear time; the element part of a key is held to 128 bytes.
- Stop PlantUML preprocessing at the first expression that passes the 16 MiB text or nesting bound, with one error, and keep the `@end` line after a stop, so it is not also reported missing.
- Ignore a non-positive or non-finite size in `Theme::with_font_size`, and write the default fonts for an empty family in `svg::write_with_font`.
- Nest math formulas at most 32 deep, down from 64, and use smaller stack frames in the math parser and layout, so the deepest formula fits a 1 MiB stack in a debug build instead of overflowing a 2 MiB thread.

## [0.9.0] - 2026-12-11

### Added

- Highlight the syntax of Mermaid, DOT, PlantUML, and TeX source in the editor.
- Add `highlight::highlight` to `sirene-core`, which returns the classified spans of a diagram source.
- Choose the font family and text size of the editor and of the diagram, from View > Show or Hide Fonts.
- Color the source in the web playground and in editable samples, and choose the font and size of the editor and of the diagram there.
- Add `font` and `fontSize` render options and `highlight(source, options)` to the `@jaemk/sirene` loader, and `Class::name` to `sirene-core`.
- Add `--font` and `--font-size` to `sirene svg` and `sirene png`.
- Add `scene::font::Font`, `svg::write_with_font`, `png::write_with_font`, `Lowered::svg_with_font`, `Lowered::png_with_font`, and `Theme::with_font_size` to `sirene-core`.
- Read PlantUML element `RoundCorner` settings as the corner radius of rectangle nodes.
- Draw Ditaa `{c}`, `{d}`, `{io}`, `{mo}`, `{o}`, `{s}`, and `{tr}` shape tags as their outlines instead of a rectangle with a warning.
- Draw Creole `**bold**`, `//italic//`, `<b>`, and `<i>` in PlantUML node, edge, and note labels; other Creole styles in a label are dropped.
- Read PlantUML element `BorderThickness`, `LineThickness`, and `LineStyle` settings as border width and dashes.
- Read `\edef`, `\xdef`, `\global`, and `\long` in formulas; the parser now agrees with KaTeX on every baseline input.
- Draw PlantUML Salt tabs `{/`, menu bars `{*`, trees `{T`, and scroll bars `{S`, `{SI`, `{S-`. Add `GridKind` and `Widget::Node` to the `salt` module.
- Draw PlantUML `@startwire` diagrams: components placed by a cursor with `goto`, `move`, and columns, spots, `print` text, and horizontal and vertical links and buses, with PlantUML's label alignment and bus band position. A link that would run backwards is a warning. Add `Diagram::Wire` and the `wire` module.
- Draw PlantUML `@startboard` documents as a grid of cards, one column per title line and nested cards by `+` depth.
- Export `lower`, `lower_as`, `lower_bytes`, `lower_formula`, `Lowered`, `Diagram`, `Kind`, `Lang`, and `Theme` from the `sirene_core` root.
- Add `Lowered::has_errors` and `Lowered::errors`, and `Display` for `Diagnostic`, `Severity`, and `Kind`.
- Draw PlantUML `@startcreole` documents as formatted text: headings, bold, italic, lists, rules, tables, colors, and formulas. A single `=` line is a heading, as in PlantUML.
- Draw PlantUML ditaa drawings (`@startditaa`): boxes, rounded and dashed outlines, lines with arrowheads, text, and `cXXX` color tags. `{x}` shape tags are warnings and draw a rectangle.
- Draw PlantUML Salt wireframes (`@startsalt`): text, buttons, checkboxes, radio buttons, text fields, droplists, and nested grids with `#`, `!`, `-`, `+` lines, group boxes, and rules.
- Evaluate the PlantUML preprocessor: `!define`, `!definelong`, `$variables`, `!if`, `!while`, `!function`, `!procedure`, the `%` builtins that need no environment, and `@startdef` blocks with `!includedef`. Diagnostics on expanded text point at the directive or call that produced them.
- Read PlantUML `skinparam` and `<style>` colors: the whole diagram's background, border, font color and size, and arrow color, and the background, border, and font color of one kind of element. Other settings are warnings naming them.

### Fixed

- Read Mermaid quadrant chart statement keywords in any case, keep `#` in titles, labels, and point names, and take hex colors without `#`.
- Read Mermaid XY chart statement keywords in any case, and accept unquoted titles and names of several words.
- Warn when XY chart values fall outside the `y-axis` range.
- Break layout cycles starting from the first declared node when it is inside a subgraph, so a retry loop no longer puts a later step above the start.
- Draw git graphs as Mermaid does: no id on cherry-picks or on merges without an `id`, and a line from the copied commit to its cherry-pick.
- Read `mainBranchName` and `mainBranchOrder` for Mermaid git graphs.
- Reject a git graph `cherry-pick` with a `parent` that is not a parent of the commit, and draw no tag for `tag: ""`.
- Keep long git graph tags on the canvas and clear of the branch names.
- Add repeated Mermaid Gantt `excludes` and `includes` lines to one list instead of keeping only the last.
- Use the automatic axis ticks when a Gantt `tickInterval` would give 10,000 or more, instead of ticking only the start of the chart.
- Limit the days Gantt `excludes` is applied to over a whole chart, so many long tasks do not stall drawing.
- Skip `'` comment and `!` directive lines in a PlantUML Salt document, warn at a `}` that closes no grid, and name the document's own `@end` word in the missing-end warning.

## [0.8.2] - 2026-12-01

### Changed

- Update `self_update` to 1.3.4, which uses `zipsign-api` 0.3 (RustSec advisory fix) to verify update signatures.

## [0.8.1] - 2026-11-26

### Fixed

- Detect Visio packages from stdin when the ZIP signature arrives across multiple reads.
- Connect timeline periods without events to the axis in both text orientations.
- Wrap packet labels by display width so double-width characters fit inside field borders.
- Insert direction edits inside semicolon-separated flowchart subgraphs.
- Attach PlantUML notes without `of` to the last declaration when it is an unnamed container.
- Keep edge ports on narrow cluster borders by reducing the inset to fit.
- Reject line terminators as `\verb` and `\verb*` delimiters in LaTeX formulas.
- Give scalars in mixed Mermaid use case JSON arrays indexed paths alongside objects and arrays.
- Validate binary, decimal, and hexadecimal digits in ABNF railroad terminals by their prefix.
- Match explicit CLI log filters on module boundaries so `sirene=debug` only enables the CLI
  and its submodules.

## [0.8.0] - 2026-11-26

### Added

- `sirene text`: `sirene ascii` with box-drawing characters. It takes the same options.
- `--lang` also takes `graphviz`, `puml`, `tex`, and `vsdx`, the names Markdown blocks and the
  JavaScript API use.
- The JavaScript `format: "text"` (and `FORMAT_TEXT` in `sirene-wasm`), the box-drawing text.

### Changed

- `sirene ascii` draws plain ASCII by default (`--charset ascii`), where it drew box-drawing
  characters. Use `sirene text`, or `sirene ascii --charset unicode`, for the old output.
  `Lowered::ascii` is unchanged.
- `sirene_core::ascii::Charset` defaults to `Ascii`, so `Options::default()` draws plain ASCII like
  `sirene ascii`; `Options::UNICODE` and `Options::ASCII` name the two.
- The JavaScript `format: "ascii"` draws plain ASCII, where it drew box-drawing characters; use
  `format: "text"` for the old output.
- The site's text tabs and the book's samples are labelled `sirene text`.

## [0.7.0] - 2026-11-25

### Added

- PlantUML `header`, `footer`, `caption`, and `legend` are drawn around the diagram of every kind
  that reads them (JSON, YAML, DOT, and EBNF included), with `left|right|center`, `legend
  top|bottom left|right|center`, a one-line `legend text`, Creole bold, italic, underline,
  strike, monospace, `<color>`, `<size>`, `<back>`, lists, rules, and tables, and `<latex>` and
  `<math>` formulas; `Diagram::Decorated` and `sirene_core::decor`.
- Visio `.vsdx` drawings: `sirene svg` and `sirene png` draw a package's pages (`--page N`, or
  `STEM-N` files with `--output`), `--lang visio`, `Lang::Visio`, `Kind::Visio`,
  `diagram::lower_bytes`, and a `visio` fuzz target. `sirene ascii` refuses them. The `render`
  export of `sirene-wasm` reads a package as bytes (`LANG_VISIO`, or the `PK` magic), with
  `set_page` and `page_count`, and `sirene-wasm.js` takes a `Uint8Array`, `lang: "visio"`, and
  `page`. The GUI opens a `.vsdx` read-only with a page switcher, and the macOS bundle and Linux
  MIME package and desktop entry register `.vsdx`.
- `--charset unicode-math` and `Charset::UnicodeMath`: formulas in the text renderer with the
  full math glyph set (radical, overline, minus, script forms, sum, integral, bracket pieces).
- `.tex` and `.latex` files, and `--lang latex` (also `tex`), read one formula: bare, wrapped in
  `$$`, `$`, `\[`, `\(`, or a math environment, or the one math block of a `\begin{document}`
  (LEMB-3).
- Markdown files draw formulas as blocks beside the diagrams: `math`, `latex`, and `tex` fences,
  `$$...$$`, and inline `$...$`. `svg`, `png`, `ascii`, and `check` take them in source order, so
  `STEM-N` counts them.
- PlantUML timing diagrams read `<latex>` and `<math>` formulas in signal names, state labels,
  change notes, notes, and message, constraint, and highlight labels, each row growing to fit.
- DOT reads `$$...$$` formulas (a sirene extension) in node, edge, `headlabel`, `taillabel`,
  cluster, and graph labels, with a diagnostic per failing formula.
- `sirene_core::markdown::{parts, Part, MathBlock, MathKind}`, `Block::range`, `Equation::tex`,
  `Equation::formula`, `diagram::lower_formula`, `equation::MATH`, and the web module's
  `LANG_LATEX`.
- A "Visio drawings" page in the book, and Visio entries in the command line and library pages.
- The landing page has a "Use it from JavaScript" section with web page and Node examples, and
  a nav link.
- The web pages guide is now "JavaScript library", with examples (live preview, formulas, Visio
  from a file input, a Node script, text output) and a reference for `load`, `render`, and
  `renderAll`; the README and quickstart show the JavaScript API.

### Changed

- Breaking: `Lang::Latex` and `Kind::Latex` are new variants, and `Equation` has an `inline` field.
- `Charset` is `#[non_exhaustive]`, and `ascii_formula`, `ascii_formula_rows`, `ascii_asciimath`
  and `ascii_asciimath_rows` take a `Charset`. Formulas in the text renderer follow the charset:
  `ascii` draws printable ASCII only (`\/` over `_` for a radical, `alpha`, `<=`, `sum`, `+/-`,
  `^2`), and the default `unicode` draws only characters that common monospace fonts draw one
  cell wide (Latin-1 operators, Greek, box drawing). The previous output is `unicode-math`.
- The text renderer writes the subscript before the superscript when a script is not in Unicode
  characters: `x_i^2` and `int_0^1`, not `x^2_i` and `int^1_0`. A space follows such a script
  before a letter (`int_0^n i`, not `int_0^ni`).

### Fixed

- Markdown files with many unmatched `$` on one line were read in quadratic time (60,000 bytes
  took 10 seconds); each line is now scanned once.
- A Visio page draws at most 1,000,000 geometry rows and 4 MiB of text over all its shapes,
  inherited rows and text counted for each instance; a master with many rows and many instances
  was not bounded.
- A `.vsdx` with an entry in an unsupported compression method is refused only when that entry is
  read, and a master that cannot be read is a warning rather than an error.

## [0.6.4] - 2026-11-22

### Added

- A libFuzzer target for the diagram parsers (`fuzz/`), run in CI, and property and compatibility
  tests across all 34 public parsers.
- A full-document fuzz target (`fuzz/`), also run in CI, covering kind detection, line endings,
  theme configuration, and directive recovery, and `scripts/parser-coverage.sh` for LLVM coverage
  of the property tests and fuzz corpora.

### Changed

- An unfinished `%%{` directive recovers at the end of its line, or before a later unquoted
  opener on the same line, the same way in detection, theme reading, and every parser (LANGS-13).
- A DOT graph keeps at most 100,000 pending edges and 64 MiB of copied edge attributes, ports,
  endpoint IDs, and expanded edge labels. Past a limit, later edges are left out and a warning
  says so (DOT-6).
- The use-case parser no longer rescans repeated unclosed metadata.
- The parsers share scanning, title, and diagnostic helpers.

## [0.6.3] - 2026-11-21

### Added

- Each release attaches an `.rpm` (`sudo dnf install` its URL) and an AppImage of the editor build
  for x86_64 and aarch64 Linux, with a desktop entry, icon, and file types for Mermaid, DOT, and
  PlantUML files. `cargo xtask linux` writes their shared AppDir. Each AppImage has a runtime
  source archive on the same release.

### Changed

- `sirene update` also refuses to replace a binary in `/usr/bin` (the `.rpm`) or in a mounted
  or extracted Sirene AppImage, and explains how to update it.
- Update locked dependencies to their latest compatible versions, including `rustls-webpki`
  0.103.17, `ureq` 3.5.2, `clap` 4.6.9, and `wgpu` 30.0.2.

## [0.6.2] - 2026-11-19

### Changed

- Update `heapless` (via gpui, used by `sirene-gui`) to 0.9.4 for RUSTSEC-2026-0574 through
  RUSTSEC-2026-0582.

## [0.6.1] - 2026-11-19

### Added

- The docs site draws diagrams in the browser with `sirene-core` built for WebAssembly: an
  `edit` button on each sample redraws it as its source changes, and a playground page draws
  Mermaid, PlantUML, or DOT as you type, keeping the source in the page's link.
- `sirene-wasm` (`wasm/`, not on crates.io) exports rendering to JavaScript over the module's
  memory, with no imports; `docs/assets/sirene-wasm.js` loads it. It replaces `wasm-smoke`:
  CI renders each file in `examples/` with it under Node through that loader.
- Each release attaches `sirene-wasm-X.Y.Z.tar.gz` (`sirene.wasm` and `sirene-wasm.js`) for
  drawing diagrams in web pages. The loader's `renderAll` replaces a page's `mermaid`,
  `plantuml`, and `dot` code blocks, and mermaid.js's `.mermaid` blocks, with their drawings;
  `examples/web/index.html` is a complete page.
- The same files are published to npm as `@jaemk/sirene`, through trusted publishing with
  provenance, so pages can load them from jsDelivr or unpkg. `require("@jaemk/sirene")` returns
  the loader.
- Guide pages for the Rust library and for web pages.

## [0.6.0] - 2026-11-17

### Added

- `diagram::Lowered::ascii`, `svg`, `png` (feature `png`), and `scene` render a diagram from
  `sirene-core` alone, with the diagram's own theme applied, as the CLI does. The CLI calls
  them, and a test checks its output against them for each file in `examples/`.
- `source::read` reads a diagram file as UTF-8 of at most 64 MiB, as the CLI and editor do.
- `sirene-core` builds and renders on `wasm32-unknown-unknown`, checked in CI by rendering the
  examples under Node.
- `diagram::Lowered::kind` is the type the source was read as, with `Kind::lang`,
  `Kind::name`, and `Kind::ALL`. `-v` logs it (`read as a sequence diagram`).
- The macOS app declares DOT (`.dot`, `.gv`) and PlantUML (`.puml`, `.plantuml`, `.pu`,
  `.iuml`) files, and opens Markdown files as an alternate editor.
- `sirene ascii --width N` exits 1 when a drawing is wider than N columns, still printing it.
  `ascii::columns` measures a drawing's width.
- CI checks `sirene-core`'s API against its latest release with `cargo semver-checks`.
- The editor edits Mermaid sequence diagrams on the drawing: select, rename, add, and delete
  participants and messages, with undo. `sequence::edit` holds the source edits, and the scene
  owns participants as nodes and messages as edges.
- The editor edits Mermaid state diagrams on the drawing: rename, add, connect, and delete states
  and transitions, with undo. `state::edit` holds the source edits.
- The editor edits Mermaid class diagrams on the drawing: rename, add, connect, and delete
  classes and relations, with undo. `class::edit` holds the source edits.
- The editor edits Mermaid ER diagrams on the drawing: rename, add, connect, and delete entities
  and relationships, and set each end's cardinality and whether a relationship is identifying,
  with undo. `er::edit` holds the source edits.
- The editor edits Mermaid requirement diagrams on the drawing: rename, add, connect, and delete
  requirements and relationships, and set a relationship's type, with undo.
  `requirement::edit` holds the source edits.
- The right-click menu on a class diagram relation holds Kind (association, inheritance,
  composition, aggregation, dependency, realization, link, dashed link).
- The right-click menu on a class holds Add Attribute, Add Method, and Remove Member.
- Dragging a state onto another composite state moves it inside.
- The right-click menu on sequence messages holds an Arrow submenu; Move Earlier and Move Later
  reorder participants.
- Mindmaps take drawing edits: adding, renaming, and deleting nodes, through `mindmap::edit`.
- Timelines take drawing edits: adding, renaming, and deleting periods and events, through
  `timeline::edit`.
- Pie charts take drawing edits: adding, renaming, and deleting slices, through `pie::edit` and
  `items::Items`.
- Quadrant charts take drawing edits: adding, renaming, and deleting points, through
  `quadrant::edit`.
- User journeys take drawing edits: adding, renaming, and deleting tasks, through
  `journey::edit`.
- Gantt charts take drawing edits: adding, renaming, and deleting tasks, through `gantt::edit`.
- Kanban boards take drawing edits: adding, renaming, and deleting columns and cards, through
  `kanban::edit`.
- Packet diagrams take drawing edits: adding, renaming, and deleting fields, renumbering the
  fields after them, through `packet::edit`.
- DOT graphs take drawing edits: adding, renaming, connecting, and deleting nodes and edges,
  through `dot::edit`.
- PlantUML use case, component, and deployment diagrams take drawing edits: adding, renaming,
  connecting, and deleting elements and links, through `plantuml::edit`.
- `sirene ascii --markdown` and `sirene check --markdown` read stdin, or files of any name, as
  Markdown.
- `sirene check --json` prints the diagnostics to stdout as one JSON array.

### Changed

- The editor names UTF-16 files and the first invalid UTF-8 byte when it cannot open a file,
  as the CLI does.
- The editor's file poll checks the file's metadata and reads it only when that moved.

### Fixed

- `sirene-core` no longer panics laying out a graph or reading a gantt chart on
  `wasm32-unknown-unknown`, which has no clock.

## [0.5.0] - 2026-11-16

### Added

- Logging through `SIRENE_LOG` or `RUST_LOG`, with module filters, severity labels, and `-vv`
  for trace output. Logs go to stderr and keep rendered stdout unchanged.
- A shared, cloneable `sirene_core::Error` that retains typed causes and reports the full
  causal chain.
- Phase timings for reading, layout stages, and drawing, logged at trace level under
  `sirene_core::profile` (e.g. `SIRENE_LOG=off,sirene_core::profile=trace`). The `stress` bench
  prints them per shape with `--phases`.

### Changed

- Library graph construction and generic ASCII/scene rendering now return results, so invalid
  graph references can be reported to callers. PNG, editor, and release-tool errors retain
  their underlying causes.
- Production crates reject explicit panic, unwrap, expect, and unreachable calls through
  Clippy; tests can still use them.
- Faster layout and drawing of large diagrams: edge track assignment orders a gap's routes in
  linear time per relation, sequence lifelines no longer scan every activation per row, ASCII
  canvas cells take half the memory, and long lines of quoted items, xychart categories, or
  `;`-joined sequence statements are read in linear time. Output is unchanged.
- Block, C4, Wardley, journey, git, and styled flowchart drawings look up ids, classes,
  sections, and lanes by index instead of scanning per item; one-line block rows are read in
  linear time; sankey cycle checks skip links that repeat a kept one. Output is unchanged.
- The editor paints only what lies in the drawing area, and outlines, prunes, zooms to, and
  styles a large selection without looking up each selected node by scanning every node.
- Diagnostic lines and columns for the editor, `check`, and Markdown blocks come from one
  `diagnostic::LineIndex` per source instead of a scan from the start per diagnostic.

### Fixed

- Clicking C4 or architecture nodes no longer indexes an empty flowchart model.
- Failed terminal writes, directory traversal, confirmation input, and file dialogs are
  reported as errors. Settings persistence failures remain observable in the editor.
- Parsers reject source beyond their representable byte limit with a diagnostic.
- Editor: the block added to a Markdown file with none is named for the language of the code
  typed so far (`dot`, `plantuml`, `mermaid`), not the first keystroke's.
- Desktop app: a writable file in a directory that does not allow a new file is saved in place
  instead of failing.
- Desktop app: an export to the open document's own file is refused instead of replacing the
  diagram's source with the image.

## [0.4.0] - 2026-11-14

### Added

- `sirene ascii FILE.md` prints each diagram block of a Markdown file, with diagnostics at
  positions in the file, instead of reading the whole file as one Mermaid diagram.
- Mermaid class diagrams: `link A "url"`, `click A href "url"`, `callback A "fn"`, and
  `click A call fn(args)` set the class's link or callback, with an optional tooltip.
- Release tarballs are signed with zipsign (`cargo xtask sign`, `cargo xtask gen-key --out DIR`).

### Changed

- `sirene update` checks the release archive's signature against a key built into sirene,
  instead of running `gh attestation verify` when `gh` is installed. An unsigned or badly signed
  archive is refused. Releases still carry build provenance attestations.
- The guide and specs document theme palettes, CLI limits, signing setup and key rotation,
  the pinned toolchain and workspace crates, and sequence numbering while it is off.

### Fixed

- `cargo xtask sign` uses an exclusively created temporary file, preserving existing files and
  symlink targets beside the archive and retaining the archive's permissions. The release
  workflow decodes its signing key with owner-only permissions.
- CLI: images, `-o` files, and `--link` rewrites are written to an exclusively created temporary
  file and renamed into place, so a failed write keeps the old file and an existing temporary
  file is left alone; a symlinked output is replaced, not written through. Inputs and stdin
  over 64 MiB are refused.
- The install script stages the binary before replacing it, so a failed copy keeps the old
  binary and a symlink's target is left alone. A directory at the install path is refused.
- PlantUML YAML: escaped double quotes and doubled single quotes keep `#`, commas, and colons
  inside the quoted value instead of reading them as comments or separators. An apostrophe in
  plain text (`don't`) no longer hides a comment or merges flow-array items.
- Markdown: replacing an unclosed block at the end of a text with empty code no longer panics.
- PlantUML timing: at most 100 clocks, the rest left out with an error; each state label is
  measured once. Cynefin: many quoted items on one line are read in linear time.
- Flowchart: at most 100000 edges; a `&` product past that is left out with one error. Long
  labels, runs of `<` or `&`, and many `classDef`, `class` and `style` lines are read in near
  linear time.
- ASCII output: a wide character written over part of another clears the rest of it, one that
  does not fit is left out, and title and git label widths match the canvas.
- Block diagrams: `space` cells past 100000 are left out with one error; unclosed strings and
  `classDef` lines are read in linear time. Mindmaps: unclosed markdown strings and `@{` on many
  lines do not each rescan the rest. Git graphs: branches are looked up by name in constant time,
  and an `order` too large for a number is an error.
- C4: boundaries are placed and `UpdateRelStyle` finds its relations in linear time. ER and
  requirement diagrams: `classDef` lines are read in linear time. ER: tabs around `to` and
  `optionally to` read the same as spaces.
- SVG output: control characters XML does not allow are written as U+FFFD, and a NaN or infinite
  number as 0, so the file stays well-formed.
- Layout: rank tightening visits only items next to one that moved and has a work cap, instead
  of sweeping every item until nothing moves; a `min_len` over 100 counts as 100.
- Mermaid state diagrams: an unclosed `<<` or `[[` ends with its line instead of taking the
  lines up to a later `>>`.
- Mermaid sequence, state, and class diagrams: participant, `classDef`, namespace, and region
  lookups no longer take quadratic time.
- Desktop app: an export is written to a temporary file and renamed over the target; a file over
  64 MiB is not opened; a settings file that cannot be read is no longer overwritten with
  defaults; a NaN zoom is ignored.
- PlantUML regex diagrams: a class nested in a class, as in `[[:alpha:]]`, is read as one class,
  and `{ 2 }` with spaces is literal text instead of a repeat, as in Java. Runs of unmatched
  literal `{` are read in linear time.
- Mermaid ZenUML: `else`, `catch`, and `finally` may start the line after a branch's `}`; long
  diagrams no longer lower in quadratic time.
- Mermaid use case diagrams: a JSON `\u` surrogate pair is one character, `\u` takes exactly four
  hex digits, and a JSON table whose rows would hold more than 16 MiB is an error.
- Mermaid event modeling: a data block line indented with a no-break space keeps its text, and
  the ASCII relation arrows no longer take quadratic time per relation.
- Mermaid venn diagrams: a union of more than 8 sets, and a size over 1e100, are errors instead
  of a slow layout or NaN geometry.
- Mermaid Wardley maps: a stage `@position` outside 0 to 1 or out of order is an error instead
  of overflowing the ASCII drawing; a `size` outside 100 to 20000 keeps the default; a pipeline
  or `evolve` declared again keeps its place.
- Mermaid kanban boards: a long ticket or assignee is cut short with `...` instead of
  overlapping the other and the card's edge; in ASCII, a long word is broken to fit the card.
- Mermaid railroad diagrams: a non-breaking or other Unicode space before an EBNF operator no
  longer panics, and more than 64 operators on one element are an error instead of a stack
  overflow.
- Mermaid tree views: a huge `rowIndent`, `paddingX`, `paddingY`, or `lineThickness` is capped
  at 1000 instead of drawing at infinite size.
- `--link`: a path with spaces or parentheses is linked as `<...>`, the link is indented as the
  fence (so it stays in a list item), and a link from an earlier run is replaced when a new block
  shifts the numbering instead of a second link being added. `#`, `?`, `%`, and `:` in filenames
  are percent-encoded so the link reaches the image file.
- Mermaid XY charts: values past the last category no longer stretch the value axis, and on a
  numeric x-axis each series spans the whole range by its own length, as in Mermaid.
- Mermaid sankey diagrams: a value may have an exponent (`1e3`); a value over 1e30 is an error
  instead of drawing the chart with NaN geometry.
- Markdown: diagram blocks inside blockquotes and list items (nested, ordered, or opened on the
  item's line) are found, and an info string may name the language in any case or in braces
  (`{.mermaid}`, `{mermaid}`, `mermaid{...}`). The editor writes a quoted block back with its
  `>` markers.
- `-o -` writes the SVG or PNG to stdout instead of to a file named `-`.
- Reading UTF-16 or other non-UTF-8 input fails with a message naming the problem instead of
  `stream did not contain valid UTF-8`.
- A missing short file name such as `pdf` is no longer refused as a mistyped command.
- Mermaid quadrant charts: `x-axis Low -->` with no high label draws `Low ⟶`, as in Mermaid.
- Mermaid gantt charts: a huge duration is an error instead of overflowing, and `excludes` is
  not walked over a task longer than 1,000,000 days.
- Mermaid timelines: a line starting with `#` is a comment, as in Mermaid, instead of a period.
- Mermaid radar charts: `radar-beta:` is a header; options may share a line separated by `,`;
  axis and curve ids may hold `-` and start with a digit; labels may use single quotes and `\`
  escapes; a title runs past `#` and `;`.
- Mermaid packet diagrams: labels may use single quotes and `\` escapes; a title runs past `#`
  and `;`.
- Mermaid treemaps: a `valueFormat` width over 1000 is a warning instead of padding the value
  with that many characters.
- Mermaid class diagrams: a class belongs to the namespace that declares it with `class`, even
  if mentioned earlier; relations and `A : member` lines inside a namespace are warnings and no
  longer pull classes into it.
- Mermaid sequence diagrams: a `box` holds only `participant`/`actor` declarations, and
  declaring a participant in a second `box` is an error, as in Mermaid.
- Mermaid git graphs: `commit "message"` (without `msg:`) is read as the message instead of
  dropping the commit.
- Mermaid user journeys: `# comment` after a title, section, or task is skipped instead of an
  error.
- Mermaid pie charts: a slice under 1% is left out and the others fill the circle, as in
  Mermaid, instead of leaving an empty gap.
- C4 diagrams: `UpdateRelStyle` finds a `Rel_Back` by its `from` and `to` as written; a
  boundary's `{` may start the next line, as in Mermaid.
- Mermaid requirement diagrams: a second definition of a name is a warning and skipped, as
  Mermaid keeps the first, instead of adding its fields to the first.
- Mermaid architecture diagrams: when two items want the same side of a node, the second is
  placed beside the first instead of beyond it, and an edge turns in the gap between items
  instead of running through one.
- Editor: a subgraph `direction` added in a CRLF file keeps CRLF line endings.
- Mermaid state diagrams: a `%%` comment may follow a statement or a closing `}`;
  `state X:::class` (with or without `{`) sets the class; `[[fork]]`, `[[join]]` and
  `[[choice]]` work like `<<fork>>`, and both forms ignore case. A trailing `%%` comment is
  also accepted in the other line-based Mermaid diagrams.
- Mermaid sequence diagrams: non-ASCII text after `note left`, after participant metadata, or
  in a `box` title no longer panics; `autonumber OFF` ignores case.
- Mermaid ER diagrams: non-ASCII text where a relationship may start no longer panics.
- Mermaid class diagrams: a member's leading `~` (package visibility) is kept instead of read
  as a generic; a label from `class A["Label"]` is kept when a later mention has generics.
- DOT: a repeated edge in a `strict` graph no longer takes the current `edge [...]` defaults
  over the first edge's own attributes; `\G` in a cluster label is the cluster's name;
  `style=rounded` on a cluster warns as it is not drawn; an edge to a reopened named
  subgraph reaches all its nodes; `\\` before a line break and CRLF in a quoted string are
  read correctly; `digraph "a" + "b" {` is detected as DOT.
- PlantUML sequence messages from a sender named like a participant keyword (`Database -->
  Server`), notes closed by `end hnote` or `end rnote`, and `autoactivate on` with `return`
  are read instead of erroring; frame and `else` labels drop leading `#color` words with a
  warning.
- PlantUML unnamed containers (`cloud {`) and lollipop `()` link ends are read, and a quoted
  name with parentheses in a message (`"Web (Chrome)" -> Server`) no longer makes the
  document a use case diagram.
- PlantUML activity `if (c) is (red) then` and `elseif` put the `is` label on the branch, and
  nodes before the first `|Lane|` join that lane.
- PlantUML class bodies that open with a separator (`.. getters ..`) have no empty first
  compartment.
- `--charset ascii` writes stereotypes as `<<interface>>` and `<<include>>` instead of
  `«interface»` in class, requirement, use case, and PlantUML diagrams.
- PlantUML component interface sockets and balls (`[A] -( I`, `I )- [A]`, `-(0-`) are read
  as links with a warning instead of errors, and a quoted element name may run over several
  lines up to its closing `"`.
- `sirene svg FILE.md -o DIR --link` links images from the Markdown file's directory
  (`../img/a-1.svg`), not from the working directory.
- `sirene svg DIR` and `sirene png DIR` find diagram files whatever the case of their extension
  (`A.MMD`), as single files already were.
- `--help`, the crate descriptions, and the messages for Markdown files name PlantUML and DOT
  diagrams, not only Mermaid ones; a Markdown file with none prints `no diagram blocks`.
- The editor's Save As of a PlantUML or DOT diagram to a Markdown file, and the block it adds
  to a Markdown file with none, use a `plantuml` or `dot` fence instead of `mermaid`.
- The guide's introduction, quickstart, landing page, and the `sirene:render` skill describe
  PlantUML and DOT, and list every Mermaid kind drawn.
- Editing a Markdown file's diagram in the editor: a fence typed in the code makes the block's
  fences longer instead of ending the block early, and the block added to a file ending in an
  open code block closes that block first, so later edits no longer add another block each.
- The editor's Save As keeps the document's file when the write fails, asks before dropping a
  Markdown file's unsaved edits to save one block, and reads the diagram as the new file's
  language.
- Diagnostic columns in Markdown blocks count each line's own indent when it is indented less
  than the fence.
- `--watch` on a missing Markdown file reports it; `--link` keeps CRLF line endings; a
  directory named `x.md` is rendered as a directory; `sirene check` on a Markdown file with no
  diagram blocks says so.
- Mermaid class diagrams read a relation with no space before the second class
  (`Duck-->Egg`, `A --|>B`), lollipop interfaces (`A --() B`, `A ()-- B`), class names in
  backticks, and nested generics (`List~List~int~~` is `List<List<int>>`).
- Mermaid sequence diagrams end a statement at `;` (`A->>B: hi; B->>A: yo`), and read
  `A->> +B` as an activation of `B`.
- Mermaid Gantt `excludes` and `includes` dates match as `YYYY-MM-DD` as well as in
  `dateFormat`, so they apply when the format holds a time.
- Mermaid ER diagrams read `o{`, `|{`, and `o|` on the left of a relationship and `}o`, `}|`,
  and `|o` on the right.
- A flowchart or state subgraph that an edge links to directly keeps its `direction`; only an
  edge to a node inside it drops the direction, as in Mermaid.
- A flowchart or state edge between a subgraph or composite state and a node inside it warns
  that it is not drawn, instead of vanishing silently.
- Flowchart labels decode all HTML 4 named entities (`#copy;`, `&hearts;`, `&mdash;`), draw
  `<b>`/`<strong>` and `<i>`/`<em>` as bold and italic, and drop other HTML tags such as `<span>`.
- A flowchart `@{ ... }` body over several lines is read as Mermaid reads it, a YAML block
  mapping: commas are text (`label: Hello, world`), and `|` and `>` take the indented lines
  after them.
- The guide says `animate`, `animation`, `curve`, and `interpolate` are parsed but not drawn,
  `fa:` icons stay as text, and shows `rgb(255\,0\,0)` with an escaped comma in `style`.
- A flowchart edge label on an `&` product counts once per edge toward a 16 MiB budget, and
  `classDef`, `class`, and `linkStyle` lines naming many targets count toward a 64 MiB one;
  past them the rest is left out with a warning.
- A flowchart element keeps at most 256 `@{ ... }` metadata keys, and subgraphs that list one
  another as members nest at most 65 deep, each with a warning.
- Lines that open a directive, string, metadata body, or `accDescr {` without closing it no
  longer each rescan the rest of the source, in flowcharts and the other Mermaid parsers.
- ASCII edges far outside the canvas are clipped to it before they are drawn.
- Block diagram groups nest at most 8 deep (was 12), since each level doubles the sizing work.
- `sirene update` compares versions by semver precedence, so build metadata no longer makes a
  release look newer, and `--to` refuses a version with `+`.
- `sirene update --check` on a package-manager install names the update command also when the
  running build is newer than the latest release.
- Rendering a directory on macOS or Windows no longer overwrites an output when two inputs
  differ only in case (`A.mmd` and `a.mmd`); the second is skipped with an error.
- Release workflow: xtask is built before the signing key is decoded, and a re-run by hand
  refuses when `main` is no longer at the release's tag.
- Mermaid flowcharts: shape data may follow a space (`A @{ shape: circle }`,
  `e1 @{ animate: true }`); edge ids take any character Mermaid allows (`A e:1@--> B`); and
  `id@{ ... }` goes to a subgraph before an edge with the same id, as in Mermaid.
- PlantUML state diagrams: `[*] -up-> A` draws a start state and `A -left-> [*]` an end state,
  instead of the other way around.
- Mermaid sequence diagrams: `autonumber` keeps counting messages while numbering is off, and
  a bare `autonumber` continues from the current number and step instead of restarting at 1,
  as in Mermaid.
- Mermaid class diagrams: a method's return type is drawn after ` : ` (`+getAge() : int`), as
  in Mermaid.
- Mermaid ER diagrams: cardinality words, `to`, `optionally to`, and `PK`/`FK`/`UK` keys match
  in any case.
- Mermaid gantt charts: an `x` or `X` timestamp out of range is an invalid date instead of
  overflowing.

## [0.3.0] - 2026-11-12

### Added

- Graphviz DOT: `graph`, `digraph`, and `strict` sources, `.dot` and `.gv` files in
  directories, and `dot` or `graphviz` Markdown blocks draw with sirene's layout, including
  clusters, `node` and `edge` defaults, record labels as compartments, shapes, colors, arrows,
  and end labels. Attributes that are not drawn are warnings.
- DOT `rank=same` subgraphs, `constraint=false`, and `minlen=0`: nodes share a rank, and edges
  between them run straight across, below the rank, or up through a label above it.
- DOT `rank=min`, `max`, `source`, and `sink` subgraphs: nodes go in the first or last rank,
  or a rank of their own above or below every other node.
- DOT `compound=true` with `lhead` and `ltail`: edges end at a cluster's border.
- DOT `ordering=out` and `ordering=in` on the graph or a node keep its edges in source order.
- DOT node `group`: edges between nodes of one group run straight.
- DOT compass ports (`a:e`, `a:p:sw`, `tailport`, `headport`) move an edge end toward that end
  of the node side.
- DOT record ports (`a:p`, `<p>` fields) join the field's line in `rankdir=LR` and `RL` graphs.
- DOT HTML table node labels draw as compartments, with `<HR/>` sections and `PORT` cells.
- `--lang mermaid|dot|plantuml` reads every diagram as that language. Without it, a file's
  extension (`.dot`, `.gv`, `.mmd`, `.mermaid`, `.puml`, `.plantuml`, `.pu`, `.iuml`) or a
  Markdown block's name picks the language in the CLI and the editor, and other sources are
  detected from their first line.
- PlantUML sequence diagrams (`@startuml`), drawn by the sequence layout and read-only in the
  editor: participant kinds, aliases, `order`, boxes, arrows with crosses, edges (`[->`, `->]`),
  `++`/`--`/`**`/`!!`, `return`, `autonumber`, notes, frames, `group`, separators (`== x ==`),
  delays (`...`), spaces (`|||`), `ref over`, and `hide footbox`. Constructs that are not drawn
  are warnings, and other PlantUML diagram kinds are errors.
- PlantUML activity diagrams, drawn by the layered layout: actions and their shapes, `start`,
  `stop`, `end`, `if`/`elseif`/`else`, `switch`, `while`, `repeat` with `backward`, `break`,
  `fork`, `split`, partitions and groups, swimlanes (`|Lane|`), arrow labels and styles, and
  notes. The diagram kind is detected from the first statement as PlantUML does.
- PlantUML class and object diagrams, drawn with compartments: class kinds and stereotypes,
  members with `{static}`/`{abstract}` and separators, `extends`/`implements`, links with every
  head, multiplicities, direction words, and `-[#color,dashed]->` styles, packages, objects,
  maps, `hide empty members`, and notes.
- PlantUML state diagrams: start and end states, descriptions below the name, colors,
  `<<choice>>`, `<<fork>>`, `<<join>>`, history states, composite states with concurrent
  regions (`--`, `||`), styled transitions, and notes.
- PlantUML use case, component, and deployment diagrams: actors, use cases, components,
  interfaces, and the deployment element shapes (`node`, `database`, `cloud`, `queue`,
  `artifact`, ...), the `:x:`, `(x)`, `[x]`, and `() x` short forms, stereotypes, colors,
  descriptions, nested containers, styled links, notes, and `skinparam actorStyle`.
- PlantUML mindmaps (`@startmindmap`) and work breakdown structures (`@startwbs`): `*`, `+`,
  and `-` node lines or indented `*` lines, boxless nodes, multi-line `:text;`, WBS colors,
  aliases, and `(A) -> (B)` arrows.
- PlantUML Gantt charts (`@startgantt`): tasks with durations, start and end dates, `then`,
  references to other tasks' starts and ends, `[A] -> [B]`, milestones, completion, sections,
  closed weekdays and dates, `printscale`, and `today is`.
- PlantUML JSON and YAML (`@startjson`, `@startyaml`), drawn left to right as a table per object
  or array with lines to nested tables.
- Compartment nodes with an empty label have no title area.
- PlantUML `@startdot` (a Graphviz graph), `@startebnf` (drawn as a railroad diagram), and
  `@startfiles` (paths drawn as a tree view, with `<note>` descriptions).
- PlantUML `@startregex`: each line's regex drawn as a railroad track, with classes, escapes,
  groups, choices, and quantifiers. Railroad rules with no name draw no `name =`.
- PlantUML `@startchen`: entity-relationship diagrams in Chen notation, with weak entities,
  identifying relationships, key, derived, multi-valued, and composite attributes,
  cardinalities, total participation, and specializations.
- PlantUML network diagrams (`nwdiag`): networks with addresses, hosts with shapes and
  descriptions, groups, and peer links.
- PlantUML `@startchronology`: `[Event] happens on DATE` events drawn as a timeline in date
  order.
- PlantUML timing diagrams: robust, concise, rectangle, binary, clock, and analog signals,
  absolute, relative, named, clock-based, and date moments, hidden and undefined states,
  messages, constraints, highlights, and notes, drawn on a time axis in SVG, PNG, and text.
- Notes on composite states in state diagrams, and class diagram notes with no class
  (`note "text"`), which draw as a note box of their own.
- Mermaid themes: a diagram's `theme` and `themeVariables` (including `fontSize`) from its
  frontmatter `config:` or an `%%{init}%%` directive set its colors in SVG, PNG, and the editor,
  for all 11 Mermaid 12.3 themes; an unknown theme name is a warning. Pie slices and the
  sections of mindmaps, timelines, radar charts, and treemaps take the theme's `pie` and
  `cScale` colors.
- `sirene update` replaces the running binary with the latest release (`--check`, `--to
  VERSION`, `--yes`), checked against `SHA256SUMS` and its build provenance; it refuses for a
  Homebrew or `cargo install` binary and names the command to use instead.
- Mermaid state diagrams (`stateDiagram`, `stateDiagram-v2`) in every command and in the
  editor, where the drawing is read-only: states, transitions, `[*]`, composite states,
  concurrent regions, fork, join, and choice, notes, `direction`, and styling.
- Mermaid class diagrams (`classDiagram`, `classDiagram-v2`), read-only in the editor: classes
  with attribute and method compartments, annotations, generics, every relation with its
  markers, cardinalities, and label, namespaces, notes, and styling.
- Mermaid ER diagrams (`erDiagram`), read-only in the editor: entities with attribute columns
  (type, name, keys, comment), aliases, relationships with crow's-foot markers in symbol or word
  form, and styling.
- Mermaid git graphs (`gitGraph`), read-only in the editor: commits, branches, checkout, merges,
  and cherry-picks on lanes in each direction (`LR`, `TB`, `BT`), with commit types and tags; in
  text, one commit per row as `git log --graph` draws them.
- Mermaid timelines (`timeline`, `LR` and `TD`), read-only in the editor: periods with events,
  continuation lines, sections with their own colors, `<br>`, and wrapping, in images and text.
- Mermaid sequence diagrams (`sequenceDiagram`), read-only in the editor: participants, actors,
  and the typed shapes, every message arrow, self-messages, activations, notes, `loop`, `alt`,
  `opt`, `par`, `critical`, `break`, and `rect` blocks, `box` groups, `create` and `destroy`,
  and `autonumber`, in images and text.
- Mermaid pie charts (`pie`), read-only in the editor: slices with percentages, a legend,
  `showData`, and a title; in text, a table with a bar per slice.
- Mermaid gantt charts (`gantt`), read-only in the editor: tasks with `after`, `until`,
  durations, and tags (`active`, `done`, `crit`, `milestone`, `vert`), sections, `excludes`,
  `includes`, `weekend`, `inclusiveEndDates`, `todayMarker`, `topAxis`, compact rows, and any
  dayjs `dateFormat` and d3 `axisFormat`, also settable in frontmatter or a directive.
- Mermaid mindmaps (`mindmap`), read-only in the editor: a tree built from indentation, every
  node shape, markdown strings, and `:::` classes, drawn out to both sides of the root with a
  color per branch; in text, an outline of the tree.
- Mermaid user journeys (`journey`), read-only in the editor: tasks in sections with a score
  from 1 to 5 drawn as a face, and actors as colored dots with a legend; in text, a score bar per
  task.
- Mermaid quadrant charts (`quadrantChart`), read-only in the editor: axis and quadrant labels,
  and points styled directly or by `classDef` (`radius`, `color`, `stroke-color`,
  `stroke-width`); in text, the points plotted by name in a box split in four.
- Mermaid XY charts (`xychart-beta`, `xychart`), read-only in the editor: bar and line series
  over category or numeric x-axes, vertical or `horizontal`, with axis titles and ranges, point
  labels, and a legend for named series; in text, a row per position with bars and markers.
- Mermaid requirement diagrams (`requirementDiagram`), read-only in the editor: every
  requirement type and elements as boxes with their fields, the seven relationship types in
  either direction, classes, styles, and `direction`.
- Mermaid kanban boards (`kanban`), read-only in the editor: columns of cards with `assigned`,
  `ticket`, and `priority` metadata, drawn with a priority stripe; in text, a box per column.
- Mindmaps read `@{ ... }` node metadata and warn that it is not used.
- Mermaid packet diagrams (`packet`, `packet-beta`), read-only in the editor: bit ranges, single
  bits, and `+count` fields in rows of `bitsPerRow`, with bit numbers and `bitOrder: descending`;
  in text, the RFC header layout.
- Mermaid radar charts (`radar-beta`), read-only in the editor: axes, curves with listed or
  keyed values, `min`, `max`, `ticks`, circle or polygon `graticule`, a legend, and the
  frontmatter `radar` config; in text, a bar per axis and curve.
- Mermaid sankey diagrams (`sankey-beta`, `sankey`), read-only in the editor: CSV rows of flows
  laid out as d3-sankey does, with `linkColor`, `nodeAlignment`, `showValues`, `prefix`, and
  `suffix`; in text, each node's outgoing flows with bars.
- Mermaid treemaps (`treemap-beta`, `treemap`), read-only in the editor: sections and leaves
  nested by indentation, laid out as d3's squarified treemap, with `classDef` styles and d3
  `valueFormat`; in text, an outline with a bar per item.
- Mermaid block diagrams (`block-beta`, `block`), read-only in the editor: blocks in a grid of
  `columns` with widths and `space`, nested `block` groups, block arrows, edges, and styles,
  placed as Mermaid places them; in text, the grid with the edges listed below.
- Mermaid architecture diagrams (`architecture-beta`), read-only in the editor: services with
  their icons (`cloud`, `database`, `disk`, `internet`, `server`), junctions, nested groups,
  edges by side with arrows, labels, and `{group}` ends, and `align`, placed on a grid from
  the edge sides; in text, boxes with the icon name.
- Mermaid C4 diagrams (`C4Context`, `C4Container`, `C4Component`, `C4Dynamic`,
  `C4Deployment`), read-only in the editor: people, systems, containers, and components with
  `Db`, `Queue`, and `_Ext` variants, nested boundaries and deployment nodes, relations with
  technology, `UpdateElementStyle`, `UpdateRelStyle`, and `UpdateLayoutConfig`, in Mermaid's
  colors and row layout; in text, the boxes with the relations listed below.
- Mermaid ZenUML diagrams (`zenuml`), drawn as sequence diagrams and read-only in the editor:
  annotated and aliased participants, async messages, sync calls with bodies, replies from
  assignments and `return`, creations with `new`, `@Starter`, and `if`/`else`, loops, `opt`,
  `par`, and `try`/`catch`/`finally` fragments; calls with no caller come in from the left.
- Mermaid info diagrams (`info`, `showInfo`), drawn as sirene's version.
- Mermaid ishikawa diagrams (`ishikawa-beta`), read-only in the editor: the effect in a head
  at the end of a spine, causes on bones above and below, and sub-causes nested by
  indentation; in text, an outline.
- Mermaid venn diagrams (`venn-beta`), read-only in the editor: sets, unions, sizes, labels,
  `text` nodes, and `style`, laid out as venn.js does for Mermaid; in text, each set and
  overlap with its text nodes.
- Mermaid Wardley maps (`wardley-beta`), read-only in the editor: anchors and components
  placed by visibility and evolution, custom `evolution` stages, `size`, links with flows and
  labels, `evolve` trends, `pipeline` blocks, `(build)`, `(buy)`, `(outsource)`, `(market)`,
  and `(inertia)`, notes, annotations, and accelerators; in text, the components plotted over
  the stages with the rest listed below.
- Mermaid tree views (`treeView-beta`), read-only in the editor: files and directories nested
  by indentation or box-drawing characters, `:::highlight`, `## descriptions`, the built-in
  `file` and `folder` icons, and the `treeView` frontmatter config; in text, the tree as `tree`
  prints it.
- Mermaid use case diagrams (`usecase-beta`), read-only in the editor: actors (stick, hollow,
  and awesome figures), ellipse and rectangle use cases, business marks, stereotypes, system
  boundaries (`rect` and `package`), associations with every marker, `include`, `extend`,
  generalization, edge ids and animation, notes, JSON tables, classes, and styles.
- Mermaid railroad diagrams in all four notations (`railroad-ebnf-beta`, `railroad-abnf-beta`,
  `railroad-peg-beta`, and the `railroad-beta` constructors), read-only in the editor:
  terminals, non-terminals, special sequences, sequences, choices, optionals, repetition,
  ABNF repeats and `%x` numbers, EBNF exceptions, and PEG predicates; in text, boxed
  elements on a track with branches, bypasses, and loops.
- Mermaid swimlane diagrams (`swimlane-beta`), read-only in the editor: flowcharts whose
  top-level subgraphs are lanes side by side across the flow, with an untitled lane for
  nodes outside every lane.
- Mermaid Cynefin diagrams (`cynefin-beta`), read-only in the editor: items in the five
  domains, transitions between them, and `showDomainDescriptions`; in text, the quadrants in a
  box with confusion in the middle and the transitions listed below.
- Mermaid event modeling diagrams (`eventmodeling`), read-only in the editor: time and reset
  frames in swimlanes by type and namespace, inferred and `->>` relations, inline data and
  data blocks; in text, the lanes as rows of boxes with vertical arrows between them.
- Collapsed flowchart subgraphs (`id@{ view: collapsed }`) are drawn as one node with the
  subgraph's title, a dashed rule, and three dots; edges into the subgraph end at that node.
- Mermaid agentflow diagrams (`agentflow-beta`), read-only in the editor: `flow` containers
  (collapsible with `@{ view: collapsed }`), `global` blocks, `connector` nodes, agentflow's
  shape aliases (`task`, `tool`, `input`, `decision`, `refdoc`, `action`), and `-->`, `--x`, and
  `-.-` edges; removed shapes are errors and other Mermaid shapes warnings, both drawn rounded.
- Markdown blocks are no longer skipped as another diagram type: every Mermaid 12.3 type is
  drawn.
- Labels decode HTML entities such as `&nbsp;` as well as Mermaid's `#nbsp;`.
- `THIRD-PARTY-NOTICES` with the licenses of the code sirene ports (venn.js, fmin, d3-sankey,
  and other d3 modules, Day.js, Mermaid) and the Noto Sans fonts. Release tarballs, the macOS
  app, and the published crates now include it along with `LICENSE-MIT` and `LICENSE-APACHE`.
- PlantUML and DOT examples in `examples/`, and a PlantUML page in the guide.

### Changed

- Every flowchart shape has its own outline, as Mermaid 12.3 draws it: documents, paper tape,
  delay, side and lined cylinders, display, divided and window panes, loop limit, stacked,
  stored-data, tagged and lined rectangles, hourglass, bolt, braces, datastore, folder, bucket,
  console, browser, person, bang, and cloud were drawn as rectangles before. Hourglasses and
  bolts show no label.
- In ASCII, start and stop circles (`sm-circ`, `f-circ`, `fr-circ`) are one character, a `fork`
  is a heavy bar, and an unlabeled diamond is `◇`.

### Fixed

- `brew install --cask sirene` no longer fails with "calling `depends_on macos: :catalina` is
  disabled"; the cask drops its `depends_on macos` line.
- The labels at an edge's ends (class and ER cardinalities, DOT `headlabel` and `taillabel`) no
  longer run past the edge of an image: the drawing grows to hold them.
- A `stroke-width` over 32px is drawn 32px wide; a wider line and its arrowheads ran off the
  image.
- A blank diagram title no longer prints an empty line in text output.
- Deeply nested sources no longer overflow the stack: blocks, indented levels, and JSON values
  are read 64 deep (block diagrams 12), and a deeper one is one error.
- A gantt chart whose `excludes` names every day no longer hangs; it is an error and the
  `excludes` is ignored. Long `after` chains are dated in one visit per task, and a task waiting
  on a task with a bad date is left out without a second error.
- Text output of a very large drawing is cut off at 2^22 cells with a line saying so, in place
  of an overflow or an allocation failure.
- Architecture diagrams with many groups lay out in time proportional to their size.
- A diagram reports at most 500 problems, then one line counting the rest.
- Graphs with many edges between two ranks, such as `a & b & ... --> c & d & ...`, lay out in
  milliseconds; 1,600 such edges took seconds and 22,500 did not finish.
- A file starting with a byte order mark draws as it does without one; before, its header or
  frontmatter was not found.
- Long flowcharts and large subgraphs read, lay out, and draw in time near linear in their
  size; a 2,000-node chain took several seconds.
- Long state diagrams, mindmaps, pie charts, and sankey diagrams read and draw in time near
  linear in their size; 10,000 sankey flows took tens of seconds.
- A chain of subgraphs draws straight down; each subgraph sat a little right of the one before,
  so a long chain drew a very wide, slow image.
- DOT labels decode HTML entities, including `&#NNN;` and `&#xHH;`, in plain labels as well as
  HTML ones. An unclosed string or HTML string keeps its last character.
- A DOT cluster starts with the graph attributes set around it before it, as in Graphviz, and a
  `#` line after a byte order mark is a comment.
- Mermaid labels decode hex entities such as `&#x2665;`, and `&9829;` without its `#` is text.
- The editor draws a DOT graph on its `bgcolor`, as the other commands do.
- An `init` directive that cannot be read, malformed or nested too deep, is a warning; it was
  ignored without one.
- A graph's title stays centered when an edge's end label widens the drawing on one side.
- A Mermaid source with lone `\r` line endings reads line by line, as in Mermaid, and diagnostics
  count a lone `\r` as a line break.
- PlantUML no longer crashes on an activity arrow `-][>`, a chain of `as` aliases, a Gantt `D+N`
  past the end of time, or `today is [Task]'s end`. Repeated `split` blocks, closed-day ranges,
  long dependency chains, and large sequence, state, WBS, and multi-line action sources read in
  time near linear in their size.
- PlantUML kinds are picked past note, legend, and `skinparam` bodies, and from colored actions
  and actions with a colon; `analog` picks a timing diagram.
- PlantUML class and component names that match a keyword or a setting (`Exception <|-- X`,
  `Set --> Y`) are read as links; `ns::Foo : member` goes to `ns::Foo`; a link end later declared
  as a package or container is not also drawn as a node.
- `note on link: x`, a one-line `<style>`, and `note left on link` no longer swallow the rest of
  the file.
- PlantUML activity arrows before `else`, `endif`, and `end fork` label only their own branch;
  `(no) elseif` is read; an action ending in an HTML tag is not cut short.
- PlantUML sequence `-[#red]->` is dashed, `note left` after a message follows `order`, and
  `autonumber resume` keeps the numbering.
- A PlantUML composite state opened twice keeps its regions, and a description before it is its
  title. A mindmap line with no parent leaves out the lines under it.
- Gantt `ends D+N` matches `ends DATE`, `saturday are open` reopens Saturday, ` and ` inside a
  task name is part of the name, an end before the start is an error, and errors point at the
  clause that caused them.
- PlantUML sequence diagrams read `<style>` blocks, and kind detection skips their bodies;
  `Style -up-> Page` and other directional links from a setting-named element are links.
- PlantUML activity `elseif` after `else` is an error, and a malformed `elseif` or a `break`
  outside a loop no longer cuts the flow.
- Large PlantUML class and component diagrams with many packages, timing diagrams with many
  `has` lines, and JSON or YAML tables with many nested rows no longer take quadratic time.
- A PlantUML element named `note` can be linked (`note --> A`), and repeated `<note>` bodies on
  one file-tree entry are joined in place.
- PlantUML JSON reads surrogate-pair escapes as one character, stops a short `\u` escape at
  the closing quote, and accepts numbers beyond `f64` range.
- PlantUML chronology dates past the end of their month (`2023-02-29`) are errors, a timing
  clock's bad `period` or `pulse` gets its own error, and the older activity syntax reports
  one error instead of one per line.
- Notes on charts with many nodes are placed in linear time.
- PlantUML sequence diagrams ignore `scale`, `skin`, and `set` with a warning instead of an
  error, and preprocessor lines such as `!$a = 1` are named in full in their warning.
- PlantUML links read bold `==>` and dotted `~~>` shafts, and EBNF reads ISO `{ a }-` as one
  or more `a`.
- PlantUML analog `between` errors say whether the bounds are out of order or out of range.

## [0.2.0] - 2026-11-08

### Added

- A documentation site at <https://jaemk.github.io/sirene/>: a landing page and an mdBook
  guide, with the examples rendered by sirene at build time.
- `sirene png --quality draft|normal|fine` (default `fine`, 4x); the default scale shrinks
  to fit the largest image.
- `sirene svg DIR` and `sirene png DIR` render every `.mmd` and `.mermaid` file under a
  directory, beside each or under `-o OUTDIR`.
- `-w`/`--watch` on `ascii`, `svg`, and `png` renders again when an input changes.
- `-v`/`--verbose` logs each step, with timings, to stderr.
- Markdown bold and italic in labels; long labels wrap.
- `examples/` with diagrams to try.
- Editor: fit large drawings on open, zoom to selection, arrow-key panning, select all, and
  tab/shift-tab through nodes.
- Editor: File > Export as PNG or SVG, and Edit > Copy Image.
- Editor: View > Appearance (Follow System, Light, Dark), File > Open Recent, and a resizable
  source pane, kept in a settings file with the window size.
- Editor: the menus are drawn in each window on Linux and Windows, where there is no system
  menu bar.
- Editor: Edit > Cut, Copy, and Paste; Undo, Redo, and Select All act on the source text when
  it has the keyboard.
- Editor: a focus ring shows when the drawing has the keyboard.
- Editor: a right-click menu on the drawing to set node shapes, edge lines, arrowheads, and
  lengths, reverse edges, add a node before or after, and connect to or from any node.
- `flowchart::edit::set_node_shape`, `set_edge_line`, and `reverse_edge`.
- Editor: a shape bar on the drawing that adds a node of a shape; double-click empty space to
  add a node, or drag from a node to empty space to add a linked one.
- Editor: layout hints: set the diagram's or a subgraph's direction, group and ungroup nodes,
  move nodes into or out of subgraphs (also by dragging onto one), keep two nodes together, and
  move statements earlier or later.
- `flowchart::edit::set_direction`, `keep_together`, `group`, `ungroup`, `move_to_subgraph`,
  `move_node`, and `move_edge`. Ungroup sends edges at the subgraph to its members, and moving
  a node out of a subgraph takes its chains with it.
- Editor: a disabled right-click item says why it is disabled, and a refused key shows the reason
  in the status bar.
- Editor: a styles panel (View > Show or Hide Styles) that applies classes to the selected
  nodes and edits a class's colors, width, and dashes.
- `flowchart::edit::set_class_style`, `apply_class`, `remove_class`, and `fresh_class_name`.
- Editor: the styles panel sets the selected edges' color, label color, width, and dashes with
  `linkStyle`; `flowchart::edit::set_link_style`.
- `sirene check FILE...` prints diagnostics only, for diagrams, directories, and Markdown files.
- `sirene svg FILE.md` and `sirene png FILE.md` write one image per mermaid block; `--link`
  adds an image link after each block, keeping the blocks.
- `sirene_core::markdown::mermaid_blocks` and `flowchart::Parse::other_diagram`.
- Editor: `sirene FILE.md` edits a Markdown file's mermaid blocks one at a time, writing each
  edit back into its block; `markdown::Block::replace_code`.
- The repo is a mind source (`mind meld jaemk/sirene`) offering the `sirene:render` skill, which
  teaches agents to check and render diagrams with the CLI.

### Changed

- `sirene png` writes at 4x by default (was 2x); `--quality normal` gives the old size.
- The source pane starts 480px wide and keeps its width when the window resizes.
- New windows open offset from the last one instead of on top of it.
- Other Mermaid diagram types (`sequenceDiagram`, `classDiagram`, ...) are one
  "not supported" error and draw nothing, instead of drawing their text as flowchart nodes.
- A mistyped subcommand (`sirene asci FILE`) is an error with a suggestion instead of opening
  windows.
- Save As and Export start in the home directory when the app runs from `/`.

### Fixed

- Readable label colors on styled fills; straighter edges between near-aligned nodes.
- `svg` and `png` refuse to overwrite their input.
- New windows fit the screen when the remembered size came from a larger one, and a remembered
  source pane leaves the drawing at least 240px.
- Settings are saved through a temporary file, so a crash cannot leave them half written.
- `svg DIR` and `png DIR` skip a diagram whose output another already writes (`a.mmd` beside
  `a.mermaid`) instead of overwriting it, and report an unreadable DIR or an `-o` that is a file
  once instead of per diagram.
- Saving keeps file permissions, owner, group, and symlinks; a read-only file is not saved.
- Reload asks before dropping unsaved edits; Save asks before replacing changes made on disk.
- Opening a file that is already open brings its window forward.
- Deleting a node drops the `id@{ ... }` and `class` statements of its edges.
- The label field covers the label it edits, with its text centered, instead of showing it
  through a translucent background in the dark theme.

## [0.1.1] - 2026-11-07

### Added

- Release binaries for macOS (aarch64, x86_64) and Linux (aarch64, x86_64; gnu
  with the GUI, musl without), with `SHA256SUMS` and build provenance
  attestations.
- `bin/install.sh`, a one-line installer for the release binaries.
- Homebrew: this repository is a tap, with a `sirene` formula for the binaries
  and a `sirene` cask for `Sirene.app`.

### Changed

- The macOS bundle identifier is `io.github.jaemk.sirene`, and the Mermaid
  document type is `io.github.jaemk.sirene.mermaid`.

## [0.1.0] - 2026-11-07

### Added

- Flowchart parsing, layout, and rendering to ASCII, SVG, and PNG
  (`sirene ascii`, `sirene svg`, `sirene png`).
- A WYSIWYG editor: the source beside a live drawing, with edits on the drawing
  written back to the source.
- `Sirene.app` for macOS and a Homebrew cask.
