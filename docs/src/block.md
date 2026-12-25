# Block diagrams

sirene draws Mermaid block diagrams (`block-beta`) as images and as text. Blocks fill a grid of
columns in order; in text the edges are listed below the grid:

```mermaid
block-beta
  columns 3
  a b c
  d:2 e
```

See `crates/sirene-core/tests/fixtures/block/valid/` for groups, block arrows, and styles. In the
editor a block diagram is read-only on the drawing side.

## What is read

| Syntax | Drawn as |
|---|---|
| `columns 3`, `columns auto` | the columns of the diagram or group; `auto` (the default) is one row |
| `a`, `a["Label"]`, `a(("Label"))`, ... | a block, with the flowchart shapes |
| `a:2` | a block 2 columns wide |
| `space`, `space:2` | an empty column, or 2 |
| `a<["Label"]>(right)` | a block arrow pointing `right`, `left`, `up`, `down`, `x` (both across), or `y` (both up and down); several directions are allowed |
| `block:id["Title"]` ... `end`, `block` ... `end` | a group of blocks with its own columns; groups nest up to 8 deep |
| `a --> b`, `a -- "text" --- b`, `==>`, `-.->` | an edge, drawn straight from block to block |
| `classDef`, `class`, `style` | styles, on blocks and groups |
| frontmatter `title` | the title above |
| `config.block.padding` | the space between blocks, 0 to 10000 (8) |
| `accTitle`, `accDescr` | the SVG's title and description ([Accessibility](syntax.md#accessibility)) |

Every block in a group is as large as the largest, per column it spans, as in Mermaid. Labels
decode entities in both forms, `&nbsp;` and `#nbsp;`.

## Errors

An unclosed `block`, an `end` with nothing to close, a group nested more than 8 deep (left out
up to its `end`), `columns` without a number, a block arrow
without directions or with an unknown one, an unclosed shape or quote, and an edge without a
block after it are errors. `columns 0` is an error and ignored; a width of 0 is an error and drawn
as 1. A block wider than its group's columns, a `class` or `style` for an unknown id, and a
`padding` that is not a number from 0 to 10000 are warnings. A diagram whose groups, nested with
many blocks beside them, lay out wider or taller than 2^24 pixels is an error as an image and cut
off as text.

## Not drawn

Theme variables are ignored.
