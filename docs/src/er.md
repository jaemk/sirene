# ER diagrams

sirene draws Mermaid entity relationship diagrams (`erDiagram`) with the same layout, themes, and
outputs as flowcharts:

```mermaid
erDiagram
  CUSTOMER ||--o{ ORDER : places
  ORDER {
    int id PK
    string status
  }
```

In the editor the drawing side takes adding, renaming, connecting, and deleting entities and
relationships, and setting cardinalities.

## What is read

| Syntax | Drawn as |
|---|---|
| `A`, `"Quoted name"`, `A[Alias]`, `A["Alias"]` | a box titled with the name or alias |
| `A { type name PK, FK "comment" }` | one row per attribute, in columns of type, name, keys, and comment |
| `\|o`, `\|\|`, `}o`, `}\|` (`o\|`, `o{`, `\|{` mean the same, on either side) | zero or one, exactly one, zero or more, one or more |
| `1` for `\|\|`, as in `A 1--o{ B` | the same, exactly one |
| `u--o{` | a filled diamond at the left entity, a parent |
| `--` | a solid line (identifying) |
| `..`, `.-`, `-.` | a dotted line (non-identifying) |
| `one or more to zero or many`, `only one optionally to 1+`, ... | the same, in words; `optionally to` is dotted |
| `A \|\|--o{ B : label` | the label in the middle; it may be quoted |
| `List~T~` in a type | `List<T>`; a type in backticks may hold spaces |
| `subgraph name`, `subgraph id [Title]` ... `end` | a box around the entities named in it, nested freely, with its own `direction`; a relationship may name a subgraph |
| `direction`, `classDef`, `class A,B name,name`, `A:::name,name`, `style` | as in flowcharts |

An edge runs from the left entity to the right one. In ASCII the markers are `?` (zero or one),
`1` (exactly one), `*` (zero or more), and `+` (one or more), next to the entity.

## Not drawn

These are warnings, and the rest of the diagram is drawn: styling of an entity that does not
exist, a relationship between a subgraph and an entity inside it, and an entity named in a second
subgraph (it stays in the first).
