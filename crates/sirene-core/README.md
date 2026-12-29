# sirene-core

Diagram parsing, layout, and rendering for [sirene](https://github.com/jaemk/sirene): Mermaid,
Graphviz DOT, and PlantUML sources read into lossless syntax trees with diagnostics, diagram
models, layouts, and output as ASCII, SVG, or (with the `png` and `pdf` features) PNG and PDF. It
renders files without the `sirene` CLI, with the same output.

```rust
use std::path::Path;
use sirene_core::ascii::Options;
use sirene_core::diagram::{self, Lang};
use sirene_core::scene::Theme;
# fn main() -> sirene_core::Result<()> {

let path = Path::new("login.mmd");
# let dir = std::env::temp_dir().join(format!("sirene-readme-{}", std::process::id()));
# std::fs::create_dir_all(&dir).unwrap();
# let path = &dir.join(path);
# std::fs::write(path, "flowchart LR\n  A[Start] --> B{Ok?} -->|yes| C[Done]\n").unwrap();
// UTF-8 of at most 64 MiB, with errors naming the file.
let src = &sirene_core::source::read(path)?;
// The extension picks DOT (`.dot`, `.gv`), PlantUML (`.puml`, ...), or one formula (`.tex`);
// otherwise the source's header picks the diagram type.
let lowered = diagram::lower_as(src, Lang::of_path(path));
for d in &lowered.diagnostics {
    let (line, col) = d.line_col(src);
    eprintln!("{line}:{col}: {}", d.message);
}

// What `sirene ascii`, `sirene svg`, and `sirene png` write (`Options::UNICODE` is `sirene text`).
let text = lowered.ascii(&Options::default())?;
assert!(text.contains("Start"));
let svg = lowered.svg(&Theme::LIGHT)?;
assert!(svg.starts_with("<svg"));
#[cfg(feature = "png")]
{
    use sirene_core::scene::png;
    let png = lowered.png(&Theme::LIGHT, &png::Options::default())?;
    assert!(png.starts_with(b"\x89PNG"));
}

// Each diagram block and formula of a Markdown file.
let md = "# Notes\n\n```dot\ndigraph { a -> b }\n```\n\nand $x^2$\n";
for part in sirene_core::markdown::parts(md) {
    assert!(part.lower().svg(&Theme::DARK)?.contains("<svg"));
}
# std::fs::remove_dir_all(&dir).unwrap();
# Ok(())
# }
```

- Reading never fails: problems are `Diagnostic`s with byte ranges (`Diagnostic::line_col` gives
  1-based positions, `diagnostic::LineIndex` many of them). The diagram is still drawn.
- `diagram::lower_in` also reads the files a PlantUML source includes, from a directory you name,
  and lists them in `Lowered::files`. `lower` and `lower_as` read no files.
- A Visio `.vsdx` is bytes: `diagram::lower_bytes` reads one, or any text source.
- A diagram's own `theme` and `themeVariables` apply over the theme passed in.
- `Lowered::scene` gives the display list for other renderers, with text measured by any
  `scene::TextMetrics`.
- `scene::png` (feature `png`) writes PNGs with embedded Noto Sans faces, so images are the same
  on every machine. `scene::pdf` (feature `pdf`) writes PDFs with the same fonts.
- `flowchart::parse(src).lower()` gives a flowchart's model with the source range of each part, and
  `flowchart::edit` turns changes to the diagram into minimal source edits.
- Rendering returns `sirene_core::Result`. Errors retain typed causes through
  `std::error::Error::source()`; use `error.report()` to display the full causal chain.

Features:

- `math` (default): formulas are typeset with embedded KaTeX fonts. Without it a formula is
  drawn as its source, with a warning.
- `png`: `Lowered::png`, `Lowered::svg_with_font`, `Lowered::png_with_font`, `scene::png`, and
  `scene::font` (fonts from files or the system).
- `pdf`: `Lowered::pdf`, `Lowered::pdf_with_font`, and `scene::pdf`; turns on `png`.

The documented API is the crate root and the `ascii`, `diagnostic`, `diagram`, `error`,
`flowchart`, `highlight`, `ide`, `markdown`, `scene`, `source`, and `theme` modules. Modules
hidden from these docs (each diagram type's parser and model, layout, math typesetting), and
`ascii`'s per-diagram renderers and `scene`'s per-diagram painters, are shared with sirene's
editor and tests and are not covered by semver. Types that grow with new syntax are
`#[non_exhaustive]`, so new diagram types, variants, and fields are not breaking changes:
`Kind`, `Lang`, `Diagram`, `Severity`, `highlight::Class`, the `flowchart` model, the `markdown`
parts, the `scene` display list and `Theme`, and the `ascii` and `png` options. Match them with a `_` arm or `..`,
and build them with their constructors (`Scene::new`, `Element::new`, `Primitive::path`,
`Primitive::text`, `Options::new`) or from a value such as `Theme::LIGHT` with fields set.

The behavior is specified in the repository's `spec/` directory.
