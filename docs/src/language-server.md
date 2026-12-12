# Editor integration

`sirene lsp` is a [Language Server Protocol](https://microsoft.github.io/language-server-protocol/)
server for Mermaid, Graphviz DOT, PlantUML, and TeX files. It gives any editor with an LSP client
the completion, hover, and diagnostics sirene's own source pane has.

It provides:

- Completion of diagram headers, each Mermaid type's keywords, the names a diagram defines,
  `@{ shape }` names, `classDef` names, themes, DOT attributes, values, and colors, PlantUML
  keywords, `!` directives, `%` builtins, `skinparam` settings, and colors, and TeX commands in
  formulas.
- Hover on keywords, shapes, DOT attributes, TeX commands, and the names a diagram defines.
- Go to definition and references for nodes, clusters, participants, and git branches.
- Document symbols (the outline), semantic highlighting, and diagnostics as you type.

A file's language comes from its extension (`.mmd`, `.mermaid`, `.dot`, `.gv`, `.puml`,
`.plantuml`, `.pu`, `.iuml`, `.tex`, `.latex`), then from the editor's language id (`mermaid`,
`dot`, `graphviz`, `plantuml`, `latex`), then from the first line. `sirene --lang LANG lsp` reads
every file as one language.

## Neovim

```lua
vim.filetype.add({ extension = { mmd = "mermaid", mermaid = "mermaid", puml = "plantuml" } })
vim.lsp.config("sirene", {
  cmd = { "sirene", "lsp" },
  filetypes = { "mermaid", "dot", "plantuml" },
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
```

## Emacs (eglot)

```elisp
(add-to-list 'auto-mode-alist '("\\.mmd\\'" . mermaid-mode))
(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs
               '((mermaid-mode graphviz-dot-mode plantuml-mode) . ("sirene" "lsp"))))
```

## Other editors

Any LSP client that starts a server command works: run `sirene lsp` over stdio. Positions are
UTF-16 columns, or UTF-8 when the client offers it.
