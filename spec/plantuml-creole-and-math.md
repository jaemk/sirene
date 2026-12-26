# PlantUML Creole and Math

PlantUML `@startcreole`, `@startmath`, and `@startlatex` documents (PUML-2). Reference:
<https://plantuml.com/creole> and <https://plantuml.com/ascii-math>.

## PCREO-1 Creole

A `@startcreole` document is formatted text, drawn as a left-aligned block. Its lines are read
as a `header`'s are (PCOM-1, `decor::lines`): headings (`= text` through `==== text`, drawn
bold at the text size), bold, italic, monospace, strikethrough, underline, bullet and numbered
lists with nesting, horizontal rules, tables, `<color:...>`, `<size:...>`, `<back:...>`,
`<b>`-style tags, and `<latex>` and `<math>` formulas. A table cell (`|<#pink> a |`) or row
(`<#pink>|a|b|`) may have a color; a border color after it (`<#white,#red>`) is not drawn. Text
over a color, with none of its own, is black or white, whichever reads on it. The model is `Diagram::Decorated` around
an empty drawing, the text its header. Blank lines before and after the text are dropped; those
between are kept. An empty document draws nothing and reports nothing. Wave underline is text;
links, icons, images, and `<U+XXXX>` codes are read as in labels (PCREO-4). Tests: `creole_documents` in
`crates/sirene-core/tests/plantuml.rs`.

## PCREO-2 Math

`@startmath` is AsciiMath. It is translated to TeX (`math/asciimath.rs`, a port of
ASCIIMathTeXImg.js, the translator PlantUML uses) and the TeX is typeset as in PCREO-3, in
display style: fractions (`a/b`), roots (`sqrt`, `root`), sub- and superscripts, sums and
integrals with limits, matrices, and Greek letters and operators. The body is read as for
`@startlatex`. The model is `Diagram::Equation` with `Flavor::AsciiMath`; the ASCII output is
the rows of the translated TeX.

The translator never fails: text it does not know is letters, and an unclosed bracket closes
with a dot. It follows the JavaScript's rules for previous-symbol sign handling, definitions
(`lceiling`, `rceiling`), brackets as `\left`/`\right` pairs, matrices of bracketed
rows, and two-argument symbols. Deviations: `text(...)` escapes TeX specials, `mspace` is
`\mkern` (an `em` is 18mu), HTML entities are not read, rows that are not groups do not make a
matrix, and a few commands KaTeX lacks are mapped to ones it has (`\operatorname`, `\prec`,
`\square`, `\twoheadrightarrow`). Source over 64 KiB or nested past the depth limit is an
error, and so is a translation that takes more work than 16 units per source byte plus 4096
(a unit is a parser call or a character read, counted again each time the translator gives up
a reading and reads the same text again), so translation time is linear in the source.

Errors are reported on the source. The translation keeps a map from each piece of TeX to the
AsciiMath it came from; an error range in the TeX maps to the union of the source of the
pieces it touches, else the nearest piece before it, else after it, else the whole source.
Tests: `math::asciimath` unit tests (the plantuml.com examples with their TeX), `math_*`
fixtures, and `crates/sirene-core/tests/plantuml.rs`. Fuzz target: `fuzz/fuzz_targets/asciimath.rs`.

## PCREO-3 LaTeX

`@startlatex` is one formula in TeX math mode, typeset by sirene's own typesetter
(`latex-math.md`) in display style. The body is the lines between `@startlatex` and
`@endlatex`, each trimmed and joined with a space; `'` starts no comment. It draws as the
formula's paths at the theme font size as one em, inside a 16 px margin, and as rows of text in
ASCII (`ascii_formula`). A formula that does not typeset is drawn as its source, with one error
on the offending command in the source (LEMB-4, LEMB-5). A missing `@endlatex` is a warning.
An empty body draws nothing and reports nothing. With the `math` cargo feature off, the source
is drawn as text with one warning that math support is off. The model is `Diagram::Equation`.
Tests: `latex_*` in `crates/sirene-core/tests/plantuml.rs` and `tests/fixtures/plantuml`.
AsciiMath (PCREO-2) shares this path through the translated TeX.

Inline `<latex>...</latex>`: a formula in label text, in any case (`<LaTeX>`), set in text style
at the theme font size in the color of the text it is in, on a common baseline with the text
around it
(LEMB-4). Several tags per line are allowed. The body is opaque up to the first closing tag
(no nesting) and is read verbatim: no unescaping, so `\neq` and `\nu` are TeX commands and a
literal `\n` inside a closed tag is not a line break. An unclosed tag and a tag with an empty or
blank body are text, with no diagnostic. A formula that does not typeset is drawn as its source,
tags included, with one error on the offending command inside the tag. `<math>...</math>` is
the same with an AsciiMath body (PCREO-2), set in text style; each tag closes with its own name,
and the two may be mixed in a line. An unclosed tag does not stop a tag of the other name.
`$$...$$` stays text. With the `math` feature off the tags are text and nothing is reported.
`plantuml/creole.rs` finds the tags (`latex_tags`) and marks the labels of a lowered graph; the
runs are `flowchart::Span`s with `math` set, read with `Delim::Latex` (`flowchart::formula`),
whose tag picks the language per run (`Span::is_asciimath`). Drawn in:

- sequence participant names (`as` text or a quoted name), message text, notes, and `ref` text;
- mindmap node text (the Mermaid mindmap model, read with `<latex>` and `<math>`, not `$$`);
- the labels of the kinds lowered to graphs: activity, class, state, description (component,
  deployment, usecase), WBS, Chen ER, and nwdiag, in node labels, edge labels, the labels at
  the ends of an edge (multiplicities and roles), subgraph titles (packages, composite states),
  and notes;
- the compartments of the class and state kinds: the title of a compartment node and each cell
  of a row (class, interface, enum, and object members, state bodies). A row with a formula is
  as tall as its tallest cell's line box, and in the text renderer as many lines as that, its
  cells on one baseline. Only nodes of these kinds read PlantUML text (`Label::delim`); a
  Mermaid `$$` in a title, a row, or an end label is text (LEMB-1).

A row has no range of its own, so a failing formula in one is found by its tags in the whole
source, after the labels have taken the places they are written in; it is on its place when
the text is written once there, and each of several equal formulas gets its own place in
order. A subgraph title is its lines, each as tall as its formulas; in the text renderer the
first row is on the border.

- the document `title` of a graph kind (the chart's `title_delim` is `Delim::Latex`; the title
  is its lines set at 1.2 times the text size, each centered and as tall as its formulas, and in
  the text renderer as many rows as its formulas) and of a sequence (`Sequence::math`).
  Its formulas have no range of their own in a graph, so a failing one is found by its tags in
  the whole source, as a row's is;
- sequence group (`box`) titles, the tab and label of a frame (`alt`, `opt`, `loop`, `par`,
  `break`, `critical`, `group`), the label of `else`, the text of `==` separators and `...`
  delays. Each is its lines; its row is as tall as they and their formulas are (a group's
  title row, a frame's tab, a divider, a separator, a delay), and in the text renderer as many
  rows as that, the first on the border or rule. The lowering checks each on its own line;
- JSON and YAML keys and values (they are rows of compartments, read as a class's are);
- the plain strings of three kinds that keep their text as strings: the Gantt title, section
  names, and task names; the chronology title and event text; and the timing diagram's title,
  signal names, state labels, change notes, notes, constraint and highlight labels, and message
  labels (see below).
  `Gantt::tags`, `Timeline::tags`, and `Timing::tags` (set by the PlantUML lowering) say the tags
  are formulas, and Mermaid's Gantt and timeline draw them as text. A name, label, or title may
  have several lines (`\n`). A Gantt row is as tall as its
  tallest name (never under the plain row), a chronology box wraps its text by words with a
  formula as one piece, and the title is as tall as its formulas. In the text renderer a Gantt
  name is as many lines as its formula, the bar on the baseline line; a chronology text with a
  formula is its rows, not wrapped. Each text is checked on its own line (a title in the whole
  source, as a graph's is), and a Gantt task name ends at the first `]`, so a formula in one
  cannot hold a `]`.
- the timing diagram's positions each grow their row to the tallest formula in it: a signal's
  name column and its robust level, concise band, or rectangle lane; a change note; a note; a
  constraint label; a highlight caption; and a message label, which grows the gap between its
  two signals. In the text renderer each is as many rows as its formula, around the baseline
  row. A formula is drawn in the label's text color. Plain labels keep their old layout. Each
  text is checked on its own line (a note's on its body lines), and a `:`, `->`, `<->`, `#`, or
  `,` inside a formula is not the statement's. A signal declared with a formula name needs the
  name quoted (`robust "<latex>x</latex>" as A`), since an unquoted name stops at `<`. A message
  label's formula between non-adjacent signals, or on one signal, is centered on the plain
  label's point and can overlap a band, as plain text does. Axis tick labels are moments or
  dates, not authored text, and are not read.

- the lines of a `header`, `footer`, `caption`, and `legend` (PCOM-1): each line is one row of
  runs set as the title's are, a line as tall as its tallest formula, in the scene and in text,
  of a diagram of any kind that reads them. The lines are found in the source on their own line,
  so a failing formula has one error on its body, and an equal one in a label does not take it.
  A replaced statement is not checked.

Not drawn: participant names only given as ids (an id has no tags), and the kinds that keep
their text as plain strings with their own painters, in the positions not listed above: the
timing diagram's axis ticks, the chronology's date labels (dates), and DOT (`@startdot` is
Graphviz's language, which has no tags, so its labels are Graphviz's, not Creole). Tags there
are text with no diagnostic; a DOT label reads `$$` instead, as a sirene extension (DOT-3,
LEMB-1), and their `header`, `footer`, `caption`, and `legend` do take formulas. In the text
renderer an end label is placed beside the line's
first or last cell and is not reserved room by the layout, so a wide one is clipped at the
drawing's edge, as a text one is.
Tests: `latex_inline_*` and `math_inline_*` fixtures,
`crates/sirene-core/tests/plantuml_math.rs`, and
`crates/sirene-core/tests/plantuml_math_titles.rs` (titles, group and frame text, JSON and
YAML), and `crates/sirene-core/tests/plantuml_math_plain.rs` (Gantt, chronology, timing), with
`plantuml_titles_and_frame_labels_typeset_each_formula_once_per_render` and
`plain_string_kinds_typeset_each_formula_once_per_render` in `scene/mathtext.rs` for the
typeset-once count.

## PCREO-4 Creole in labels

The text of every kind but Salt, wire, board, files, regexes, and the embedded languages is Creole:
node, edge, and note labels, compartment titles and rows, subgraph titles, sequence participants,
messages, notes, and frames, mindmap nodes, titles, and the plain strings PCREO-3 lists.

- `**bold**`, `//italic//`, `__underline__`, `--strike--`, `<b>`, `<i>`, `<u>`, `<s>`,
  `<color:c>` (also `<color c>`), `<size:N>`, and `<back:c>` are drawn: a `flowchart::Span`
  carries them. `~~wave~~` is drawn as a straight underline. `""monospace""` is read and drawn in the normal font, so its markers do not show.
  A marker with no closer later in the line is text (`2 ** 3`), as is `//` after a `:`. A `~`
  before one of `_-"#[]*./<` is left out and makes it text (`~**not bold**`). Styles end with the
  line.
- Runs of different sizes, and formulas, are on one baseline, and a line is as tall as its
  tallest (`line_box` in `scene/mathtext.rs`), so a compartment row, a note, or a message with
  large text makes room for it. Text over a `<back:c>`, with no color of its own, is black or
  white, whichever reads on it (PCOM-1). Lines wrap at the same width as without the styles, and
  an underline, a strike, or a background covers the spaces between its words. The text output
  has none of the styles.
- In a label or a note (`creole::block`), a line `* text` or `# text` is a list item, drawn with a
  bullet (`*` in ASCII) or its number; `= text` is a bold heading; and the cells of `|a|b|` are
  set apart by bars, `|=` cells bold. A `----` rule is drawn as written. The lines of a note, and
  of a label with a list item, are aligned at their left; others are centered. In a compartment
  row these are text, since `# id` is a protected member.
- A link (`[[url text]]`, `[[url{tooltip} text]]`, `[[url]]`) shows its text, or its URL when it
  has none, underlined. PUML-7 says what it links.
- `<U+2713>` and `<:1f600:>` are characters. `<&icon>`, `<$sprite>`, `<:smile:>`, and
  `<img:...>` are left out, and a line with nothing else shows the name in the tag. A document
  with one has one warning, on the first. `sprite` definitions, on one line or several, are
  skipped with one warning on the first (`preprocess.rs` `without_sprites`), so such a document
  has an expansion and its drawing is not editable (PPRE-4).

Tests: `creole_in_every_label`, `creole_marks_in_every_label`, `creole_marks_measure_and_wrap`,
`icons_and_sprites_are_left_out`, and `creole_styles_in_graph_labels` in
`crates/sirene-core/tests/plantuml.rs`, and the
`creole_labels` and `creole_sequence` fixtures, and `links_show_their_text` and `escapes` in
`plantuml/creole.rs`.

## PCREO-5 Open questions

- Title formulas are set at one size (1.2 times the text). DOT labels read `$$`, not tags (DOT-3).
  The scene text primitive has no font family (monospace is drawn in the normal font), and the
  text renderer draws none of the styles.
