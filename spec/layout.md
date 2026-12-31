# Layout

Layered layout of a compound graph (nodes, nested clusters, edges) into integer cell
coordinates. The ASCII renderer uses one cell per character; pixel renderers scale cells.

Input: per node a size and parent cluster; per cluster a parent, an optional direction, and a
title size; per edge two endpoints (node or cluster), a minimum length, and an optional label
size; a diagram direction; spacing for vertical and horizontal directions.

Output: a rect per node and cluster, a title rect per titled cluster, and per edge an orthogonal
route plus a label rect.

`crates/sirene-core/tests/layout_props.rs` checks the output's invariants over generated graphs
(nested clusters, swimlane charts, ports and anchors, rank constraints, notes, every direction,
cell and pixel spacing): nodes are at least their size and do not overlap, a cluster holds its
descendants and only them (lanes share borders), titles and notes cover no node, routes are
orthogonal, run border to border, and cross no other node, title, or label, labels cover no node
or note, and layout is deterministic.

## LAYOUT-1 Coordinates

Integer cells, x to the right, y down, origin at the diagram's top-left. A rect covers cells
`x..x+w` and `y..y+h`. Route points are cells. The diagram size covers every rect and route.

## LAYOUT-2 Containers

The diagram and every cluster are containers. A cluster is laid out first and then placed in its
parent as a single block, so a cluster rect contains all of its descendants and nothing else. A
cluster's border is the outermost row and column of its rect. Cluster parents that form a cycle
are treated as top level.

## LAYOUT-3 Direction

Each container is laid out top to bottom and then rotated or flipped into its direction. A
cluster with an explicit direction uses it only when no edge reaches it from outside (an edge
with one endpoint outside and the other inside it, at any depth; an edge to the cluster itself
does not count); otherwise it inherits its parent's direction, as in mermaid. A cluster without
a direction inherits. An edge ending at a cluster laid out in another direction than its
container meets the middle of the side facing the edge, moved off the title if it sits there. An
edge between a cluster and one of its own descendants has no route and is not drawn; lowering
warns about it. Tests: `cluster_direction_survives_an_edge_to_the_cluster`,
`nested_cluster_directions_are_kept`, `edge_to_titled_cluster_clears_the_title`,
`edge_to_own_descendant_is_unroutable`.

## LAYOUT-4 Ranks

Within a container, the items are its direct nodes and child clusters. Each edge belongs to the
innermost container holding both endpoints and connects the items that contain them. Cycles are
broken by reversing back edges found by a depth-first search that starts from the items in node
input order (a child cluster takes the place of its first node) and follows edges in input
order. Every edge spans at least `2 * min_len` ranks, and ranks are chosen to shorten edges. An edge label sits on the
middle rank of its edge.

The nodes of a `same_rank` group that are directly in one container share a rank, and an edge
without `constraint` takes no part in ranking. The nodes of the `end_ranks` groups of one kind
in a container share a rank too: `Min` the first and `Max` the last, which other items may
share, and `Source` one above and `Sink` one below every other item. An edge into a `Min` or
`Source` group, or out of a `Max` or `Sink` group, is ranked as if reversed. An edge whose ends then share a rank, or one of
length 0, is flat. A flat edge between two neighboring nodes with nothing on their facing sides
is a straight line, one per pair, with its label on the line; the nodes are far enough apart for
the label, the arrowheads, and the end labels. Another leaves the bottom of one end and runs
through a track in the gap below the rank (a gap added below the last rank if needed) to the
bottom of the other. A labeled one that is not straight, and any between lanes, instead goes up
into its label on the free rank above (one added above the first rank if needed) and down to its
other end. It runs straight across through its label, at its height, when nothing else on that
rank is between its ends but lines of other edges, and otherwise leaves the label's bottom twice.
Which labeled edges can be straight is known once the ranks are ordered, so they are
ordered again without the others, at most four times. Through a cluster's border a flat edge
passes the side it leaves or enters by. Tests: `flat_edges`, `flat_edge_labels`, and `rank.rs` in
`src/layout`, and `ranks` and `flat_edges` in `tests/dot.rs`.

## LAYOUT-5 Order

Long edges get a dummy per intermediate rank. The dummies of all edges, in every container, number
at most 500,000 (an edge label counts as one); past that, layout fails with an error rather than
spend time and memory on the product of long edges and their spans (LANGS-8). Test:
`dummy_budget` in `src/layout`. Items in each rank are ordered by barycenter
sweeps, each followed by swapping neighbors whose edges then cross less, keeping the order with
the fewest crossings, counted in O(E log V) per gap. A graph of up to 2,000 edge pieces that still
has crossings is ordered again from the bottom up and from the reversed order, where every other
two sweeps also swap neighbors whose edges cross as much either way. Test:
`small_graphs_are_ordered_best` in `src/layout/order.rs`. A node with
an `ordering` keeps the first elements of its edges leaving downward (`Out`), or the last of
its edges entering from above (`In`), in edge input order along their rank; edges whose ends
the ranks swapped are not ordered. Layout is deterministic.

The source of a flat edge is before its target in their rank: to its left, or above it in a
left-right diagram. An edge that would close a cycle is left out of this. The items that flat edges
join start side by side, and each item between the ends of one counts as a crossing. Tests:
`flat_edges_run_forward` in `src/layout`, and `pairs_keep_their_order` in `src/layout/order.rs`.

## LAYOUT-6 Positions

Items in a rank do not overlap and are separated by the node gap (the edge gap between two edge
dummies). Items are pulled toward the ports of their neighbors so edges run straight where
possible; the edges between two nodes of one of `groups` pull a hundred times harder, so they
run straight before others. The dummies of a long edge are then put on one line where the items
beside them leave room, in line with the port at the end that is to be straight for longer
(`EdgeSpec::leads`, LAYOUT-8), or else the lower end; an item with at most one edge on each side
moves in line with one of them. Of two edges that trade places between two ranks, each arriving
where the other leaves, one is moved aside when there is room, since they would share a line
whichever turns first. Tests: `long_edges_are_straight`, `edges_do_not_trade_places`. A rank is as tall as its tallest item, and shorter items are
centered in it.

## LAYOUT-7 Ports

An edge leaves the downstream side of its upper item and enters the upstream side of its lower
item. The ports on one side of a node are spread evenly across it, inset from the corners, and
ordered by the position of the other end; an end with a compass point toward one end of the
side (west or east across a top-down rank, north or south across a left-right one) is placed
before or after the ends without one. An end anchored to a part of a node (a record field, a
table row) joins that part's middle, kept on the side: its height in a left-right or right-left
container, its distance along the side in a top-down one. A table row anchors only the first.
The order of a rank (LAYOUT-5) counts where on a node such ends and compass points are, so
edges of one node do not cross for having ports, and where on a cluster the edges to its insides
cross its border. A node grows along the rank when its ports,
or the arrowheads of two or more edges on one side (`EdgeSpec::heads`), would not fit; in a drawing
in pixels a circle, a dot, or a figure keeps its proportions and does not grow for arrowheads (test:
`arrowheads_have_room` in `scene/tests.rs`). An edge reaching a node inside a cluster, or the cluster itself, crosses the
cluster border at its own port on the corresponding side. A narrow cluster side reduces the
requested port inset to make room for its ports.

A label at an edge's end (`EdgeSpec::ends`, a multiplicity) is beside its port, on the left of a
line that leaves its node downward and turned with the direction otherwise. The ports of a side
with such labels are far enough apart for them, the node grows when they do not fit, and the
outermost label may reach past the corner, where the node keeps its neighbors away. A cluster does
not grow for them. Test: `end_labels_are_clear` in `scene/tests.rs`.

## LAYOUT-8 Routes

Routes are orthogonal. Between two ranks a route runs along the main axis and turns at most once
onto a cross-axis track in the gap; gaps grow to fit their tracks. Tracks are ordered so a route
does not run along another route's segment, nor, in a gap of up to 1,000 turning routes and where
it can, within half a track of one. An edge asks for a straight run at each end
(`EdgeSpec::leads`), for its arrowhead: a turn is at least that far from the end, plus
`Spacing::turn`, and so is a label (without `turn`), and gaps grow to fit. The route of a flat
edge that leaves its label straight above one end also turns that far from it (test:
`raised_labels_leave_room_for_arrowheads`). A gap is at least as tall as the end labels in it, and
its tracks start past those a route's cross-axis part would run over. In a gap of up to 1,000 turning routes a route also
turns before crossing another's cross-axis part where it can; past that, only shared columns
order the tracks. A route takes the lowest free track that order allows, or a new track once 64
tracks it tried are taken, so a large gap costs time near linear in its routes (LANGS-8). A route starts on its source's border, ends on its
target's border, and passes through its label rect. The points run from the edge's source to its
target.

## LAYOUT-9 Self-loops

An edge from an item to itself loops around the item's cross-axis end side (right of the item in
a top-to-bottom container), with its label beside the loop. Space is reserved for the loop.

The loops of one item are one after another along that side in input order, each with its own ends
and label. The labels at a loop's ends are inside it, and it is long and deep enough for them. An
item too short for its loops grows, a cluster too. Tests: `several_self_loops` and
`self_loop_end_labels` in `ascii/tests.rs`, `end_labels_are_clear` in `scene/tests.rs`, and
`layout_props.rs`.

## LAYOUT-10 Unroutable edges

An edge between a cluster and one of its descendants has no route.

## LAYOUT-11 Cluster titles

A cluster title's rect starts on the cluster's top border row and lies inside the cluster. In a
top-bottom or bottom-top cluster the title sits in the top border row with the border ports,
kept clear of them and pulled toward the middle. In a left-right or right-left cluster it starts
at the main-axis padding from the left border, and the cluster is at least wide enough for it.
No route passes through a title.

## LAYOUT-12 Lanes

A top-level cluster marked as a lane is not a block: its items join the diagram's ranks with
everyone else's. In each rank the items are ordered lane by lane, in input order, and each lane
is positioned on its own, so the lanes are bands side by side along the cross axis, sharing
their borders, each as wide as its content and title need and centering its content. Every lane
spans the diagram along the main axis, and the diagram gets border rows as a cluster does. Edge
dummies keep the upper end's lane above the edge's middle rank and the lower end's from it on.
A lane's title sits on its real top border, at the padding from its left border. In a
left-right or right-left diagram the edges between lanes cross that border, so the diagram's
border at the real left is as long as the padding and the widest title, as Mermaid's title band
is, and no rank lies under a title. An edge to or
from a lane itself has no route. Tests: `placement` and `edges_to_lanes` in
`crates/sirene-core/tests/swimlane.rs`.
