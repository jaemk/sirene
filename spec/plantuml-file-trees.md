# PlantUML File Trees

PlantUML `@startfiles` documents (PUML-2), lowered to the tree view model (MTREEV-2)
(`sirene_core::plantuml`). Reference: <https://plantuml.com/files>. Tests: unit tests in
`crates/sirene-core/src/plantuml/files.rs`, and the fixtures `files.puml` and
`errors/files.puml` with `crates/sirene-core/tests/plantuml.rs`.

## PFILES-1 Paths

Each line is a path from the root, `/a/b.txt` (or `~/a/b.txt`), or a name under the nearest
line above it that starts further left. Its directories are made as needed, once each, in the
order first named; a path ending in `/` is a directory, and a name that later has entries
under it becomes one. Entries are drawn with folder and file icons.

A name's place is its column, after spaces, tabs (which stop every four columns), and the
branches `tree` draws: `├── `, `│   `, their heavy forms, `|-- `, and `` `-- ``, and Windows'
`├───`, `+---`, `\---`, `|`, and `¦`, whose directories have no space before their names. The
`.` or `C:.` line, the count of files, and the volume lines that `tree` prints are not entries.

A name may be in double quotes. After it, `:::highlight`, `icon(name)`, and `## text` are read
as in tree views (MTREEV-1). A `<<stereotype>>`, a `#color`, an icon with no such name, and
`[icon PATTERN ICON]` lines are warnings. A setting's keyword followed by `.`, `/`, `-`, or `_`
is a name (`header.h`).

`title` and the other decorations are drawn around the tree (PCOM-1), and the shared settings
apply (PUML-4).

## PFILES-2 Notes

`<note>` ... `</note>` describes the path before it: its lines, joined by spaces, are the
entry's description, drawn beside it.

## PFILES-3 Diagnostics

A branch with no name, text after a name that is no annotation, a note before any path, and a
`<note>` with no `</note>` are errors.
