# Supported syntax

sirene reads Mermaid's flowchart syntax (`flowchart`, `graph`, and `flowchart-elk`). This page
lists what is read and where sirene differs from Mermaid. The other types sirene draws have pages
of their own.

## Header and direction

```
flowchart LR
```

The direction is `TB` (or `TD`), `BT`, `LR`, or `RL`, and defaults to `TB`. `direction` inside a
subgraph sets that subgraph's direction; outside one it has no effect and is a warning.

Frontmatter (`---` ... `---`) is read for `title:`, which is drawn above the diagram, and for
`config.theme` and `config.themeVariables`. Theme settings in `%%{init}%%` directives are also
read and override the frontmatter; see [Themes](themes.md). Other `config` keys, e.g. `layout`,
`look`, and `flowchart.nodeSpacing`, `rankSpacing`, `curve`, and `wrappingWidth`, have no effect and
give no warning. Other lines starting with `%%` are comments.

## Nodes and labels

```
A
B[Label]
C["Quoted: (any) [characters]"]
D["`**Bold** and *italic*`"]
E[Two<br>lines]
F:::important
```

- A node is created where it is first mentioned, and a node without a label shows its id.
- A later mention with a shape replaces the shape and label.
- `"..."` labels may hold any character but `"`; use `#quot;` for it. Entity codes such as
  `#amp;`, `#lt;`, and `#9829;` are decoded, as are HTML entities such as `&nbsp;`. Named codes
  are the HTML 4 set (`#copy;`, `&hearts;`, `&rarr;`, `&mdash;`, ...).
- `` "`...`" `` labels are markdown: `**bold**`, `__bold__`, `*italic*`, and `_italic_`.
- `<br>` is a line break. In a label that is not markdown, `<b>`/`<strong>` and `<i>`/`<em>`
  pairs are bold and italic, and other HTML tags (`<span>`, `<u>`, ...) are dropped. Font Awesome
  icons (`fa:fa-car`) are left out with a warning; a label with nothing else shows the icon's name.
- `$$...$$` in a node or edge label is a LaTeX formula, set in display style on the text's
  baseline (`A["Area $$\pi r^2$$"]`). A formula does not span lines, `$$` has no escape, and an
  unclosed `$$` is text. A formula that does not typeset is drawn as its source with a
  diagnostic. A label with a formula is not read as markdown. Needs the `math` feature.
- `:::name` adds a class.
- `end` is reserved and cannot be a node id.

See [Shapes](shapes.md) for the shape delimiters and `@{ shape: ... }`.

## Edges

```
A --> B
A --- B
A -.-> B
A ==> B
A ~~~ B
A <--> B
A --x B
A --o B
A -->|label| B
A -- label --> B
A ----> B
A & B --> C & D
A --> B --> C
A e1@--> B
```

| Stroke | Forms |
|---|---|
| normal | `---`, `-->` |
| thick | `===`, `==>` |
| dotted | `-.-`, `-.->` |
| invisible | `~~~` |

- `>`, `x`, and `o` are arrowheads; a start marker (`<`, `x`, `o`) makes the edge two-headed.
  Mermaid drops a start marker that does not match the end; sirene keeps it.
- Extra `-`, `=`, or `.` make an edge longer (up to 10), which puts its ends further apart.
- `A & B --> C & D` adds an edge from each node on the left to each on the right.
- An inline label (`-- text -->`) must be on one line. Mermaid allows a line break there; sirene
  does not, so a missing closing stroke cannot swallow the statements after it.
- `e1@` gives the edge an id, for `e1@{ ... }`, `class`, and `style`.

## Subgraphs

```
subgraph api [API]
    direction LR
    A --> B
end
subgraph "Data stores"
    db[(Postgres)]
end
api --> db
```

A subgraph's members are the nodes mentioned in its body. A node already in an earlier subgraph
stays there. Edges may start or end at a subgraph. An edge between a subgraph and a node inside
it is not drawn and is a warning. A subgraph with a `direction` keeps it when an edge links to the
subgraph itself; an edge between a node inside it and a node outside drops it, as in Mermaid.

`api@{ view: collapsed }` after a subgraph's `end` draws it as one node: its title over a dashed
rule and three dots. Edges to anything inside it end at that node, and edges wholly inside it are
not drawn.

## Styling

```
classDef warm fill:#fdf2e3,stroke:#c77d1a,color:#5a3200
class A,B warm
C:::warm
style D fill:#e8f1fb,stroke-width:2px,stroke-dasharray:4 2
linkStyle 0 stroke:#d33,stroke-width:3px
linkStyle default stroke:#888
```

These properties are drawn, and others, such as `font-size`, are ignored:

| Property | Draws |
| --- | --- |
| `fill`, `stroke`, `color` | the shape's fill, its outline or line, and its text |
| `stroke-width`, `stroke-dasharray` | the width and dashes of the outline or line |
| `font-weight`, `font-style` | bold (`bold`, or 600 and up) and `italic` text |
| `rx`, `ry` | the corner radius of a rectangle or subgraph; the last one given sets both |

Colors may be `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `hsl()`, a CSS color name, `none`,
or `transparent`. Declarations are split at commas, so separate a function's values by spaces,
`style A fill:rgb(255 0 0)`, or escape its commas: `rgb(255\,0\,0)`. `\,` is a literal comma.

Precedence, lowest first: `classDef default` (nodes) or `linkStyle default` (edges), then the
item's classes in order, then its own `style` or `linkStyle`. A filled node without a `color`
keeps a text color that reads on its fill.

`style` and `class` also accept an edge id, which Mermaid does not.

## Metadata

```
A@{ shape: cyl, label: "Orders" }
e1@{ animate: true }
```

An `@{ ... }` block is a flat mapping of `key: value` entries, separated by commas on one line.
Over several lines, each entry starts a line, so a comma is text, and `label: |` takes the
indented lines after it as a multi-line label:

```
B@{
  label: |
    Hello, world
    second line
}
```

Nodes read `shape` and `label`; an `icon` or an `img` is not drawn and is a warning. Edges read `animate`, `animation`, and `curve`, and `linkStyle`
reads `interpolate`; those four are parsed but not drawn. Other keys are kept but have no effect.

## Links

`click` makes a node a link in SVG and PDF output, with an optional tooltip and target:

```
flowchart LR
  A[Docs] --> B[Source]
  click A "https://example.com/docs" "Read the docs"
  click B href "https://example.com/src" _blank
```

[Class](class.md), [state](state.md), [sequence](sequence.md), [Gantt](gantt.md),
[C4](c4.md), and [kanban](kanban.md) diagrams have links too, as do
[PlantUML](plantuml.md#links) and [DOT](dot.md#links).

- A URL is relative, or starts with `http:`, `https:`, `mailto:`, or `tel:`. Any other, such as
  `javascript:`, is a warning, and the node is drawn without a link.
- A link opens in the same tab unless its target is `_blank`. In class and state diagrams it opens
  in a new tab unless it names another target, and in sequence diagrams and kanban boards always.
- Links work where the SVG is part of the page or opened by itself. A browser follows no links
  inside an `<img>`, and PNGs have none. PDFs have links without their target.
- Callbacks (`click A call fn()`) are read and have no effect.

## Accessibility

`accTitle` names the diagram for screen readers, and `accDescr` describes it:

```
flowchart LR
  accTitle: How an order is paid
  accDescr {
    The checkout sends the order to the payment service,
    which answers with a receipt.
  }
  Checkout --> Payment --> Receipt
```

SVG output has them as the root's `title` and `desc`, so a browser also shows the title as a tooltip,
and PDF output as the document's title and subject. They are not drawn, and a PNG has neither. In an `<img>`, screen readers read its `alt` instead:
[`renderAll`](embedding.md) fills it from `accTitle`. Every Mermaid type reads both, but for
Ishikawa, kanban, mindmap, Sankey, Venn, and ZenUML diagrams, as in Mermaid.

## Errors

An error is confined to its statement: the rest of the diagram is still read and drawn. sirene
reports an error where Mermaid would fail to render, and a warning where Mermaid would silently
ignore or guess, such as a `class` naming a node that does not exist.
