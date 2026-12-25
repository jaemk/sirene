# Settings

sirene > Settings... (secondary-,) opens a window with the editor's settings. A change applies to
every open window and is saved at once.

They are kept in a `settings` file of `key = value` lines, which can also be edited by hand:

| Platform | Path |
|---|---|
| Linux and others | `$XDG_CONFIG_HOME/sirene/settings`, else `~/.config/sirene/settings` |
| macOS | `~/Library/Application Support/sirene/settings` |
| Windows | `%APPDATA%\sirene\settings` |

`SIRENE_CONFIG_DIR` overrides the directory. The bottom of the Settings window shows the path, and
Open Settings File opens the file in the system's text editor, first writing one that lists the keys
when there is none.

| Key | Values | Default |
|---|---|---|
| `appearance` | `system`, `light`, `dark` | `system` |
| `scroll` | `pan`, `zoom`: what scrolling does to the drawing; with secondary held it does the other | `pan` |
| `editor_font` | an installed font family | a monospace font |
| `editor_font_size` | pixels, 6 to 72 | 13 |
| `line_numbers` | `on`, `off` | `on` |
| `wrap` | `on`, `off`: wrap long lines | `on` |
| `tab_size` | spaces, 1 to 8 | 2 |
| `completion` | `on`, `off`: complete while typing (ctrl-space works either way) | `on` |
| `diagram_font` | an installed font family | the system's font |
| `diagram_font_size` | pixels, 6 to 72 | 14 |
| `export_theme` | `window`, `light`, `dark`: the colors of exports and copied images | `window` |
| `export_background` | `theme`, `transparent`: what exports and copied images are drawn on | `theme` |
| `png_quality` | `draft`, `normal`, `fine`: as `sirene png --quality` | `fine` |

For example:

```text
# Exports go into documents with a white page.
export_theme = light
diagram_font = Inter
```

- Lines starting with `#` are comments. The Settings window changes only the lines of the settings
  changed in it, and leaves comments and the rest of the file as they are.
- A saved file is applied to open windows within a second.
- A line that cannot be used is skipped and named in the Settings window, e.g.
  `line 3: wrap takes on or off`. A setting without a line has its default.
- The settings are the editor's. The commands (`sirene svg`, `sirene png`, ...) take options instead.

## State

The window size, the source pane's width and whether it is shown, and the recent files are in a
`state` file, which sirene writes by itself: in `$XDG_STATE_HOME/sirene`, else
`~/.local/state/sirene`, and on macOS and Windows, or with `SIRENE_CONFIG_DIR`, beside `settings`.
Deleting it forgets them. Its contents may change in any version.
