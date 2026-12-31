# Rust library

[`sirene-core`](https://crates.io/crates/sirene-core) reads, lays out, and draws diagrams
without the CLI, with the same output as `sirene ascii`, `sirene svg`, `sirene png`, and `sirene
pdf`. API reference: [docs.rs/sirene-core](https://docs.rs/sirene-core).

```toml
[dependencies]
sirene-core = { version = "0.16", features = ["png"] }  # `png` only for PNG output, `pdf` for PDF
```

Features: `math` (default) typesets formulas with embedded KaTeX fonts (without it a formula is
drawn as its source, with a warning); `png` adds `Lowered::png`, `Lowered::svg_with_font`,
`Lowered::png_with_font`, `scene::png`, and `scene::font`; `pdf` adds `Lowered::pdf`,
`Lowered::pdf_with_font`, and `scene::pdf`, and all that `png` does.

```rust
use std::path::Path;
use sirene_core::ascii::Options;
use sirene_core::diagram::{self, Lang};
use sirene_core::scene::{Theme, png};

fn main() -> sirene_core::Result<()> {
    let path = Path::new("login.mmd");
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
    println!("{}", lowered.ascii(&Options::default())?);
    let svg: String = lowered.svg(&Theme::LIGHT)?;
    let png: Vec<u8> = lowered.png(&Theme::DARK, &png::Options::default())?;

    // Each diagram block and formula of a Markdown file.
    let md = "# Notes\n\n```dot\ndigraph { a -> b }\n```\n\nand $x^2$\n";
    for part in sirene_core::markdown::parts(md) {
        let svg = part.lower().svg(&Theme::DARK)?;
    }
    Ok(())
}
```

- Reading never fails: problems are `Diagnostic`s with byte ranges and a `Severity` (an error
  is what Mermaid would refuse to draw). The diagram is still drawn. `diagnostic::LineIndex`
  finds the lines and columns of many diagnostics in one pass, columns in characters
  (`line_col`) or UTF-16 code units (`line_col_utf16`); a leading byte order mark is not
  counted.
- `lower` and `lower_as` read no files. `diagram::lower_in(src, lang, dir)` also reads the files a
  PlantUML source includes, from the directory `dir`, and lists them in `Lowered::files`.
- `png::Options` is a `Quality`, `Fine` by default, drawn at its own scale, or smaller for a
  drawing too large for one image; `with_scale` sets an exact scale.
- A Visio `.vsdx` is bytes, not text: `diagram::lower_bytes(&bytes, Lang::of_path(path))` reads
  it, and `Lowered::page_count` and `Lowered::with_page` (from 0) pick the page to draw. Its
  diagnostics have empty ranges.
- A diagram's own `theme` and `themeVariables` apply over the theme passed in.
- `Lowered::scene` gives the display list for other renderers, with text measured by any
  `scene::TextMetrics`. `Scene::links` has the URLs as the source writes them, also those
  `svg` leaves out, such as `javascript:...`; check them before use.
- `scene::png` (feature `png`) draws text with embedded Noto Sans faces, so images are the same
  on every machine. Characters those lack are drawn in an installed font;
  `scene::png::missing_glyphs` lists the ones no font has.
- `flowchart::parse(src).lower()` gives a flowchart's model with the source range of each part, and
  `flowchart::edit` turns changes to the diagram into minimal source edits; the editor uses them.
- `ide` answers an editor's questions about a source: `complete`, `hover`, `definition`,
  `references`, `rename`, and `symbols`, with byte offsets; `ide::markdown` does the same for the
  diagram blocks and formulas of a Markdown text, and gives their diagnostics. `sirene lsp` and the GUI's source pane use them.
- Types that grow with new syntax are `#[non_exhaustive]`: match them with a `_` arm or `..`, and
  build them with their constructors (`Scene::new`, `Primitive::text`, `Options::new`) or from a
  value such as `Theme::LIGHT` with fields set.
- Errors are `sirene_core::Error`; `error.report()` formats the full chain of causes.
- `sirene-core` builds for `wasm32-unknown-unknown`. For web pages, use the prebuilt module
  instead: see [JavaScript library](embedding.md).
