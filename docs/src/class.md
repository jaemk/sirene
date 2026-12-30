# Class diagrams

sirene draws Mermaid class diagrams (`classDiagram` and `classDiagram-v2`) with the same layout,
themes, and outputs as flowcharts:

```mermaid
classDiagram
  class Shape {
    <<interface>>
    +area() double
  }
  class Circle {
    +double r
  }
  Shape <|.. Circle
```

In the editor the drawing side takes adding, renaming, connecting, and deleting classes and
relations, setting relation kinds, and adding and removing members.

## What is read

| Syntax | Drawn as |
|---|---|
| `class A`, `class A["Label"]`, `class List~T~` | a box titled `A`, `Label`, or `List<T>` (a label may run over several lines); generics nest (`List~List~int~~` is `List<List<int>>`) |
| ``class `Animal Class!` `` | a class name in backticks, which may hold spaces and punctuation |
| `class A { ... }`, `A : +int id` | members: attributes, then methods (a member with `(`) |
| `+make()$`, `+draw()*` | static members underlined, abstract ones italic |
| `<<interface>>` in a body, `class A <<interface>>`, or `<<interface>> A` | `«interface»` above the name |
| `<\|--`, `*--`, `o--`, `-->`, `--` | hollow triangle, filled diamond, hollow diamond, arrow, plain line |
| `..>`, `..\|>`, `..` | the same, dotted |
| `A --() B`, `A ()-- B` | a lollipop interface: a small hollow circle at the `()` end |
| `A "1" --> "*" B : label` | cardinalities beside each end, the label in the middle |
| `namespace N { ... }`, `namespace N["Label"] { ... }` | a box around the classes declared in it with `class` |
| `link A "url"`, `click A "url"`, `click A href "url" "tip"` | a [link](syntax.md#links) in SVG and PDF output, opened in a new tab unless it names a target |
| `callback A "fn"`, `click A call fn(args)` | nothing: callbacks are read and have no effect |
| `note for A "text"` | a note beside the class; `\n` or a line break in the text starts a line |
| `note "text"` | a note on its own |
| `direction`, `classDef`, `cssClass "A,B" name`, `A:::name`, `style` | as in flowcharts |

An edge runs from the left class to the right one, so in `Super <|-- Sub` the superclass is drawn
above. Space around the relation is optional (`Duck-->Egg`), except for an `o` end: write
`A o-- B` and `A --o B`.

In ASCII the markers are `△` (`^`), `◆` (`*`), and `◇` (`o`), pointing the way the triangle
does.

## Not drawn

These are warnings, and the rest of the diagram is drawn: styling or a link of a class that
does not exist, and a relation or `A : member` line inside a namespace (Mermaid rejects it).
