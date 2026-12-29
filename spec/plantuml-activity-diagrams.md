# PlantUML Activity Diagrams

PlantUML activity diagrams in the newer syntax (PUML-2), lowered to the graph model and drawn by
the layered layout, scene builder, and ASCII renderer (`sirene_core::plantuml`). Reference:
<https://plantuml.com/activity-diagram-beta>; the fixtures are written for sirene. Tests: unit
tests in `crates/sirene-core/src/plantuml/activity.rs`, the fixtures `activity.puml` and
`swimlanes.puml` with `crates/sirene-core/tests/plantuml.rs`, and property tests in
`crates/sirene-core/tests/plantuml_props.rs`.

## PACT-1 Documents and detection

A document (PSEQ-1) is an activity diagram when its first deciding line is `start`, `stop`, an
`:action;`, `if (...)`, `while (...)`, `repeat`, `fork`, `split`, `switch (...)`, a `|lane|`, or
the like (PUML-1). The flow runs top to bottom; `left to right direction` turns it. `title`
(inline or a block to `end title`) is drawn above the diagram.

## PACT-2 Actions and terminals

- `:text;` is a rounded action; the text may span lines up to the `;`, and `\n` breaks a line.
  The other ends set the shape: `|` a framed box, `<` and `>` leaning boxes, `/` a lean, `]`
  and `}` a rectangle. An action with no closing end is an error.
- `#color:text;` fills the action with a named or hex color.
- After the `;`, any number of stereotypes: `<<#fill;line:color;text:color>>`, `<<##[dashed]border>>`,
  and `<<###text>>` color it (PSKIN-4), as does `<<BackGroundColor:c;FontColor:c;LineColor:c>>`, and
  these names set the shape: `procedure` a framed box; `input`, `trigger`, and `load` leaning left;
  `output`, `sendSignal`, and `save` leaning right; `acceptEvent` and `objectSignal` notched at the
  left; `task`, `object`, and `continuous` a rectangle. Any other name (`timeEvent` included)
  changes nothing. A `[[url]]` after them is its link (PUML-7).
- The colors go after `start`, `stop`, `end`, `if`, `elseif`, `switch`, `while`, `repeat`, `repeat
  while`, and `fork` too, and color the node of the statement. After `endif` they are not drawn.
- `- text` and `* text` are items of a list of actions, each a rounded action.
- `start` is a small filled circle, `stop` a ringed circle, and `end` a crossed circle (`⊗` in
  text), as PlantUML's `FtileCircleStop` and `FtileCircleEnd` draw them. `stop`, `end`, `kill`,
  and `detach` close the flow, so the next node is not joined to it.
- `(A)` is a connector circle.
- A `;` may end any statement but an action, whose end it is. A pair of words may be one word
  (`endfork`, `forkagain`), and `fork end`, `split end`, `while end`, and `group end` are `end fork`
  and so on. Test: `statements_have_several_spellings`.

## PACT-3 Decisions

- `if (c) then (yes)` ... `elseif (d) then (yes)` ... `else (no)` ... `endif` (or `end if`)
  draws a diamond per test with the branch labels on its edges; every open branch end joins the
  next node. Without `else`, the test itself is an open end.
- `if (c) is (yes) then`, with `is`, `equals`, or `equal`, names the yes branch when `then` has no
  label; the same for `elseif`. Loops take the three words too.
- A test and a label may run over lines, up to the one that closes the parenthesis, at most 50 and
  not past another statement. Test: `tests_run_over_lines`.
- The label of `else`, of `elseif`'s `then`, and the one before `elseif` may have an arrow's style in
  front (`else (-[#red]->no)`), as in `backward` (PACT-4).
- `switch (s)` ... `case (x)` ... `endswitch` draws one diamond with an edge per case.
- `#color:if (c)`, and the same before `elseif`, `switch`, `while`, `repeat`, and `repeat while`,
  fills the diamond (for `repeat :action;`, the action).

## PACT-4 Loops

- `while (c) is (y)` ... `endwhile (n)` draws the test as a diamond, a back edge from the body
  to it, and the exit labeled `n`.
- `repeat [:action;]` ... `repeat while (c) is (y) not (n)` draws the test after the body with a
  back edge to the loop's start. An arrow after it (`repeat while (c) -> text;`) is the one that
  leaves the loop.
- `backward :action;` in either loop puts that action on the back edge. `(text)` before the keyword
  labels the edge to the action, and after the `;` and its stereotypes the edge from it, with an
  arrow's style in front if any (`(-[#red]->text)`). A note after it is the action's. Test:
  `backward_actions`.
- `break` ends the body; its end leaves the loop.

## PACT-5 Concurrency

`fork` ... `fork again` ... `end fork` draws a bar before and after the branches; `end merge`
joins them in a diamond instead. `split` ... `split again` ... `end split` branches without the
first bar. `end fork {and}` and `end merge {and}` draw the text, with its braces, beside the bar or
the diamond. Test: `a_join_has_a_label`.

## PACT-6 Arrows

`-> text;` labels the edges into the next node. The text may run over lines up to the `;`, and one
of a single line may leave it out. `-[#color,dashed]->` sets their color and stroke (`dashed`,
`dotted`, `bold`, `hidden`); an unknown color or style is a warning.

At the start of an `if` or `switch` branch the text replaces the branch's label, as in PlantUML.
Otherwise an edge that stands for several of PlantUML's arrows has the texts of all, one above the
other: a loop's label and the arrow after it, or the arrow that ends a branch and the one after
`endif`. The color and stroke are the last arrow's, or the one's before where it has none. Test:
`an_edge_has_the_labels_of_all_its_arrows`.

## PACT-7 Grouping and lanes

- `partition`, `package`, `rectangle`, `card`, `folder`, and `frame` name `{` ... `}` and
  `group name` ... `end group` draw the nodes inside them in a titled cluster, filled with a
  `#color` before or after the name. Either closer closes any of them. A `<<stereotype>>` after the
  name is not drawn, and other text there is an error.
- `|Lane|` (or `|#color|Lane|`, which fills it) puts the following nodes in a swimlane; lanes are
  columns in first-use order. Nodes and groups before the first `|Lane|` go in that lane. `|a| Title`
  draws `Title` over the lane `a`, which `|a|` goes back to. Any statement of a lane may set its
  color and title. Test: `lanes_have_titles_and_colors`.

## PACT-8 Notes

`note left` or `note right` attaches a note to the last node, either inline after `:` or as a
block to `end note` or in braces; `floating note` does the same. After the side are the `#color`,
stereotypes, and other parts of PCLS-8, and other text there is an error.

## PACT-9 Diagnostics

`else`, `endif`, `endwhile`, `break`, and the other closers outside their block are errors, as is
a block left open at the end ("unclosed `while`: expected `endwhile`") and any line that is not
an activity statement. Text after a statement (`if (c) thne (yes)`, `endif x`) is an error that
names it, and the statement is drawn. The legacy syntax (`(*)`, `-->` between quoted labels) is an
error.
Settings that are not drawn (`scale`, `hide`, and the like) are warnings; `!include` and the other
file-reading directives are errors (PUML-4).
