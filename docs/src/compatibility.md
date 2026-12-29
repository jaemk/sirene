# Compatibility

sirene follows [semantic versioning](https://semver.org) from 1.0. The binary, `sirene-core`, and
`@jaemk/sirene` share one version number. A breaking change to anything in the first list is a
major release.

Covered:

- The commands and options of `sirene`, its exit statuses, the names of the files it writes, the
  `NAME:LINE:COL: SEVERITY: MESSAGE` form of a diagnostic (`NAME: SEVERITY: MESSAGE` for one with no
  place in the text, as in a Visio drawing), and the fields of `check --json`. A new field is a minor release.
- The documented API of [`sirene-core`](library.md). Types that grow with new syntax are
  `#[non_exhaustive]`, so a new diagram kind, variant, or field is a minor release. CI checks the
  API against the last release with `cargo semver-checks`.
- `SireneWasm.load`, and `render`, `renderAll`, `highlight`, and `complete` with the options and
  results in the [JavaScript reference](embedding.md#reference).
- The file extensions and Markdown block names each language is read from.
- The keys of the [settings file](settings.md) and the values they take.

Not covered, and can change in any release:

- The drawing of a diagram: its layout, sizes, colors, and the SVG elements, PNG and PDF
  bytes, or characters it is made of. Compare drawings by eye, or pin a version, rather than comparing
  output across versions.
- Which sources get an error or a warning, and the wording. Mermaid, PlantUML, and Graphviz change
  their languages, and sirene follows them.
- `sirene-core`'s `#[doc(hidden)]` items, the models in `Diagram`'s variants other than `Graph`,
  and the `sirene-gui` crate, which only the binary uses.
- The exports of `sirene.wasm` itself, which the JavaScript library calls.
- Log output (`-v`, `SIRENE_LOG`), and the text of `--help`.
- The editor's menus, keys, and window, and its [state file](settings.md#state).

A higher minimum Rust version (`rust-version` in `Cargo.toml`) is a minor release.
