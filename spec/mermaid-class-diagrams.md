# Mermaid Class Diagrams

`classDiagram` and `classDiagram-v2`, lowered to the graph model (LANGS-2). Reference:
<https://mermaid.js.org/syntax/classDiagram.html>. Code: `crates/sirene-core/src/class/`;
`diagram::lower` picks it by the header keyword. Tests: `crates/sirene-core/tests/class.rs` and the
corpus under `crates/sirene-core/tests/fixtures/class/` (LANGS-6).

## MCLASS-1 Syntax

- Classes: `class A`, `class A["Label"]` (a label may span lines), generics `class List~T~`, members in a body (one per
  line, `class A {` ... `}`) or one at a time `A : +int id`.
- Members: visibility `+ - # ~`, `$` static, `*` abstract (at the end, or right after a method's
  `)`); a member with `(` is a method, with its return type after `)`. `~T~` in a member is
  `<T>`.
- Annotations: `<<interface>>`, `<<abstract>>`, `<<service>>`, `<<enumeration>>`, in the body,
  after the class (`class A <<interface>>`), or `<<interface>> A`.
- Relations: `<|--` inheritance, `*--` composition, `o--` aggregation, `-->` association, `--`
  link, `..>` dependency, `..|>` realization, `..` dashed link; either direction and both ends
  (`<|--|>`); cardinality `A "1" --> "*" B`; label `: text`. A relation needs space around an
  `o` end, so `ClassA o-- B`, not `ClassAo--B`.
- `namespace N { ... }` and `namespace N["Label"] { ... }`, `note for A "text"` (`\n` and line
  breaks start a line; a quote left open does not run on to the next string), `direction`.
- Styling: `classDef`, `cssClass "A,B" name`, `class A:::name`, `A:::name` in a relation,
  `style`; applied once every class exists.
- Comments, directives, frontmatter `title`, `accTitle`, `accDescr`.

The parser shares the line-oriented machinery of the state parser (`crate::lines`) and is
lossless. Tests: `snapshots`, `syntax_errors`.

## MCLASS-2 Model

A class is a compartment node (LANGS-3, `Node::sections`): the title row (annotation above the
name as `«interface»`, generics as `<T>`), then attributes, then methods. A class with no
members is a plain box; one with either kind has both sections. Static members are underlined
and abstract ones italic. Relations are edges with markers at the ends their arrows name:
hollow triangle, filled diamond, hollow diamond, arrow, hollow circle (`()`), or none; `..` forms
are dotted.
Cardinalities are end labels (`Edge::start_label`, `Edge::end_label`); the relation label is the
middle label. A namespace is a cluster. Tests: `members_and_sections`, `labels_and_generics`,
`relations`, `namespaces_notes_and_styling`.

## MCLASS-3 Layout and drawing

Layered layout, top to bottom by default. An edge runs from the left class to the right one, so
in the usual `Super <|-- Sub` the superclass ranks above. Markers are drawn over the line, the
hollow ones filled with the background. End labels sit beside the line near their end. In
ASCII compartments are split by `├─┤` rows (`+-+`), and markers are `△▽◁▷` (`^v<>`), `◆` (`*`),
and `◇` (`o`); an arrow is as in flowcharts. A note with no class (`note "text"`) is a node of
its own: a box with a folded corner in the note colors (`╮` in ASCII). Tests:
`superclasses_rank_above`, `drawing`, `floating_notes`, `snapshots`, `ascii_charset_snapshots`.

## MCLASS-4 Unsupported

Styling of an unknown class, and `click`, `callback`, or `link` naming an unknown class, are
warnings (LANGS-6). Tests: `unsupported_is_a_warning`.

## MCLASS-5 Namespace membership

A class belongs to the namespace whose body declares it with `class`, wherever it was first
mentioned; a later declaration in another namespace moves it. A relation or `A : member` line
inside a namespace body is a warning (Mermaid rejects it) and places nothing in the namespace.
A namespace and a class may share an id (`namespace A { class A }`): the namespace's cluster
then takes the id `namespace:A`, keeping its title, so each is drawn where it is declared.
Tests: `namespace_membership`.

## MCLASS-6 Links and callbacks

`link A "url"`, `click A "url"`, and `click A href "url"` set the class's link, `callback A "fn"`,
`click A call fn(args)`, and `click A fn` its callback (`Node::click`, as FLOWMO-14), each with an
optional tooltip string after. A link may name a target, and opens in a new tab (`_blank`) without
one, as in Mermaid. SVG output draws links (DISPLA-14). Tests: `links_and_callbacks`.
