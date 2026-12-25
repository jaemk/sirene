# Graphviz DOT

sirene draws Graphviz DOT graphs as images and as text, with its own layered layout:

```dot
digraph classes {
  node [shape=record]
  Animal [label="{Animal|+ name : string\l+ age : int\l|+ die() : void\l}"]
  Dog [label="{Dog|+ bark() : void\l}"]
  Cat [shape=Mrecord, label="{Cat|+ meow() : void}"]
  Dog -> Animal [arrowhead=empty]
  Cat -> Animal [arrowhead=empty]
}
```

A `.dot` or `.gv` file, a `dot` or `graphviz` block in Markdown, and any source given with
`--lang dot` is DOT; so is stdin or another file that starts with `graph`, `digraph`, or `strict`
and then `{` (after an optional ID). `--lang mermaid` reads a source as Mermaid instead.
Directories are scanned for `.dot` and `.gv` files. In the editor the drawing side takes
adding, renaming, connecting, and deleting nodes and edges. Only the first graph in a file is
drawn.

## What is read

| Syntax | Drawn as |
|---|---|
| `digraph`, `graph`, `strict` | arrows at heads, no arrows, repeated edges merged |
| `a -> b -> c`, `a -> {b c}` | edge chains, and edges to every node in a subgraph |
| `node [...]`, `edge [...]` | defaults for later statements in the same braces |
| `subgraph cluster_x { ... }` | a cluster titled by its `label`, filled by `bgcolor`, as is any subgraph with `cluster=true`; other subgraphs only scope defaults |
| `rankdir`, `label`, `bgcolor` | the direction, the title, and the background |
| `shape` | the nearest sirene shape; `record` and `Mrecord` divided into fields, turned by `{...}` |
| `style` | `filled`, `rounded`, `dashed`, `dotted`, `bold`, `invis` |
| `color`, `fillcolor`, `fontcolor`, `penwidth` | border, fill, text color, line width |
| `peripheries` | `2` a double circle, `0` no border |
| `label`, `headlabel`, `taillabel`, an edge's `xlabel` | labels, with `\n`, `\N`, `\G`, `\E`, `\T`, `\H`; `\l` and `\r` align lines in boxes and records |
| `arrowhead`, `arrowtail`, `dir`, `minlen` | end markers, which ends have them, and rank span |
| `rank=same`, `min`, `max`, `source`, `sink` | nodes sharing a rank, or in the first or last |
| `constraint=false`, `group`, `ordering` | edges that do not rank, straight edges in a group, source order |
| `compound=true` with `lhead`, `ltail` | edges ending at a cluster's border |
| `a:e`, `a:p`, `tailport`, `headport` | compass ports; record fields; table cells with `rankdir=LR` or `RL` |
| HTML `<TABLE>` node labels | compartments, with `<HR/>` sections and `PORT` cells |

Colors are X11 names, `#rrggbb`, `#rrggbbaa`, or `H,S,V` fractions. See
`spec/graphviz-dot.md` for the full list of shapes and arrows.

## Links

`URL` or `href` makes a node, edge, or cluster a [link](syntax.md#links) in SVG and PDF output, with
its `target` and `tooltip`:

```dot
digraph services {
  node [URL="https://example.com/\N", tooltip="Open \N", target=_blank]
  api -> db [label="reads", URL="https://example.com/schema"]
}
```

An edge also reads `edgeURL` and `labelURL`, the first one given being the link of the whole edge.
Those of its ends (`headURL`, `tailURL`), of the graph, and of table cells are left out.

## Errors

Syntax errors, `->` in a `graph`, `--` in a `digraph`, and subgraphs nested more than 64 deep
are errors. An unknown attribute, shape, color, arrow, or style, an attribute whose content is
lost, and a second graph in a file are warnings, each once.

A graph keeps at most 100,000 edges, 64 MiB of copied edge data and edge labels, and 64 MiB of
node, cluster, and graph labels once `\N` and `\G` are put in. Past a limit, later edges are left
out and later labels are drawn empty, with one warning for each limit.

## Not drawn

The layout is sirene's, not Graphviz's, and so is the font. Attributes that tune Graphviz's
(`splines`, `nodesep`, `weight`), sizes (`width`, `fontsize`), fonts, page setup,
and the positions a layout run writes (`pos`, `bb`) are ignored without a warning. Images, a
node's `xlabel`, and table ports in top-down graphs (the edge joins the node) are warned about and
ignored. HTML labels other than node tables are drawn as their text, also with a warning.
