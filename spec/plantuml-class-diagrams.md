# PlantUML Class Diagrams

PlantUML class and object diagrams (PUML-2), lowered to the graph model with compartments
(MCLASS-2) and drawn by the layered layout, scene builder, and ASCII renderer
(`sirene_core::plantuml`). Reference: <https://plantuml.com/class-diagram> and
<https://plantuml.com/object-diagram>; the fixtures are written for sirene. Tests: unit tests in
`crates/sirene-core/src/plantuml/class.rs` and `link.rs`, the fixtures `classes.puml` and
`objects.puml` with `crates/sirene-core/tests/plantuml.rs`, and property tests in
`crates/sirene-core/tests/plantuml_props.rs`.

## PCLS-1 Documents and detection

A document (PSEQ-1) is a class diagram when its first deciding line declares a class (`class`,
`enum`, `abstract`, `annotation`, `object`, `map`, `struct`, ...), or, with no deciding line, when
a line is `interface`, `package`, or `namespace`, or a link no sequence arrow looks like
(`A <|-- B`, `A ..> B`, `A -- B`) (PUML-1). `title` and `left to right direction` apply as in
PACT-1.

## PCLS-2 Declarations

- `class`, `interface`, `enum`, `annotation`, `entity`, `exception`, `metaclass`, `protocol`,
  `struct`, `stereotype`, `dataclass`, `record`, `abstract class` (or `abstract`), `object`, and
  `map` declare a class. Each kind but `class`, `object`, and `map` shows its name as a
  stereotype above the class name (`«interface»`, `«enumeration»`, `«abstract»`).
- `circle` and `diamond`, or `()` and `<>`, declare a small circle or diamond with no compartments.
- `json Name { ... }` is left out through its last bracket, with a warning, as it is in state, use
  case, component, and deployment diagrams. Test: `json_objects_and_short_forms`.
- The name is a word (`a.b.C` and `a::B` included), `"Display" as Id`, `Id as "Display"`, or a
  quoted string; generics (`Box<T>`) are part of the label, not the id.
- After the name: `<<stereotype>>` (any number, a `(S,#color)` spot dropped), `#color` fill (PSKIN-4),
  `extends A` and `implements B, C` (solid and dotted inheritance links; a comma inside
  `<...>` is part of a generic parent, `extends Map<K, V>`), and `{` to open a body. Anything
  else is a warning, but an arrow with nothing after it (`class A -->`) and a `<<` without its
  `>>` are errors, as they are after a package, a state, or a description element. Test:
  `parts_after_a_name`.
- A class declared twice is one class; a later declaration adds to it.
- `[[url]]` after a name and `url of A is [[url]]` (or `for`) are the element's link (PUML-7), as in
  state, use case, component, and deployment diagrams.

## PCLS-3 Members

- A body to `}` holds one member per line; `A : member` adds one from outside. A `\n` in a
  member, a map's cell, or a separator's title starts another row, in the same style. Test:
  `rows_of_a_class_have_lines` in `crates/sirene-core/tests/titles.rs`.
- A member with `(` is a method unless marked `{field}`; `{method}` marks a method. With no
  separators, fields and methods are two compartments.
- `[[[url]]]` at the end of a member is not drawn.
- `{static}` and `{classifier}` underline a member, `{abstract}` sets it in italics. The
  visibility marks `+ - # ~` stay as written.
- Separator lines `--`, `..`, `==`, and `__` start a new compartment in written order; a title
  between them (`.. Getters ..`) is its first row, or rows.
- `class A {}` and `class A { x }` on one line are accepted.

## PCLS-4 Links

`A <|-- B`, `A *-- B`, `A o-- B`, `A --> B`, `A ..> B`, `A ..|> B`, `A -- B`, `A .. B`, and the
crow's feet `|o`, `||`, `}o`, `}|` (and their mirrors) draw an edge with that head at each end.
Dots are a dotted line. Two dashes are one rank; one dash (`A -> B`) keeps both ends in a rank,
and each further dash adds a rank. `-up->`, `-down->`, `-left->`, and `-right->` (or `u`, `d`,
`l`, `r`) set the direction: the target of a link in a rank is right of the source, or left of it
with `-left->` (LAYOUT-5). `-[#color,dashed]->` sets the color and stroke (`dashed`, `dotted`,
`bold`, `hidden`, `thickness=N`), and `norank` stops the link from ranking its ends. Quoted labels
beside each end (`A "1" *-- "many" B`) are multiplicities, and `: text` labels the edge. After the
second end, in any order, are an inline style (PSKIN-4), the `[[url]]` of the connection (PUML-7),
and `<<stereotype>>`s, which are read and not drawn; other text there is an error. A name
not declared yet is a new class, but `A::member` where `A` is a class and `A::member` is not
one joins `A`, at the row of that member in a left-right diagram. An
association class (`(A, B) .. C`, or `C .. (A, B)`) joins a point on the last link between `A` and
`B`, which is split there; without one, the two are joined by a line. The balls `()` and `0` at an
end (`A --() B`) are a hollow circle, `+` is a circle with a plus, and `#` a hollow square; sockets
are a warning. Tests: `square_and_containment_ends`, `interface_sockets_are_read_not_drawn` in
`plantuml/link.rs`.

## PCLS-5 Objects and maps

`object o` has one compartment of fields (`name = value`); every row is a field, one with `(`
included. `map M { key => value }` has one compartment of two-column rows; `key *-> Target` is
a row with a link to `Target`, and `M::key` in a link names the row (PCLS-4).

## PCLS-6 Packages

`package`, `namespace`, and the package styles `rectangle`, `folder`, `frame`, `cloud`, `node`,
`database`, and `card` with a `{` body draw a titled cluster around the classes declared in it;
packages nest. After the name, in any order, are a `#color` that fills it (PSKIN-4),
`<<stereotype>>`s for the settings (PSKIN-6), a `[[url]]`, and `$tag`s (PCLS-10); any other word is a
warning. A link may name a package. `together {` groups classes with no cluster.

## PCLS-7 Hiding

`hide empty members` (or `fields`, `attributes`, `methods`) drops empty compartments; `hide
members`, `hide fields`, and `hide methods` drop the compartments; `hide stereotype` drops the
stereotypes; `show` turns each back on. `hide circle` is accepted (spots are not drawn).

Before these words may be what they are for: a class (`show Foo methods`), the classes of a keyword
(`hide interface fields`, `abstract` too), or those of a stereotype (`hide <<Entity>> members`). Of
the lines that are for a class the last one holds. `public`, `private`, `protected`, and `package`
before `members`, `fields`, or `methods` hide the rows with that mark (`hide private members`,
`hide Foo protected methods`). In a body with separators, whose compartments mix both, `hide fields`
or `hide methods` alone changes nothing. Tests: `hides_parts_of_classes` in
`crates/sirene-core/src/plantuml/hide.rs`.

## PCLS-8 Notes

`note left|right|top|bottom of A : text`, or a block to `end note`, or in `{` and `}`, attaches a
note to `A`, a class (`A::member` too) or a package; without `of`, it attaches to the last class
declared. `note "text" as N` (or `note as N` and a block) is a note of its own that links can name.
`note on link` adds its text to the last link's label; its color is a warning.

Before the `:` or the block, in any order, are a `#color` (PSKIN-4) that fills the note
(`Note::styles`), over `skinparam noteBackgroundColor`; `<<stereotype>>`s, for the settings by
stereotype (PSKIN-6); `$tag`s; and a `[[url]]`, a warning. `hide` and `remove` lines (PCLS-10) name a
note of its own by its tags and stereotypes. Other text there is an error, and the lines of the block
are still the note's. Tests: `notes_on_packages`; `notes_have_decor_in_any_order`, `note_targets`, and
`text_in_a_note_statement_that_is_not_read_is_an_error` in `lines.rs`;
`stereotypes_of_notes_have_settings` in `skin.rs`.

## PCLS-9 Diagnostics

A line that is not a class statement, a `}` with no open body, and an unclosed body or package
are errors. Settings that are not drawn are warnings, as in PACT-9.

## PCLS-10 Leaving out elements

`hide WHAT` and `remove WHAT` leave elements out of a class, use case, component, or deployment
diagram, with their links and notes; `show WHAT` undoes a `hide`, and `restore WHAT` a `remove`.
WHAT is:

- a name, with `*` for any text (`hide Foo`, `remove test.*`), or `*` alone for all;
- a tag, `$tag`, which declarations and notes take after the name (`class Foo $draft`, `[API] $v2`,
  `note as N $draft`);
- a stereotype, `<<Entity>>`, in any case;
- `@unlinked`, the elements that no visible link or note joins to one that another line does not
  leave out.

Of the lines of a pair that name an element, or a container it is in, the last one holds, wherever
the element is declared; `remove *` and then `restore $v2` draws only what has the tag. A container
is left out when a line names it and nothing in it is restored, or when all it had is left out.
PlantUML keeps the space of a hidden element empty; here `hide` and `remove` do the same. A name that
no element has is a warning. At most 100 names with a `*` are read, each being tried on every
element; past that, a warning. `plantuml/hide.rs`; tests: `leaves_out_elements` and the others there.
