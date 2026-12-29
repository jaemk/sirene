# Parser fuzzing (LANGS-11)

`parser` is a libFuzzer target. Its first input byte selects one of the 34 public diagram
parsers; the rest is decoded as UTF-8 with invalid sequences replaced. It prepends that parser's
header, checks that its syntax tree retains the source (accounting for lone-CR normalization in
flowchart and PlantUML), checks all diagnostic ranges and UTF-8 boundaries, and invokes diagram
detection and lowering. The target rejects inputs over 4096 bytes. The corpus has a seed for
each parser and lone-CR cases. It does not exercise rendering or input bytes before UTF-8 decoding.

CI's `fuzz` job (`.github/workflows/ci.yml`) runs the same smoke test on every pull request.

`document` instead sends arbitrary complete UTF-8 documents through dispatch and lowering,
checking diagnostic ranges, theme ranges, and agreement with the standalone theme reader.
It also selects a forced language, mutates the grammar body under a known header, or checks
theme extraction and recovery from an unfinished directive. The known headers include aliases,
preambles, and LF, CRLF, and lone-CR line endings. Its corpus
includes frontmatter, BOMs, directives, and PlantUML embedded formats. Run it with a separate
corpus copy and `cargo +nightly fuzz run document /tmp/sirene-document-smoke -- -runs=1000
-seed=1 -max_len=4096`; failures are saved under `fuzz/artifacts/document/`.

`render` draws a document as `sirene svg`, `sirene text`, `sirene png`, and `sirene pdf` do:
lowering, layout, the scene, its SVG, the text drawing, the PNG, and the PDF. Its first byte
picks the language (detected, Mermaid, DOT, PlantUML, or LaTeX), with its high bit the dark theme
at font size 20, with both of bits 5 and 6 set a draft-quality PNG (PNG font metrics, then
resvg), and with only bit 6 set a PDF. It checks that the scene has a finite size and that the
SVG, PNG, and PDF are whole, and rejects inputs over 2048 bytes. A drawing whose SVG is over
128 KiB has no PNG or PDF, which take seconds per megabyte of text. Its corpus has a seed for each
docs diagram kind; failures are saved under `fuzz/artifacts/render/`.

`math` typesets arbitrary UTF-8 as LaTeX in display and text style and draws the result.
`asciimath` translates arbitrary UTF-8 from AsciiMath to TeX, then typesets and draws it. Both
check that error spans are on character boundaries. `visio` reads arbitrary bytes as a `.vsdx`
package and draws up to four pages, checking that the diagnostics stay bounded.

`ide` asks `sirene_core::ide` for completions, hover, references, the definition, and symbols
(LSP-1 to LSP-5). Its first byte picks the language (detected, Mermaid, DOT, PlantUML, LaTeX, or Markdown),
the next two the offset, which may fall inside a character or past the end, and the rest is the
source. It checks that every range is on character boundaries, that completions replace text
before the offset, and that the definition is the first reference; for Markdown, also that
diagnostics and highlighting spans are in the text and in order. CI seeds it with the
`document` corpus and its own Markdown seeds, whose first byte picks Markdown; failures are saved under `fuzz/artifacts/ide/`.

Install [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) and a Rust nightly toolchain, then
from the repository root run a bounded smoke test on a disposable corpus copy:

```sh
mkdir -p /tmp/sirene-fuzz-smoke
cp fuzz/corpus/parser/* /tmp/sirene-fuzz-smoke/
cargo +nightly fuzz run parser /tmp/sirene-fuzz-smoke -- -runs=1000 -seed=1 -max_len=4096
```

Use a fresh corpus directory for each seeded run. For a longer campaign, omit `-runs` and use a
persistent corpus directory; libFuzzer adds new inputs there. Failures are saved in
`fuzz/artifacts/parser/`. Reproduce with `cargo +nightly fuzz run parser PATH_TO_ARTIFACT`, and
turn confirmed issues into ordinary regression tests. `cargo fuzz` enables coverage
instrumentation and sanitizers; this target is separate from the regular workspace tests.

Run `bash scripts/parser-coverage.sh` with `cargo-llvm-cov` and the repository toolchain's
`llvm-tools-preview` component to measure source coverage from the parser properties and the
checked-in fuzz seeds. Pass the two corpus directories as positional arguments to measure a
campaign instead. The command writes `properties.json` and `fuzz.json` under
`target/parser-coverage/`. Fuzz coverage comes from replaying those inputs.

If cargo-fuzz is unavailable, on x86-64 Linux with nightly and cached dependencies this command
runs the target with coverage instrumentation (but without cargo-fuzz's sanitizers):

```sh
RUSTFLAGS='-Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=4 -Cllvm-args=-sanitizer-coverage-inline-8bit-counters -Cllvm-args=-sanitizer-coverage-pc-table' \
  cargo +nightly run --offline --manifest-path fuzz/Cargo.toml --target x86_64-unknown-linux-gnu --bin parser -- \
  /tmp/sirene-fuzz-smoke -runs=1000 -seed=1 -max_len=4096 -artifact_prefix=/tmp/
```
