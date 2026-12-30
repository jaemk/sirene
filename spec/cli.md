# CLI

The `sirene` binary. Tests: `crates/sirene/tests/cli.rs` and the unit tests in
`crates/sirene/src/main.rs`.

## CLI-1 No subcommand

`sirene [FILE...]` with no subcommand opens each FILE in an editor window, or one new document
with a starter flowchart (WYSIWY-7) when no FILE is given (`gui-shell.md`). It exits 0 when the
last window closes. A FILE named like a subcommand is given with a path prefix, e.g. `./ascii`.
A first FILE that does not exist, has no `/`, `\`, or `.`, and is within one edit of a
subcommand of four letters or fewer (`text`, `svg`, `png`, `pdf`, `lsp`, `help`) or two edits of a longer
one is taken as a mistyped command: `error: no file or command named 'NAME'; did you mean
'sirene CMD'? (to open a new file with that name, use './NAME')`, exit 2, and no window opens.
Any other such name before more FILEs (`sirene render a.mmd`) is the same error with `see sirene
--help` as the hint. Tests: `suggests_a_misspelled_command`, and `mistaken_commands` in `main.rs`.

## CLI-2 `sirene ascii` and `sirene text`

`sirene ascii [FILE]` and `sirene text [FILE]` read a diagram from FILE, or from stdin when FILE
is omitted or `-`, and print it to stdout with the ASCII renderer (`ascii-renderer.md`). A Markdown FILE prints
each of its diagram blocks (MARKDO-1), a blank line between them, with diagnostics at positions
in the Markdown file; one with none prints `NAME: warning: no diagram blocks` to stderr and nothing
to stdout. Tests: `markdown_ascii` in `crates/sirene/tests/cli.rs`.

`--charset ascii|unicode|unicode-math` picks the character set. The default is `ascii` for
`sirene ascii` and `unicode` for `sirene text`, so `ascii --charset unicode` is `text`. The
library's `Options::default()` is `ascii` too. `--width N` fails a drawing wider than N columns
(CLI-14). Tests: `ascii_and_text_default_charsets`, `readme_example`.

## CLI-3 Diagnostics

Diagnostics are printed to stderr as `NAME:LINE:COL: error: MESSAGE` (or `warning:`), where NAME
is the file path or `<stdin>`, and LINE and COL count from 1 (COL in characters). One with no place
in the text, in a Visio drawing or about a Markdown file as a whole, is `NAME: error: MESSAGE` (or
`warning:`). The diagram is printed even when there are errors. The exit status is 1 when there is an error and 0 otherwise.
Every line sirene prints to stderr shows terminal controls escaped as Rust escapes (`\u{1b}`,
`\r`): C0 controls other than newline and tab, DEL, C1 controls, and the bidirectional
embeddings, overrides, and isolates (U+202A to U+202E, U+2066 to U+2069), so source text quoted
in a message cannot retitle, recolor, clear, or reorder the terminal. `check --json` escapes
them as JSON (CLI-16). Test: `diagnostics_escape_terminal_controls` in
`crates/sirene/src/output.rs`, `diagnostics_escape_terminal_controls` in
`crates/sirene/tests/cli.rs`.

## CLI-4 Read failures

When FILE cannot be read, sirene prints `error: cannot read FILE: REASON` to stderr and exits 1.
Each file or stdin stream is limited to 64 MiB (67,108,864 bytes); a larger input is refused
with `cannot read NAME: the text is over 64 MiB`, exit 1. For Markdown, this is a limit on the
whole file, not on individual diagram blocks. Inputs must be UTF-8.

## CLI-5 `sirene svg`

`sirene svg [FILE]` reads a diagram as `sirene ascii` does and prints it to stdout as a
standalone SVG document (`display-list.md`), with text measured by the monospace estimate.
`--theme light|dark` picks the colors; the default is `light`. `-o, --output PATH` writes the
SVG to PATH instead of stdout, and `-o -` is stdout. A directory or Markdown FILE writes many
images, so for one `-o -` is refused, exit 2, as is a PATH that ends in `.svg`, `.png`, or `.pdf`
and is not a directory already (test: `an_image_name_is_no_output_directory` in
`crates/sirene/tests/cli.rs`). A PATH that is FILE itself is refused before anything is read
(`error: refusing to overwrite the input FILE; use --output`, exit 1), as is a Visio page path
(`STEM-N.EXT`, CLI-17) that is FILE, before any page is written. Diagnostics and exit
status follow CLI-3 and CLI-4.

Regular output files are written through an exclusively created temporary file beside the
destination, synced, then renamed into place. Existing output permissions are kept. An
existing regular file that cannot be opened for writing (read-only) is refused with
`error: cannot write PATH: REASON` (Permission denied) and left as it is, as a shell redirect
would; this holds for Markdown `--link` rewrites too. A missing output directory is
`error: cannot write PATH: the directory DIR does not exist`; errors never name the temporary
file. Tests: `writes_refuse_read_only_files_and_name_missing_directories` in `main.rs`,
`write_errors_name_the_output` in `crates/sirene/tests/cli.rs`. An
existing output symlink is replaced rather than written through; Markdown `--link` rewrites
instead follow the Markdown file's symlink. Unrelated files, including ones named like an old
staging file, are left alone. Tests: `output_keeps_unrelated_staging_file` in
`crates/sirene/tests/cli.rs`, and the `writes_*` unit tests in `crates/sirene/src/main.rs`.

`--font FAMILY|FILE` lays out and writes text in a chosen font (DISPLA-13), and `--font-size PX`
(4 to 200, default 14) sets its size, which a diagram's own `fontSize` replaces. A font that
cannot be loaded, or a size out of range, exits 2.

`--background COLOR` is what the drawing is on (DISPLA-5) instead of the theme's or the diagram's own
background: `transparent` or `none`, or a CSS color. Anything else exits 2. Test: `background` in
`crates/sirene/tests/cli.rs`.

## CLI-6 `sirene png`

`sirene png [FILE]` reads a diagram as `sirene ascii` does and writes it as a PNG
(DISPLA-11), with text measured by the embedded font, without opening a window. Characters no font
has are a warning that names up to 16 of them; the exit status stays 0. `--theme` is as
for `sirene svg`; `--quality draft|normal|fine` (default `fine`) picks the detail (DISPLA-12),
drawn at that quality's scale, shrunk to fit when the image would be too large; `--scale N` sets
pixels per diagram unit instead, and a scale too large is an error. A `--scale` that is not a
finite number above 0 (`0`, `-1`, `NaN`, `inf`) is a usage error, exit 2, before any input is
read (test: `scale_is_checked_when_parsed` in `main.rs`). `--font`, `--font-size`, and `--background`
are as for `sirene svg`. The PNG goes to
`-o, --output PATH` (`-o -` is stdout, as for `sirene svg`); without it, to FILE with its
extension replaced by `.png`, or to stdout when reading stdin. Writing a PNG to a terminal, or over FILE (as for `sirene svg`), is
refused. Diagnostics and exit status follow CLI-3 and CLI-4; a write or render failure prints
`error: ...` and exits 1.

## CLI-7 Headless builds

The `gui` feature of the `sirene` crate is on by default. Built without it
(`--no-default-features`), the binary does not link the GUI or its system libraries, the
subcommands work as above, and running with no subcommand prints `error: built without the GUI;
draw diagrams with 'sirene text', 'sirene svg', or 'sirene png' (see sirene --help)` and exits 1.

## CLI-8 Verbose output

`-v, --verbose`, before or after the subcommand, prints a line to stderr for each step, as
`[ELAPSEDms] LEVEL TARGET: MESSAGE` where TARGET is the module that logged it: the version and
parsed command; reading the input (path or `<stdin>`, size); parsing and lowering (sizes, item
and diagnostic counts, time); layout (counts, size in cells, time); the scene and PNG encoding;
the bytes rendered and where they are written; and the exit status. In the GUI it also reports
opening files and windows, a file already open, ignored `file://` URLs, changes found on disk,
reloads, saves (including writing in place when the owner cannot be kept), and the answers to
the Reload, Overwrite, Save, and Quit questions. Repeated verbosity (`-vv`) enables trace.
`SIRENE_LOG` (preferred) or `RUST_LOG` also enables logging, with a level or comma-separated
`TARGET=LEVEL` filters; the most specific target filter wins. Flags override the general
environment level while retaining explicit target filters. Verbose defaults cover sirene's
own crates; environment target filters can enable dependencies. Invalid logging configuration
prints an error and exits 2. Stdout is unchanged, and without flags or environment configuration
nothing extra is printed (ERRORH-6). Tests: `verbose_reports_each_step`
in `crates/sirene/tests/cli.rs` and `arguments` in `crates/sirene/src/main.rs`.

## CLI-9 Directories

`sirene svg DIR`, `sirene png DIR`, and `sirene pdf DIR` render every diagram file under DIR (by `Lang::of_path`:
`.mmd`, `.mermaid`, `.dot`, `.gv`, `.puml`, `.plantuml`, `.pu`, `.iuml`, and `.vsdx`, in any case; `.tex` and `.latex` files are not picked up, LEMB-3), recursing
into subdirectories but skipping hidden entries, `node_modules`, symlinked directories, and `.iuml`
files with no `@start` line, which are made for others to include (PPRE-6), in path order. Markdown files are drawn only when named (CLI-12). Scanning
does not resolve unrelated symlinks; an unresolvable diagram-file symlink is reported. Each is
written as `.svg`, `.png`, or `.pdf` beside it, or with `-o OUTDIR` to the same relative path under OUTDIR
(directories are created as needed). Diagnostics follow CLI-3 for each file; one file's errors
fail the run without stopping the others. A file that reads but cannot be drawn (a `--page` out
of range, an image too large, several pages without `--page`) prints
`error: cannot render FILE: REASON`. Output paths compare without regard to case on
macOS and Windows, and with regard to case on other platforms. When two diagrams would write
the same output (`a.mmd` beside `a.mermaid`, or `A.mmd` beside `a.mmd` on macOS and Windows),
the first in path order is rendered and each later one is
skipped with `error: skipping LATER; FIRST also writes OUTPUT`, which fails the run (in a watch,
the line is printed again only when the set of skipped files changes). A Visio drawing's
`STEM-N.EXT` page outputs (VISIO-11) are known once it is read; when another diagram writes one,
the drawing writes no page and fails with the same error naming that page. Output directory symlinks
are resolved for collision checks. An output that would replace any
discovered input (including a symlink's target) is skipped with an error; a final output symlink
is replaced rather than followed. A source or output path that cannot be resolved is reported.
These are errors that render nothing: a DIR with no diagrams (`error: no .mmd, .mermaid, .dot, .gv, .puml, .plantuml,
.pu, .iuml, or .vsdx files in DIR`), a DIR that
cannot be listed (`error: cannot read DIR: REASON`), an OUTDIR that exists and is not a directory
(`error: OUTDIR is not a directory; a DIR renders into one`), and a directory given to
`sirene ascii` and `sirene text` (`error: DIR is a directory; ascii and text read one file`, exit 2). Tests: `directories`,
`directory_output_collisions`, and `unreadable_directory` in `crates/sirene/tests/cli.rs`,
`a_directory_page_collision_skips_the_drawing` in `crates/sirene/tests/visio.rs`,
`page_outputs_are_claimed` in `main.rs`, and `directory_render_errors_name_the_file` in
`crates/sirene/tests/cli.rs`.

## CLI-10 Watching

`-w, --watch` on `ascii`, `text`, `svg`, `png`, and `pdf` renders as usual, then keeps running until interrupted:
every 500ms it renders again each input whose modification time or length changed, and in a
directory, each diagram that appeared. A change to a file that a PlantUML input includes (PPRE-6)
counts as one of the input. It prints `watching PATH (Ctrl-C to stop)` to stderr at
start, then `wrote OUTPUT` (or `printed FILE` for stdout) after each render, along with any
diagnostics and read or write errors; none of these stop the watch. Failures to read, render, or
write a present input are retried even when its stamp has not changed, with delays doubling
from two seconds to at most 30 seconds; a changed input is retried immediately.
Watching stdin is an error
(`error: --watch needs a FILE or directory, not stdin`, exit 2). Tests: `watch_needs_a_path`,
`watch_renders_changes`, and `watch_a_file` in `crates/sirene/tests/cli.rs`.

## CLI-11 `sirene check`

`sirene check FILE...` (at least one) reads each FILE, draws nothing, writes nothing to stdout,
and prints diagnostics as in CLI-3. A FILE may be a diagram, `-` for stdin, a Markdown file (`.md`
or `.markdown`), whose diagram blocks (MARKDO-1) are checked with positions in the Markdown file
(a block that only includes a file, `{{#include a.mmd}}`, is passed over),
or a directory: each diagram and Markdown file under it, scanned as in CLI-9. A directory with
neither is `error: no .mmd, .mermaid, .dot, .gv, .puml, .plantuml, .pu, .iuml, .vsdx, .md, or
.markdown files in DIR`. A Markdown file without diagram blocks is noted as `FILE: warning: no
diagram blocks`, but in a directory it is passed over, and `DIR: warning: no diagram blocks` is
printed when nothing under DIR has a diagram. Every FILE is checked. The exit status is 1 when any FILE cannot be read
or has an error, else 0. A mistyped `check` is suggested as in CLI-1. Tests: `check` and
`check_markdown_in_directories` in `crates/sirene/tests/cli.rs`, and
`scan_skips_hidden_and_other_files` in `main.rs`.

## CLI-12 Markdown files

`sirene svg FILE.md`, `sirene png FILE.md`, and `sirene pdf FILE.md` (or `.markdown`) write each
diagram block (MARKDO-1) of the file as its own image, `STEM-N.EXT` beside it, where N counts
the file's diagram blocks from 1; `-o DIR` writes them into DIR instead (created as needed; an
existing file there is `error: DIR is not a directory; a Markdown file renders one image per
block into one`). Each image written is reported as `wrote PATH`; a file with no diagram blocks
prints `NAME: warning: no diagram blocks`. Diagnostics have positions in the Markdown file. The exit status is 1 when the file cannot be
read, a block has an error, or an image cannot be written.

`--link` with any other input is a usage error, exit 2
(`error: --link adds links to a Markdown file; FILE is not one`; test:
`link_needs_a_markdown_file`). The Markdown file is never changed, except with `--link`: then, after each closed block that
was written, a line `![diagram N](PATH)` (PATH relative to the Markdown file's directory, with
`..` to leave it; an absolute `-o` outside that directory stays absolute; in `<...>` when it holds
a space or parenthesis), indented as the fence, is inserted unless the line after the block
already is that line in the same container and indentation, and `linked the images in NAME` is
printed. A numbered `![diagram N](...)` line there from an earlier run with another number is
replaced. The
diagram blocks themselves are never removed or changed. `--watch` renders again whenever the file changes; the links it adds do not count as
a change. `sirene ascii FILE.md` prints the blocks instead (CLI-2). Tests: `markdown_images`, `markdown_links_from_the_file`, and `watch_markdown` in
`crates/sirene/tests/cli.rs`, and
the unit tests in `crates/sirene/src/markdown.rs`.

A Markdown file's formulas (MARKDO-5) are blocks like the diagrams: N counts every diagram block
and formula in source order, whether it is drawn or not, and `--link` adds links after diagram
blocks only. Without the `math` feature the formulas are skipped with one warning per file
(`math support is off in this build; K formulas not drawn`). Tests:
`markdown_formulas_are_blocks_beside_the_diagrams`, `markdown_links_follow_diagram_blocks_only`,
`markdown_ascii_prints_each_block`, and `markdown_check_positions_errors_in_the_file` in
`crates/sirene/tests/latex.rs`, and `formulas_are_skipped_once_without_math` in
`crates/sirene/src/markdown.rs`. A `.tex` file is one formula (LEMB-3); test:
`a_tex_file_is_one_equation` in `crates/sirene/tests/latex.rs`.

Image paths encode literal URI syntax (`#`, `?`, `%`, `:`, and `&`), ASCII controls, and Unix
filename backslashes as percent escapes, keeping directory separators, so a file named
`guide#v2-1.svg` is linked as `guide%23v2-1.svg` rather than as a fragment. Test:
`markdown_links_encode_filename_delimiters` in
`crates/sirene/tests/cli.rs`.

## CLI-13 `--lang`

`--lang mermaid|dot|plantuml|latex|visio` (`graphviz`, `puml`, `tex`, and `vsdx` are aliases of
`dot`, `plantuml`, `latex`, and `visio`), a global option given before or after the command,
reads every diagram `check`, `ascii`, `text`, `svg`, `png`, and `pdf` read (files, directory entries, Markdown blocks, and stdin)
as that language. Without it, a file's extension or a block's info string picks the language,
and other sources are detected (LANGS-1, DOT-5). Tests: `forced_languages` in
`crates/sirene/tests/cli.rs`.

## CLI-14 `ascii --width`

`sirene ascii --width N` prints the drawing as usual, and when its widest line takes more than N
terminal columns (`ascii::columns`) also prints `error: NAME: the drawing is W columns wide, over
--width N` to stderr and exits 1. For a Markdown file each block is checked, named `FILE block
K`. Test: `ascii_width` in `crates/sirene/tests/cli.rs`.

## CLI-15 `--markdown`

`sirene ascii --markdown` and `sirene check --markdown` read stdin (`-` or no FILE for `ascii`)
and files as Markdown (CLI-12) whatever their names; diagnostics name stdin `<stdin>`.
Directories are scanned as without it. `ascii --markdown --watch` on stdin fails with
`error: --watch needs a FILE or directory, not stdin`. Test: `markdown_stdin` in
`crates/sirene/tests/cli.rs`.

## CLI-16 `check --json`

`sirene check --json` prints nothing to stderr and instead writes one JSON array to stdout, one
object per diagnostic in the order the text form prints them: `{"file", "line", "column",
"severity", "message"}`. `severity` is `error` or `warning`. An input that
cannot be read, or a directory without diagrams, has its name as given as `file`, `line` and
`column` null, and the error chain as `message`; a note on a Markdown file or directory without
diagram blocks (CLI-11) is a `warning` with `line` and `column` null. No diagnostics print `[]`. The exit status is as
without `--json`. Test: `check_json` in `crates/sirene/tests/cli.rs`.

## CLI-17 Visio drawings

A `.vsdx` file, or any input starting with the ZIP magic `PK\x03\x04`, or any input under
`--lang visio` (alias `vsdx`), is read as bytes and drawn as a Visio package (VISIO-12). `svg`,
`png`, and `pdf` take `--page N` (from 1) to write one page. Without it a drawing of several pages needs
`--output`, and writes `STEM-N.EXT` beside it; to stdout it is `error: the drawing has N pages;
...`. A page past the last is `error: --page N is out of range; ...`. A page path that is
the input itself is refused as in CLI-5. `ascii` and `text`, which have no `--page` or
`--output`, print `error: a Visio drawing has no text form`, exit 1, for a drawing of any
number of pages. `--page` with a Markdown FILE is a usage error (`error: --page picks a page of
a Visio drawing; FILE is a Markdown file`, exit 2). A package that cannot be read is printed as
`FILE: error: MESSAGE` (no line or column) and fails the run. A DIR scan includes `.vsdx` files.
Tests: `crates/sirene/tests/visio.rs`.

## CLI-18 `sirene lsp`

`sirene lsp` serves the Language Server Protocol over stdin and stdout (LSP-8) until the client
sends `exit`; the exit status is 0 after `shutdown`, 1 otherwise. Markdown documents are read
block by block (LSP-10). `--lang` sets every document's language, Markdown files included. It
never opens a window. Tests: `crates/sirene/tests/lsp.rs`.

## CLI-19 `sirene completions`

`sirene completions SHELL` prints clap_complete's completion script for SHELL (`bash`, `zsh`,
`fish`, `powershell`, or `elvish`) on stdout and exits 0; another SHELL is a usage error (exit
2). Hidden subcommands (`man`) are not offered. It never opens a window. Tests:
`prints_completions` in `crates/sirene/tests/cli.rs`, `completions_leave_out_hidden_commands`
in `main.rs`.

## CLI-20 The man page

`sirene man`, hidden from `--help`, prints the roff man page `sirene.1` on stdout and exits 0:
clap_mangen's top-level page, whose SUBCOMMANDS section has a `.SS sirene SUB` entry for each
visible subcommand with its synopsis, description, and options, so the one page documents every
option and refers to no other page. Each release tarball carries `sirene.1` and the bash, zsh, and fish completions
(`completions/sirene.bash`, `completions/_sirene`, `completions/sirene.fish`, CLI-19), written
by `bin/release-archive.sh`, and `Formula/sirene.rb` installs them. Tests: `prints_the_man_page`
in `crates/sirene/tests/cli.rs`, `man_page_documents_subcommand_options` in `main.rs`; the archive and formula tests in
`xtask/tests/release_scripts.rs`.

## CLI-21 `sirene pdf`

`sirene pdf [FILE]` writes a diagram as a one-page PDF (DISPLA-16). It takes the options of `sirene
png` (CLI-6) but `--quality` and `--scale`, which a PDF has no use for, reads the same inputs, and
picks the output the same way, with the extension `.pdf`. The warning about characters no font has,
the refusal to write to a terminal, and the exit status are those of `sirene png`. Tests:
`pdf_files` and `output_matches_the_library` in `crates/sirene/tests/cli.rs`.
