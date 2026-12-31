# Display List

Backend-independent drawing of diagrams (`sirene_core::scene`): paths and text in pixels, painted
by the GUI and written as SVG. Tests: `crates/sirene-core/src/scene/tests.rs`,
`crates/sirene-core/tests/svg.rs`, and `check_scene` in `crates/sirene-core/tests/common/mod.rs`,
which the property tests of each graph language run.

## DISPLA-1 Scenes

`scene::flowchart(chart, metrics, theme)` lays out a flowchart with the layout engine
(`layout.md`) in pixel spacing (`scene::CONFIG`) and returns a `Scene`: a width, a height, a
background color, and elements in paint order. Every coordinate is finite and inside the scene.
There is a 16px margin around the drawing. What an edge draws outside the laid-out area (the
labels at its ends, which sit beside its route, and a line or marker wider than the margin) grows
the scene on that side, with 4px around a label.

## DISPLA-2 Primitives

An element is a path or one line of text. A path is a list of segments (move, line, elliptical
arc with SVG flag semantics, cubic Bezier, close) with an optional fill, an optional stroke
(width, color, optional dash and gap), and an optional clip rectangle that moves with the path
when the scene grows. Text is one run on a line, centered on a point both ways,
with a size, color, and style (bold, italic). A label line with markdown emphasis is several runs
laid out left to right and centered together. Labels wider than 200px wrap at spaces (a longer
word keeps its own line); a diamond or triangle whose one-line label is wider than 120px wraps
it to the line count (1 to 4) that makes the smallest shape.

## DISPLA-3 Owners

Every element names the diagram item it belongs to: the diagram (its title), a node, an edge, or
a cluster, by its index in the diagram's model. In a flowchart, and in the other diagrams drawn
as graphs, those are its nodes, edges, and subgraphs. In a sequence diagram a node is a
participant and an edge a message, by its place among the messages; in a timeline they are a
period and an event, by its place among every period's events; in a mindmap, an architecture
diagram, and the lists of items of WYSIWY-28 a node is one of the diagram's nodes, services, or
items. The other diagrams own every element.

## DISPLA-4 Text metrics

Text is measured through the `TextMetrics` trait, supplied by the backend that will draw the
scene, so labels fit the font that renders them; `styled_width` measures bold and italic runs
and defaults to the regular width. `Approx` estimates 0.6 em per terminal column (wide characters
count double) and is used for SVG output and tests.

## DISPLA-5 Themes

`Theme` holds the font size, line height, and colors, including an accent color for editing marks
such as selection outlines. `Theme::LIGHT` follows mermaid's default theme; `Theme::DARK` is a dark
variant.

`Theme::background` is opaque: translucent fills are mixed with it, and text colors are chosen to
read on it. `Theme::page` is what the drawing is on when that differs, and may be translucent;
`Theme::with_page(color)` sets it, and the background too when the color is opaque. It becomes the
scene's background, whatever background the diagram sets. Test: `page_color` in
`crates/sirene-core/tests/png.rs`.

## DISPLA-6 Styles

Node, edge, and subgraph styles apply `fill`, `stroke`, `stroke-width`, `stroke-dasharray`,
`color` (text), `font-weight` (bold for `bold`, `bolder`, and 600 and up), and `font-style`
(`italic` and `oblique`). A font applies to all of an item's text, over its markdown: a node's
label and compartment rows, a subgraph's title, and an edge's label, which are measured in it.
`rx`, `ry`, and `border-radius` set one corner radius, of a rectangular node or a subgraph.
Precedence, lowest first: for nodes, `classDef default`; for edges,
`linkStyle default`; then the item's classes in order; then its own `style` or `linkStyle`
declarations. Colors may be `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()` and `hsl()`
(also `rgba()` and `hsla()`; with commas, or with spaces and `/` before an alpha), a CSS color
name, `none`, or `transparent`. Unknown properties and unparsable values are ignored. A
`stroke-width` over 32px is drawn 32px wide, so a source cannot make a line and its markers
larger than any drawing. A
`stroke-dasharray` whose dash and gap together are under 1 unit draws a solid line, so a source
cannot make an edge into millions of dashes. A node or subgraph with a `fill` and no `color`
keeps the theme's text color where it reads on the fill (contrast at least 3:1) and otherwise
takes the light or dark theme's text color, whichever contrasts more. Text over a palette color
(pie slices, timeline and mindmap sections, git branches, Gantt bars) is white at 3:1 or more and
near-black otherwise.

## DISPLA-7 Shapes

Each node shape is sized around its label and drawn with its own outline, following Mermaid
12.3's shape geometry. Small, filled, and framed circles, forks, hourglasses, and bolts show no
label. Edge ends are clipped to the outline of the shape they touch, so arrow tips meet the
visible border; braces and hourglasses clip to their box.

## DISPLA-8 Drawing order and edges

Clusters paint first, outer before inner, with their titles; then edges; then nodes; then edge
labels on an opaque background. Edges are orthogonal paths with rounded corners; a short jog
between two parallel runs is drawn as one S-curve, and a jog at either end of an edge that is
under a tenth of the shape's size across it (at least 2px, at most 10px, and 2px at a record field
or compass point) is dropped so near-aligned nodes connect straight, unless the end would then
overlap the one beside it (test: `straightened_ends_keep_apart`). The layout leaves each
arrowhead a straight run (LAYOUT-8); where a wider line or a cluster's border leaves too little, a
jog near an arrowhead moves back (or merges with the jog before it). Arrowheads are filled triangles, filled
circles, crosses, or the markers of LANGS-3, scaled with the stroke width; hollow ones are filled
with the background. Normal edges are 1.5px, thick 3.5px, dotted
2px dashed; invisible edges and their labels are not drawn. A diagram title is centered above
the drawing, each of its lines, at 1.2 times the text size.

## DISPLA-9 SVG

`scene::svg::write` writes a scene as a standalone SVG document with a background rect (none when the
background is transparent), one
`path` per path element, and one `text` per text element (anchored at its center). Numbers have
at most two decimals; translucent colors use `fill-opacity`/`stroke-opacity`; bold and italic
runs carry `font-weight="bold"` and `font-style="italic"`; text is XML-escaped. The root has
`xml:space="preserve"`, so text keeps the runs of spaces it was measured with. A path with a clip
rectangle refers to a `clipPath` whose id starts with `sirene-` and a hash of the document's
elements, so SVGs inlined in one HTML page do not share ids unless they draw the same. Items with
a link are wrapped in an `a` element (DISPLA-14), and the root has the diagram's accessible title
and description (DISPLA-15).

## DISPLA-10 Hit testing

`Scene::hit(point, slop)` returns the owner of the topmost element drawn at a point: a filled path
that contains it (even-odd), or a stroked path within `slop` plus half the stroke width. A path
with neither fill nor stroke (the box behind a brace) is a hit area and counts as filled. A path
with a clip rectangle is hit only inside it. Text and the diagram's own elements (its title) are
never hit, so a label hits the shape or label background under it. `Scene::bounds(owner)` is the
bounding box of an owner's paths, each cut to its clip rectangle. Tests: unit tests in
`crates/sirene-core/src/scene/hit.rs`.

## DISPLA-11 PNG

With the `png` feature, `scene::png::write(scene, options)` draws a scene's SVG (DISPLA-9) into an
RGBA PNG of `ceil(width * scale)` by `ceil(height * scale)` pixels, with all text
in the embedded Noto Sans Regular, Bold, Italic, and Bold Italic (`crates/sirene-core/fonts`,
SIL OFL 1.1). A character Noto Sans lacks is drawn in the first of these that has it, and the text
beside it stays in Noto Sans:

1. KaTeX Main and AMS, with the `math` feature: arrows, relations, check marks.
2. The installed font that has the most of the drawing's remaining characters, preferring an
   upright, regular, sans-serif face, and for Han characters the Japanese or Korean face when the
   drawing has kana or Hangul: CJK, Hebrew, emoji, and the rest. A wasm module has none.

Text the embedded fonts cover reads no installed font, so its image is the same on every machine.
`png::missing_glyphs(scene, font)` lists the characters no font has, which are drawn as empty
boxes; `sirene png` and the wasm module warn about them. `png::FontMetrics` measures text with the
face of each run's style (DISPLA-4), then KaTeX Main and AMS, using `Approx` for characters they
lack. A scale that is not finite and positive, an image over 16384 pixels on a side, or a scene
with no area is an error. Tests: `crates/sirene-core/tests/png.rs`,
`scene/fallback.rs`, and `png_names_characters_no_font_has` in `crates/sirene/tests/cli.rs`.

## DISPLA-12 PNG quality

`png::Options` holds the scale and a `png::Quality`: `Draft` draws at 1 pixel per unit without
anti-aliasing, `Normal` at 2 anti-aliased, and `Fine` (the default) at 4 anti-aliased with text
drawn from its exact outlines. `Options::new(quality)` uses the quality's own scale, shrunk for a
scene that would not fit at it; `with_scale(scale)` is exact, and an image too large at it is an
error. `png::fit(scene, scale)` returns `scale`, or the largest smaller scale at which the scene
fits in 16384 pixels a side. Tests: `qualities`, `only_the_qualitys_own_scale_is_shrunk`, and
`fit_to_the_largest_image` in `crates/sirene-core/tests/png.rs`.

## DISPLA-13 Chosen fonts

With the `png` feature, `scene::font::Font` draws text in place of the default fonts.
`Font::load(spec)` reads a `.ttf`, `.otf`, or `.ttc` file (its first family), or else finds the
installed family named `spec`, in any case; an unreadable file, a file that is not a font, and an
unknown family are errors. `font::families()` lists the installed families. A `Font` is a
`TextMetrics`: it measures each character with the family's face nearest the style, using `Approx`
for characters the family lacks. `svg::write_in_family` puts the quoted family before the default
fonts in the root `font-family`; the file does not embed it. `png::write_with_font` draws with the
family's faces, and with the fonts of DISPLA-11 for characters it lacks. `Theme::with_font_size` sets
the text size and scales the line height with it. Tests: `crates/sirene-core/tests/font.rs`.

## DISPLA-14 Links

`Scene::links` lists the items that link to a URL, at most one link each: the owner (DISPLA-3), the
URL, and optionally a target and a tooltip. They come from `click` and `link` in flowcharts
(FLOWMO-14), class diagrams (MCLASS-6), state diagrams (MSTATE-5), and Gantt charts (MGANTT-8);
from `link` and `links` in sequence diagrams (MSEQ-6), `$link` in C4 diagrams (MC4-6), and the
tickets of a kanban board (MKAN-3); from `URL` in DOT (DOT-7); and from `[[url]]` in PlantUML
(PUML-7). A link of a node hidden in a collapsed subgraph is dropped, and the node a collapsed
subgraph is drawn as has the subgraph's link.

The SVG writer puts each run of consecutive elements an owner draws inside `<a href="URL">`. With
`Link::first_run` it does so for the first run only: the notes beside an item of a graph are drawn
later with the item's owner, and are outside its link. The tooltip is a `title` element in the
link, `target` is written when it is `_self`, `_blank`, `_parent`, or `_top` and otherwise dropped,
and `_blank` adds `rel="noopener"`.

A URL is written only when it is relative or its scheme is `http`, `https`, `mailto`, or `tel`, in
any case, and it has no control characters; so a source cannot put a `javascript:` or `data:` link
in a page. The writer checks this itself, also for scenes built by hand. Lowering warns about a URL
that is not written, and the item is drawn without a link; `Scene::links` keeps it. A PDF has the
same links (DISPLA-16), a PNG none. Tests:
`crates/sirene-core/tests/links.rs`, and unit tests in `crates/sirene-core/src/scene/link.rs`.

## DISPLA-15 Accessible title and description

`Scene::accessible` is what the drawing is called and what it shows, for assistive technology.
`Lowered::accessible` reads it from the last `accTitle` and the last `accDescr` statement of any
Mermaid type that has them, with entity codes decoded, each line of an `accDescr { ... }` block
trimmed, and empty text dropped; `Lowered::scene` puts it in the scene, and the window does the same
for its exports. The other languages have none.

The SVG writer writes them as `title` and `desc`, the root's first children, and gives a root with
either one `role="graphics-document document"`, as Mermaid does, so its text can still be read. An
SVG without them has no role. A PDF has them too (DISPLA-16); PNGs and text drawings have neither. The web loader's `renderAll` uses
the title as its image's `alt`, or else the language and "diagram". Tests:
`crates/sirene-core/tests/accessible.rs`, `accessible_text_is_exported` in
`crates/sirene-gui/src/document.rs`, and `scripts/wasm-test.mjs`.

## DISPLA-16 PDF

With the `pdf` feature, which turns on `png`, `scene::pdf::write(scene)` draws a scene's SVG
(DISPLA-9) into a PDF of one page the size of the scene, at 0.75 points (`pdf::POINTS`) a unit: a
unit is a CSS pixel, as in a browser's print. A page is at most 14,400 points (200 inches,
`pdf::MAX_SIDE`) on a side, the most PDF readers open; a larger drawing is shrunk to that. There is
no background when it is transparent.

Text is drawn in the fonts of DISPLA-11, or those of a chosen font (DISPLA-13) with
`pdf::write_with_font`, so the scene is measured with `png::FontMetrics` or the `Font`. The file
has the glyphs it uses and the characters they stand for, so its text can be selected, searched, and
copied. Text in an installed font the PDF writer cannot embed is drawn as outlines.

A link (DISPLA-14) covers the bounds of the elements the SVG has inside each `a`, elements within 8
units of each other as one area, with the tooltip as the annotation's contents. The line of an edge,
the border of a cluster, and a lifeline have no area, so an edge's link is its label and arrowheads.
The target is dropped, and the characters of the URL that are not ASCII are written as `%XX`. The accessible title and description (DISPLA-15) are the document's title and
subject. The same scene is the same bytes: the file has no date. A scene with no area is an error.
Tests: unit tests in `crates/sirene-core/src/scene/pdf.rs`.
