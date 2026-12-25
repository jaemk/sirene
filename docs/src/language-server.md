# Editor integration

`sirene lsp` is a [Language Server Protocol](https://microsoft.github.io/language-server-protocol/)
server for Mermaid, Graphviz DOT, PlantUML, and TeX files, and for the diagram blocks and formulas
in Markdown files. It gives any editor with an LSP client the completion, hover, and diagnostics
sirene's own source pane has.

It provides:

- Completion of diagram headers, each Mermaid type's keywords, the names a diagram defines,
  `@{ shape }` names, `classDef` names, themes, DOT attributes, values, and colors, PlantUML
  keywords, `!` directives, `%` builtins, `skinparam` settings, and colors, and TeX commands in
  formulas.
- Hover on keywords, shapes, DOT attributes, TeX commands, and the names a diagram defines.
- Go to definition, references, highlights, and rename for nodes, clusters, participants, and git
  branches. A rename that would change the diagram, such as to a name in use, is refused.
- Document symbols (the outline), semantic highlighting, and diagnostics as you type.

A file's language comes from its extension (`.mmd`, `.mermaid`, `.dot`, `.gv`, `.puml`,
`.plantuml`, `.pu`, `.iuml`, `.tex`, `.latex`), then from the editor's language id (`mermaid`,
`dot`, `graphviz`, `plantuml`, `latex`), then from the first line. `sirene --lang LANG lsp` reads
every file as one language.

## Markdown

A `.md` or `.markdown` file, or one the editor names `markdown`, is read as Markdown. Each fenced
block named `mermaid`, `dot`, `graphviz`, `plantuml`, or `puml`, and each formula (`$...$`,
`$$...$$`, or a block named `math`, `latex`, or `tex`), is read on its own, in blockquotes and
list items too, as `sirene check` reads them. Completion, hover, references, rename, symbols,
highlighting, and diagnostics work inside each one; a name belongs to the block that defines it.
After an opening fence, completion offers the block names above. The Markdown around the blocks is
left to the editor's own Markdown support.

## Neovim

```lua
vim.filetype.add({ extension = { mmd = "mermaid", mermaid = "mermaid", puml = "plantuml" } })
vim.lsp.config("sirene", {
  cmd = { "sirene", "lsp" },
  filetypes = { "mermaid", "dot", "plantuml", "markdown" },
})
vim.lsp.enable("sirene")
```

## Helix

In `~/.config/helix/languages.toml`:

```toml
[language-server.sirene]
command = "sirene"
args = ["lsp"]

[[language]]
name = "mermaid"
scope = "source.mermaid"
file-types = ["mmd", "mermaid"]
language-servers = ["sirene"]

[[language]]
name = "dot"
language-servers = ["sirene"]

[[language]]
name = "markdown"
language-servers = ["marksman", "sirene"]
```

## Emacs (eglot)

```elisp
(add-to-list 'auto-mode-alist '("\\.mmd\\'" . mermaid-mode))
(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs
               '((mermaid-mode graphviz-dot-mode plantuml-mode markdown-mode)
                 . ("sirene" "lsp"))))
```

eglot runs one server for a mode, so leave `markdown-mode` out to keep another Markdown server.

## Other editors

Any LSP client that starts a server command works: run `sirene lsp` over stdio. Positions are
UTF-16 columns, or UTF-8 when the client offers it, and lines end at `\n`, `\r\n`, or a lone
`\r`.
