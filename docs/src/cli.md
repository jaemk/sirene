# Command line

```
sirene [FILE...]              open each FILE in the editor, or a new document
sirene ascii [FILE|-]         print a diagram, or a Markdown file's diagrams, as ASCII text
sirene text [FILE|-]          the same, with box-drawing characters
sirene svg [FILE|DIR|-]       print or write SVG
sirene png [FILE|DIR|-]       write PNG
sirene pdf [FILE|DIR|-]       write PDF
sirene check [FILE|DIR|-]...  print diagnostics only
sirene lsp                    serve the Language Server Protocol to another editor
sirene completions SHELL      print a shell completion script
sirene update                 replace sirene with the latest release
```

Only `sirene [FILE...]` opens a window; the commands work in a build without the GUI. `svg`, `png`,
`pdf`, `ascii`, `text`, and `check` read stdin with `-`; all but `check` also read it with no FILE.

## Languages

A diagram's language comes from its file extension (`.mmd` and `.mermaid` Mermaid, `.dot` and
`.gv` [Graphviz DOT](dot.md), `.puml`, `.plantuml`, `.pu`, and `.iuml` [PlantUML](plantuml.md))
or its Markdown block's name (`mermaid`, `dot`, `graphviz`, `plantuml`, `puml`). Stdin and other
files are DOT when they start with a DOT graph header, PlantUML when they have an `@start` line,
and Mermaid otherwise. `--lang mermaid|dot|plantuml|latex|visio`, before or after the command, reads
every diagram as that language (`graphviz`, `puml`, `tex`, and `vsdx` also work):

```
printf 'digraph { a -> b }\n' | sirene ascii --lang dot
```

A `.tex` or `.latex` file (or `--lang latex`, also spelled `tex`) is one formula; see
[LaTeX formulas](#latex-formulas). Directories do not pick up `.tex` files.

A `.vsdx` file (or `--lang visio`) is a [Visio drawing](visio.md): `svg`, `png`, and `pdf` write each
page, or one with `--page N`; `ascii` and `text` are refused. `--page` is for Visio drawings
only; with a Markdown file it is a usage error.

## Opening files

`sirene a.mmd b.mmd` opens a window for each file; `sirene` alone opens a new document with a
starter flowchart. A FILE named like a command needs a path prefix (`sirene ./ascii`). A FILE that
does not exist and looks like a mistyped command, or is a bare word before other files, is
refused:

```
$ sirene acsii
error: no file or command named 'acsii'; did you mean 'sirene ascii'? (to open a new file with that name, use './acsii')
```

This exits with status 2, and no window opens.

## `sirene ascii` and `sirene text`

`ascii` prints the diagram with printable ASCII only (`+`, `-`, `|`, `>`), which lines up in any
font. `text` prints it with box-drawing characters (`┌`, `─`, `►`), which most terminals draw
well. They take the same options, and `--charset ascii|unicode|unicode-math` overrides the
default of either, so `ascii --charset unicode` is `text`.

| Charset | |
|---|---|
| `ascii` | printable ASCII only, including formulas (`\/` for a radical, `alpha`, `<=`); stereotypes are written `<<interface>>` rather than `«interface»` |
| `unicode` | box-drawing characters; formulas keep to characters monospace fonts draw one cell wide |
| `unicode-math` | as `unicode`, with the full math glyphs in formulas (radical sign, sum sign, superscript digits), which some fonts draw wider than a cell |

A Markdown file prints each diagram block, with a blank line between them.

```
$ printf 'flowchart TD\n  A --> B\n' | sirene ascii
+---+
| A |
+-+-+
  |
  v
+---+
| B |
+---+

$ printf 'flowchart TD\n  A --> B\n' | sirene text
┌───┐
│ A │
└─┬─┘
  │
  ▼
┌───┐
│ B │
└───┘
```

`--width N` exits 1 with an error when a drawing is wider than N columns, still printing it,
e.g. to keep drawings in a README within 80 columns:

```
$ sirene text --width 80 README.md
```

`--markdown` reads stdin, or a file of any name, as Markdown; `sirene check --markdown` does the
same:

```
$ git show HEAD:README.md | sirene check --markdown -
```

## `sirene svg`

Prints a standalone SVG document. `--theme light|dark` picks the colors (default `light`), and
`-o, --output PATH` writes to PATH instead of stdout (`-o -` is stdout for a single diagram).
Directory and Markdown inputs write one image per diagram, so for them PATH is a directory: `-o -`,
or an image's name such as `-o out.svg`, is refused with exit status 2.

`--font FAMILY|FILE` draws text in an installed font family or a `.ttf`, `.otf`, or `.ttc` file,
and `--font-size PX` sets its size (default 14):

```
sirene svg --font "DejaVu Serif" --font-size 16 diagram.mmd
```

An SVG only names the family, so its viewer needs it installed.

`--background COLOR` draws on another color than the theme's or the diagram's: a CSS color such as
`white` or `#1e1e1e`, or `transparent`:

```
sirene svg --theme dark --background transparent diagram.mmd
```

## `sirene png`

Writes a PNG, with text drawn in the embedded Noto Sans faces so images are the same on every
machine, or in the font `--font` names. Characters the embedded fonts lack (Chinese, Japanese,
Korean, Hebrew, emoji, and others) are drawn in an installed font that has them; when none does,
they are empty boxes and a warning names them. A minimal container image may need a font package,
e.g. `fonts-noto-cjk`.

| Option | Meaning |
|---|---|
| `-o, --output PATH` | where to write (`-` is stdout for a single diagram); default FILE with `.png`, or stdout when reading stdin |
| `--theme light\|dark` | the colors (default `light`) |
| `--background COLOR` | what to draw on, as for `sirene svg` |
| `--font FAMILY\|FILE`, `--font-size PX` | the text font and size, as for `sirene svg` |
| `--quality draft\|normal\|fine` | the detail (default `fine`); large drawings are shrunk to fit |
| `--scale N` | pixels per diagram unit, instead of `--quality` |

sirene refuses to write a PNG to a terminal, or to overwrite the input file. Directory and
Markdown inputs refuse `-o -` and `-o out.png` with exit status 2. `--scale` takes a finite number above 0.

`svg`, `png`, and `pdf` refuse to replace a read-only output file, as a shell redirect would.

## `sirene pdf`

Writes a one-page PDF the size of the drawing, for LaTeX, Pandoc, and printing:

```
sirene pdf login.mmd                              # login.pdf
sirene pdf --background transparent login.mmd     # without the white page
```

- Text is drawn in the fonts `sirene png` uses, which are embedded in the file, and can be selected
  and searched.
- [Links](syntax.md#links) work, and `accTitle` and `accDescr` are the document's title and subject.
- The options are those of `sirene png` without `--quality` and `--scale`. A diagram unit is a CSS
  pixel, 1/96 inch. A drawing over 200 inches on a side is shrunk to that.
- A Visio drawing's pages are a file each.

## Directories

`sirene svg DIR`, `png DIR`, and `pdf DIR` render every diagram file (by the extensions above, in any
case) under DIR, skipping hidden entries, `node_modules`, symlinked directories, and `.iuml` files
with no `@start` line, which other files include. Each output is written beside its diagram, or with
`-o OUTDIR` at the same relative path under OUTDIR:

```
sirene png docs/                     # docs/a.mmd -> docs/a.png
sirene svg docs/ -o site/diagrams/   # docs/x/b.mmd -> site/diagrams/x/b.svg
```

Markdown files under DIR are left alone: name each one to draw its diagrams, e.g:

```
find docs -name '*.md' -exec sirene svg {} \;
```

One file's errors fail the run without stopping the others. When two diagrams would write the
same output (`a.mmd` beside `a.mermaid`), the first in path order wins and the other is reported.
On macOS and Windows, output paths compare without regard to case, so `A.mmd` and `a.mmd`
also collide.
Output directory symlinks are resolved when checking collisions. An output that would replace
any input, including the target of an input symlink, is skipped and reported.

## Markdown files

`sirene svg FILE.md`, `png FILE.md`, and `pdf FILE.md` (also `.markdown`) render each `mermaid`,
`dot`, `graphviz`, `plantuml`, or `puml` code block to `STEM-N.svg`, `.png`, or `.pdf` beside the
file, N counting blocks from 1; `-o OUTDIR` writes them there instead. Blocks inside blockquotes and
list items count, and the name may be in any case or in braces (`{.mermaid}`, `{mermaid}`).

The Markdown file is not changed unless `--link` is given. `--link` adds an image link on the
line after each rendered, closed block, and only when that line is not already the link, so
running it again changes nothing. When a new block shifts the numbering, the old
`![diagram N](...)` line is replaced. The link is relative to the Markdown file (`../img/guide-1.svg` for
`sirene svg docs/guide.md -o img --link`). The blocks themselves are never changed or removed.
An unclosed block is still rendered, but no image link is inserted for it. Links to PDFs are for
Pandoc; browsers and GitHub do not show them.

```
$ sirene svg guide.md --link
wrote guide-1.svg
wrote guide-2.svg
guide.md:15:8: error: expected a node after the edge
wrote guide-3.svg
linked the images in guide.md
```

````
```mermaid
flowchart LR
  A[Write] --> B[Render]
```
![diagram 1](guide-1.svg)
````

Diagnostic positions are lines and columns in the Markdown file.

Formulas are blocks too, in source order with the diagrams, so N counts them: a fenced block
named `math`, `latex`, or `tex`, a `$$...$$` block, and an inline `$...$` (GitHub's rules: the
opening `$` is not followed by a space, the closing one is not preceded by one or followed by a
digit, `\$` is a dollar sign, and it stays on its line). Fenced and `$$` formulas are set in
display style, `$...$` in text style. Code blocks, code spans, and diagram blocks are not read for
formulas. `--link` links diagram blocks only, and is a usage error for
anything but a Markdown file. In a build without the `math` feature, formulas are
skipped with one warning per file.

## LaTeX formulas

`sirene svg|png|pdf|ascii|text|check FILE.tex` reads one formula: a bare formula, or one wrapped in
`$$...$$`, `$...$`, `\[...\]`, `\(...\)`, or a `displaymath` or `math` environment. `equation`,
`align`, `gather`, and the other math environments are passed through. `%` starts a comment. A
file with `\documentclass` or `\begin{document}` is refused with `full LaTeX documents are not
supported; give one formula` on its first line, unless the text between `\begin{document}` and
`\end{document}` is one math block. A byte order mark before the formula is skipped. A formula
that does not typeset is drawn as its source, with one error at the offending command.

The math fonts (KaTeX's) cover Latin, Greek, and the math symbols. A character of another script
(Cyrillic, CJK, Hangul, ...), e.g. in `\text{...}`, takes the room of an `M` and draws nothing
in SVG, PNG, and PDF; ASCII prints it. A formula with such characters, in a file, Markdown, or a
diagram's label, gets one warning naming them.

## `sirene check`

Prints diagnostics without rendering, for diagram files, Markdown files (each diagram block),
directories (every diagram and Markdown file under them), or stdin. It checks every FILE and exits
1 if any has an error:

```
$ sirene check README.md docs/
docs/guide.md:15:8: error: expected a node after the edge
```

A Markdown file without diagrams is `NAME: warning: no diagram blocks`, not an error, and is not
mentioned when it is one of a directory's. A block that only includes a file, as with mdBook's
`#include`, is passed over: check the file itself, or its directory. Warnings do not change the
exit status.

`--json` prints the diagnostics to stdout as one JSON array, for editors and CI annotations:

```
$ sirene check --json guide.md
[
  {"file":"guide.md","line":15,"column":8,"severity":"error","message":"expected a node after the edge"}
]
```

`line` and `column` are `null` for a problem with no place in the text: a file that cannot be
read, a Visio drawing, or a Markdown file without diagrams.

`--markdown` reads stdin and files of any name as Markdown.

### In CI and commit hooks

A GitHub Actions workflow that fails when a diagram has an error, e.g.
`.github/workflows/diagrams.yml`:

```yaml
name: diagrams
on: [push, pull_request]
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - run: curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/jaemk/sirene/main/bin/install.sh | sh
      - run: ~/.local/bin/sirene check README.md docs/
```

When images are committed beside their diagrams, a step that draws them again catches one that is
out of date. Pin the version (`SIRENE_VERSION=X.Y.Z sh` in the install step), as another release
may draw a diagram differently:

```yaml
      - run: ~/.local/bin/sirene svg docs/
      - run: git diff --exit-code
```

As a git hook, in an executable `.git/hooks/pre-commit`:

```sh
#!/bin/sh
exec sirene check .
```

## `sirene lsp`

Serves the Language Server Protocol over stdin and stdout, for completion, hover, go to
definition, references, rename, document symbols, highlighting, and diagnostics in editors other
than sirene's own, in diagram files and in the diagram blocks and formulas of Markdown files. See
[Editor integration](language-server.md) for each editor's setup.

## `sirene completions`

Prints a completion script for `bash`, `zsh`, `fish`, `powershell`, or `elvish` on stdout, e.g:

```
sirene completions bash > ~/.local/share/bash-completion/completions/sirene
sirene completions zsh > ~/.zfunc/_sirene        # with ~/.zfunc in $fpath
sirene completions fish > ~/.config/fish/completions/sirene.fish
```

Each release tarball has these three under `completions/`, with the man page `sirene.1`, which
documents every command's options; the Homebrew formula installs them.

## `sirene update`

Replaces the running binary with the latest release, or the one `--to VERSION` names, after
asking (`--yes` skips the question). `--check` only reports. The download is the same
`sirene-VERSION-TARGET.tar.gz` the install script uses, for the running build's target, so a GUI
build stays a GUI build. Before anything is replaced it is checked against the release's
`SHA256SUMS` and against a signature by the project's release key, which is built into sirene.

```
$ sirene update --check
update available: 0.6.0 -> 0.6.1 (target x86_64-unknown-linux-gnu)
```

It never downgrades. A sirene installed by Homebrew or `cargo install` is refused with the
command that updates it (`brew upgrade sirene`, `brew upgrade --cask sirene`, or
`cargo install sirene`). `GH_TOKEN` or `GITHUB_TOKEN` authenticates the requests when set.
With both `--check` and `--to`, sirene compares versions locally; it does not check whether the
requested release or its archive exists.

## Watching

`-w, --watch` renders, then renders again each input that changes (and in a directory, each
diagram that appears) until interrupted. A PlantUML file is also rendered again when a file it
[includes](plantuml.md#including-files) changes, and a watched Markdown file when it changes:

```
$ sirene png --watch docs/
watching docs/ (Ctrl-C to stop)
wrote docs/a.png
```

## Diagnostics and exit status

Problems are printed to stderr as `NAME:LINE:COL: error: MESSAGE` (or `warning:`), with LINE and
COL counting from 1, or as `NAME: error: MESSAGE` when they have no place in the text (in a Visio
drawing, or a Markdown file without diagrams). The diagram is still drawn when there are errors. Terminal control
characters quoted from the source (escape sequences, bidirectional overrides) print escaped, as
`\u{1b}`. The exit status is 1 when there is an error (in the diagram, or reading or writing a
file), 2 for a usage error (an unknown command or option, a bad option value such as
`--scale 0`, a `--font` that cannot be loaded, `-o -` with a directory or Markdown file, `--page`
with a Markdown file, `--link` without one, `--watch` on stdin, `ascii` or `text` on a directory,
or a bad `SIRENE_LOG`), and 0 otherwise. Input is read
as UTF-8; UTF-16 or other text is an error that says so (exit 1). Each input file or stdin stream
is limited to 64 MiB (67,108,864 bytes); larger inputs are refused with exit status 1. For a
Markdown input, the limit applies to the whole file, not each diagram block.

```
$ printf 'flowchart TD\n  A -->\n' | sirene ascii
<stdin>:2:8: error: expected a node after the edge
+---+
| A |
+---+
```

## Verbose output

`-v, --verbose`, before or after the command, prints each step (reading, parsing, layout,
rendering, writing, and in the editor opening, reloading, and saving files) with timings to
stderr:

```
$ sirene -v svg diagram.mmd -o diagram.svg
[     0.0ms] DEBUG sirene: sirene 0.6.0 (linux, x86_64): ...
[     0.1ms] INFO  sirene: rendering 1 file(s)
[     0.1ms] DEBUG sirene: reading diagram.mmd
[     0.2ms] DEBUG sirene: read diagram.mmd: 23 bytes
[     0.4ms] DEBUG sirene_core::flowchart: parsed 23 bytes, 2 lines; 0 syntax diagnostics
[     0.5ms] DEBUG sirene_core::flowchart: lowered 2 nodes, 1 edges, 0 subgraphs, 0 class definitions; 0 diagnostics
[     0.5ms] DEBUG sirene: read as a flowchart
[     0.5ms] DEBUG sirene: parsed and lowered in 357.7µs
[     0.7ms] DEBUG sirene_core::layout: laid out 2 nodes, 0 clusters, 1 edges (1 routed) in 34x114 cells, 147.4µs
[     0.8ms] DEBUG sirene_core::scene::paint: drew a 65x145 scene of 6 elements
[     0.9ms] DEBUG sirene: rendered 731 bytes in 327.9µs
[     0.9ms] DEBUG sirene: writing diagram.svg
[     1.0ms] INFO  sirene: exit with success
```

Repeat the flag (`-vv`) for trace logging. For GUI launches and scripts, logging can also be
enabled through the environment:

```sh
SIRENE_LOG=debug sirene diagram.mmd
SIRENE_LOG=sirene_core=trace,sirene_gui=debug sirene diagram.mmd
```

`SIRENE_LOG` takes precedence over `RUST_LOG`. Comma-separated directives accept `off`,
`error`, `warn`, `info`, `debug`, or `trace`, optionally prefixed by a module name and `=`.
The most specific module filter wins. Verbose flags override the general environment level
but keep explicit module filters. General levels apply to sirene's own crates; an explicit
module filter can enable a dependency. Invalid configuration prints an error and exits 2.
Logs go to stderr, leaving rendered stdout unchanged. No extra logs are printed without flags
or environment configuration. Operational errors include their underlying causes.

Trace logging of `sirene_core::profile` prints how long each stage of drawing took (reading,
layout ordering, edge routing, text or image output):

```sh
SIRENE_LOG=off,sirene_core::profile=trace sirene ascii diagram.mmd > /dev/null
```
