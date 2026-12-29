# Workspace

Cargo workspace layout, toolchain, CI, and the coverage gate.

## WORKSP-1

The repository root is a virtual Cargo workspace. The three published crates live under
`crates/`:

- `sirene-core`: parsing, diagram model, layout, ASCII and display-list drawing, SVG. No GUI or
  terminal dependencies.
- `sirene-gui`: the GPUI Kit editor (`gui-shell.md`, `wysiwyg-editing.md`). Only paints
  display lists; no layout or drawing logic.
- `sirene`: the `sirene` binary (CLI entrypoint and GUI launcher).

Two more members are not published: `xtask/` holds packaging and release-signing tasks, and
`wasm/` (`sirene-wasm`) exports `sirene-core` rendering to JavaScript on WebAssembly
(WORKSP-11).

## WORKSP-2

Shared package metadata, lints, and dependency versions are declared once in the root
`Cargo.toml` (`[workspace.package]`, `[workspace.lints]`, `[workspace.dependencies]`) and
inherited by members.

## WORKSP-3

`unsafe_code` is forbidden workspace-wide, except in `sirene-wasm`, which denies it and allows it
on each `#[unsafe(no_mangle)]` export alone; the exports' bodies are safe code. Clippy warnings
fail CI.

## WORKSP-4

`rust-toolchain.toml` pins the development toolchain to Rust `1.100.1`, with `rustfmt`, `clippy`,
and `llvm-tools-preview`. This is separate from the workspace's minimum supported Rust version,
`rust-version = "1.100"`, the newest minimum any locked dependency declares (from GPUI Kit's
tree). `sirene-core` does not use GPUI and declares its own, `1.92`. The `rust-version` job of CI
checks `sirene-core`, with all its features, on the version its manifest names.

## WORKSP-5

`scripts/ci.sh` runs the full local check: `cargo fmt --check`, `cargo clippy` with
`-D warnings` on all targets, `cargo test --workspace`, and the coverage gate. CI runs the same
script.

## WORKSP-6

The coverage gate is `cargo llvm-cov --workspace` with a minimum line coverage of 95%. A build
that drops below the threshold fails.

## WORKSP-7

CI (GitHub Actions) runs on pushes to `main` and on pull requests, on both `ubuntu-24.04` and
`macos-15` (pinned, as in the release workflow). On Linux, gpui needs the XCB, xkbcommon, Wayland, fontconfig, and Vulkan
development packages installed first. An `audit` job runs `cargo audit` against `Cargo.lock` on
the same triggers and weekly, with the ignores in `.cargo/audit.toml`.

## WORKSP-8 Releases

Merging a version bump to `main` is the release. Between releases `main` carries the next
patch's `-dev` version. To release, set the version (`[workspace.package]` and the
`[workspace.dependencies]` pins) to a stable `X.Y.Z` and add a `## [X.Y.Z]` section to
`CHANGELOG.md`. `.github/workflows/release.yml` runs on every push to `main` (and by hand from
`main`, to re-run a release that failed partway; every step is idempotent; any other ref skips;
a re-run of a version whose `vX.Y.Z` tag exists fails in `decide` unless `main` is at the
tagged commit):

1. `decide`: `bin/check-versions.sh` requires every publishable member to carry the root
   version, every dependency between publishable members to pin exactly that member's version,
   and no stable crate to depend on a pre-release. A `-dev`
   version, or one whose `vX.Y.Z` GitHub release exists, ends the run there. A release also
   needs its changelog section (`bin/changelog-section.sh`).
2. `ci` (Linux) and `ci-macos` run `scripts/ci.sh`; `audit` runs the RustSec scan, with the
   advisories `.cargo/audit.toml` ignores and why.
3. `build`, after all three: one `sirene-X.Y.Z-TARGET.tar.gz` (holding `sirene`) per target,
   built with `cargo auditable` and the pinned toolchain (WORKSP-9), the gnu ones in a container
   with an older glibc (`bin/linux-build.sh`, LINUXP-6). The macOS and gnu legs also
   run `cargo package --workspace`, which build-checks each crate against the packaged crates
   before it. `sign`, in the `signing` environment, builds `xtask` in a step without the key,
   then signs each tarball with `target/release/xtask sign` (UPDATE-5; the key is never in the
   environment of a compile) and gives the signed tarballs a build provenance attestation. `app` builds the
   universal `Sirene.app` zip and cask (MACOSP-6). `wasm` builds `sirene-wasm-X.Y.Z.tar.gz`
   (WORKSP-11) and attests it; it is not signed, as nothing updates from it. It also packs the
   `@jaemk/sirene` npm package from the same files (`bin/npm-package.sh`). `linux`, after
   `build`, packages each GNU binary and attests the RPM, AppImage, and AppImage runtime
   source archive (LINUXP-6). The Linux packaging workflow exercises the same commands
   on pull requests (LINUXP-7).
4. `release`: creates the `vX.Y.Z` tag on the released commit and its GitHub release, with the
   changelog section as notes and the tarballs, the zip, the Linux packages, the AppImage
   runtime source archives, the cask, and `SHA256SUMS` as assets. The checksum file covers the
   tarballs, zip, RPMs, AppImages, and runtime source archives.
5. `publish`, in the `release` environment (approval required): `bin/publish.sh` publishes
   `sirene-core`, `sirene-gui`, then `sirene` with `--no-verify` (step 3 verified them, and a
   build here would run every build script with the token in its environment), treating an
   already-published version as a skip and any other failure as fatal. Then
   `bin/npm-publish.sh` publishes `@jaemk/sirene` `X.Y.Z` with provenance, skipping a version
   already on npm. Last, one commit to `main` writes `Formula/sirene.rb`
   (`bin/update-formula.sh`), `Casks/sirene.rb`, and, if `main` is still on `X.Y.Z`, the next
   `-dev` version (`bin/bump-dev.sh`); it comes after every publish because a dispatched re-run
   finds nothing to release once `main` is on `-dev`. A failure inside `publish` is retried with
   "Re-run failed jobs" on the same run.

crates.io authentication is trusted publishing (`rust-lang/crates-io-auth-action`) only, and so
is npm's: the `@jaemk/sirene` trusted publisher names `release.yml` and the `release`
environment, the package disallows token publishing, and no npm token exists.
Tests: `xtask/tests/release_scripts.rs`.

## WORKSP-9 Binaries

Each release carries `sirene` for `aarch64-apple-darwin`, `x86_64-apple-darwin`,
`aarch64-unknown-linux-gnu`, and `x86_64-unknown-linux-gnu`, which include the GUI, and for
`aarch64-unknown-linux-musl` and `x86_64-unknown-linux-musl`, which are statically linked and
built without it (`--no-default-features`, CLI-7).

The repository is a Homebrew tap. `Formula/sirene.rb` installs the macOS and gnu binaries,
with the man page and the bash, zsh, and fish completions each tarball carries (CLI-20);
`Casks/sirene.rb` installs `Sirene.app` (MACOSP-5). The gnu binaries are also packed as an
`.rpm` and an AppImage for each architecture. Both packages use the same GNU executable
and require glibc 2.35 or later (`spec/linux-packaging.md`).

`bin/install.sh` installs the binary for the host into `SIRENE_INSTALL_DIR` (default
`~/.local/bin`): the latest release unless `SIRENE_VERSION` is set (a leading `v` is dropped),
and the musl build on Linux unless `SIRENE_TARGET` names another. If a release has no musl
build (its `SHA256SUMS` lists none) and `SIRENE_TARGET` is unset, Linux uses the gnu build; a
failed download of a listed build is an error. A signal ends the script through its cleanup. It
refuses an unsupported OS or architecture before any request, and a tarball
whose checksum is not in `SHA256SUMS` or does not match. When `gh` is present it checks the
build provenance attestation, reporting but not failing on a mismatch.
The verified executable is copied to an exclusively created temporary file in the install
directory, made executable, then renamed over `sirene`. Failed staging leaves the old binary
unchanged; the temporary file is cleaned up. A destination symlink is replaced without writing
through it. A directory destination, including a symlink to a directory, is refused rather than
installing a nested `sirene/sirene`.

## WORKSP-10 Library rendering

`sirene-core` renders a diagram without the CLI. `source::read` reads a file as UTF-8 of at
most 64 MiB (`source::MAX_INPUT`), naming UTF-16 or the first invalid byte otherwise; the CLI
and the editor read files and stdin through it. `diagram::lower_as` reads a source, with
`Lang::of_path` picking DOT, PlantUML, LaTeX, or Visio from a file extension; `lower_bytes` reads
one that may be a Visio package, and `lower_in` also reads the files a PlantUML source includes,
from a directory, and lists them in `Lowered::files` (PPRE-6). `Lowered::kind` is the diagram
type read; for a source that is not read (a Visio package given as text, text that is not UTF-8)
it is its language's. `Lowered::ascii`, `Lowered::svg`, `Lowered::png` (feature `png`), and
`Lowered::pdf` (feature `pdf`) apply the diagram's own theme settings over the given theme and
return what `sirene ascii` (`sirene text` with `Options::UNICODE`), `sirene svg`, `sirene png`,
and `sirene pdf` write for the same file and options. `Lowered::png` takes `png::Options`: a
`Quality`, drawn at its own scale shrunk to fit, or at the exact `scale` given.
`markdown::parts` finds a Markdown file's diagram blocks and formulas (MARKDO-5), and
`markdown::diagram_blocks` the diagram blocks alone; `Part::lower` lowers either. Choosing output
paths and Markdown image links stay in the CLI.

## WORKSP-11 WebAssembly

`sirene-core`, with or without `png`, builds for `wasm32-unknown-unknown` and renders there.
That target has no clock: phase timings and layout timing logs are skipped, and a gantt chart
read through `diagram::lower` is read at the Unix epoch (`gantt::Parse::lower_at` takes the
date).

`sirene-wasm` builds `sirene-core` for the target as a module with no imports. JavaScript writes
source into its memory (`input(len)` returns where; UTF-8, or a Visio package's bytes), calls
`render(format, lang, theme)` (SVG, ASCII, text, or PNG with feature `png`; detected, Mermaid,
DOT, PlantUML, LaTeX, or Visio; light or dark), and reads the drawing or an error message, and the diagnostics as a JSON array with 1-based
line and column, the column in UTF-16 code units, as JavaScript counts a string, and not
counting a leading byte order mark (`output_ptr`/`output_len`,
`diagnostics_ptr`/`diagnostics_len`). `font(len)` and
`set_font_size(px)` choose the font family named in a drawn SVG and its text size (empty and 0
keep the defaults), `background(len)` a CSS color to draw on (empty keeps the theme's), and
`set_page(page)` the page of a Visio drawing, from 0; `page_count()` is how many the last source
has. `highlight(lang)` writes the source's spans as a JSON array of
`[start, end, class]`, offsets in UTF-16 code units (`highlight_ptr`/`highlight_len`), and
`complete(lang, offset)` the completions (LSP-9). A panic traps;
`docs/assets/sirene-wasm.js`, the loader, then starts a new instance for the next call. The
`wasm` cargo profile builds it small, without `png`, for the docs site and releases.

The loader is a plain script that sets `globalThis.SireneWasm`, and `module.exports` under
CommonJS. `load` compiles the module from
its bytes, a fetch `Response` (or anything with its `arrayBuffer`), or a promise of either (a
failed fetch is an error naming the URL and status). `render(source, {format, lang, theme, page,
background, font, fontSize})` returns `{ok, output, error, diagnostics, pages}`, in theme `light` by
default; an unknown name, a size outside 4 to 200, or a page that is not a whole number from 0
throws, and an unknown color or a page past the last is the `error`. `pages` is 1 for a source
that is not a Visio drawing, and 0 for one that could not be read or that crashed the module.
`renderAll(scope, {theme, background, font, fontSize})` replaces each `<pre><code class="language-X">` (X
one of `mermaid`, `plantuml`, `puml`, `dot`, `graphviz`), `<pre class="mermaid">`, and
`<div class="mermaid">` under `scope` with an `<img class="sirene-diagram">` of its SVG as a
`data:` URL, theme `light` by default; a block it cannot draw stays, with the error in
`data-sirene-error`. It returns `{drawn, failed}`.

Each release attaches `sirene-wasm-X.Y.Z.tar.gz` (WORKSP-8): a `sirene-wasm-X.Y.Z/` directory
with `sirene.wasm` (the `wasm` profile), `sirene-wasm.js`, its TypeScript types
`sirene-wasm.d.ts` (`wasm/npm/sirene-wasm.d.ts`), `LICENSE-MIT`, `LICENSE-APACHE`, and
`THIRD-PARTY-NOTICES`. `examples/web/index.html` is a page that draws its blocks with them.
The `@jaemk/sirene` npm package (`wasm/npm/`, version `X.Y.Z`) holds the same six files, with
`sirene-wasm.js` as its main entry and `sirene.wasm` exported as `@jaemk/sirene/sirene.wasm`.

CI's `wasm` job builds `sirene-wasm` with `png` for the target and runs `scripts/wasm-test.mjs`
under Node: through the loader, it renders each file in `examples/` and a gantt chart as SVG,
ASCII, and PNG, requires no error diagnostics, checks a diagnostic's line, and checks that the
types name every method, language, format, and theme of the loader. Any failure fails the job.

The docs site (`.github/workflows/pages.yml`) serves the module as `wasm/sirene.wasm`.
`docs/assets/custom.js` fetches it on first use: an `edit` button on each sample `samples.py`
draws swaps the code block for an editor and redraws the drawing and `sirene text` output as it
changes, showing the first diagnostics; the playground page does the same for Mermaid,
PlantUML, or DOT, keeping the language and source in the URL fragment (`#lang:base64url`).

## WORKSP-12 API compatibility

CI's `semver` job runs `cargo semver-checks` on `sirene-core` with all features, against its
latest crates.io release, on pull requests and pushes to `main`. A change that breaks the API
bumps the workspace `-dev` version to the next minor (`0.5.1-dev` to `0.6.0-dev`; a major once
past 1.0) in the same change, which the check accepts. `sirene-gui` and `sirene` are not checked:
`sirene-gui` exports only `run`, which the binary calls, and its window tests are unit tests
(`crates/sirene-gui/src/window_tests/`).

`sirene-core`'s documented API is the crate root and its `ascii`, `diagnostic`, `diagram`,
`error`, `flowchart`, `highlight`, `ide`, `markdown`, `scene`, `source`, and `theme` modules.
The other modules, `ascii`'s per-diagram renderers (`ascii::render`, a flowchart's, included) and
`ascii::CONFIG`, and `scene`'s per-diagram painters are `#[doc(hidden)]`: public for
`sirene-gui`, `sirene-wasm`, and the tests, and outside the semver check. docs.rs builds the reference with all features
(`[package.metadata.docs.rs]`), each feature-gated item marked with its feature; the README
names the `math`, `png`, and `pdf` features. Items of the documented modules that only sirene's other
crates use, or whose types come from a crate before 1.0 (`flowchart::Parse::syntax`), are hidden
the same way.

Types that grow with new syntax or options are `#[non_exhaustive]`: `Kind`, `Lang`,
`Diagram`, `Lowered`, `Severity`, `Diagnostic`, `highlight::Class`, `markdown`'s
`Block`, `MathBlock`, `MathKind`, and `Part`, `theme::ThemeConfig`, `ide`'s types, the types of
the `flowchart` model, `scene`'s display list and `Theme`, and the `ascii` and `scene::png`
options. Those a caller builds have a constructor or a value to start from. `Segment`,
`Direction`, `Compass`, `Align`, `Style`, `edit::Line` and `edit::TextEdit`, the fields of
`Click`'s variants, and the geometry types are closed: a renderer cannot leave out a segment it
does not know. Options are passed by reference, so they can gain fields that are not `Copy`.
Tests: `crates/sirene-core/tests/root_api.rs`.
