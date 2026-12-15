# Themes

`audiotop` supports both built-in color themes and user-defined external themes loaded from TOML files.

## Built-in Themes

The following built-in themes are available out of the box (and can be selected in `config.toml` via `theme = "<Name>"` or cycled in the Settings modal with `c` / `C`):

- `Terminal` (default; alias `TerminalColor` is also accepted)
- `TerminalMono`
- `Inferno`
- `Viridis`
- `Gruvbox`
- `Cyberpunk`
- `Turbo`
- `Monochrome`
- `MonochromeLight`

## Transparent Mode

Setting `transparent = true` in `config.toml` (or pressing `b` / `B` in the Settings modal) disables the theme's background fill so your terminal emulator's background or transparency shows through.

## Custom External Themes

External themes are loaded from:

```text
~/.config/audiotop/themes/*.toml
```

Each `.toml` file in this directory is registered with an ID of `external:<filename_stem>` (for example, `nord.toml` becomes `external:nord`).

### Theme File Schema

External theme files use strict field validation (`#[serde(deny_unknown_fields)]`), so unknown keys will cause the theme to be skipped with an error message.

#### Top-level Fields

- `name` (optional, String): Display name shown in the UI. Defaults to the filename stem if omitted. Must not be empty or contain control characters.
- `[ui]` (required): UI chrome and text colors.
- `[spectrum]` (required): Color gradient stops for spectrum, waterfall, and isometric views.

#### `[ui]` Section

Every UI color accepts a quoted RGB hex string such as `"#1e1e2e"` or an
integer ANSI color index from `0` to `15`. A theme can mix both formats.

- `background`: Background fill.
- `foreground`: Main text and graph foreground.
- `muted`: Secondary text.
- `grid`: Grid lines and axes.
- `accent`: Primary highlight.
- `secondary`: Secondary highlight.
- `warning`: Warning color.
- `selected_fg`: Bold foreground for selected items.
- `selected_bg`: Background for selected items.

#### `[spectrum]` Section

- `colors`: Array of at least 2 hex RGB strings in `#RRGGBB` format. `audiotop` linearly interpolates these stops into a 256-entry color lookup table (LUT) from lowest intensity to highest intensity.

### Example Custom Theme (`~/.config/audiotop/themes/nord.toml`)

```toml
name = "Nord"

[ui]
background = "#2e3440"
foreground = "#eceff4"
muted = "#a5adbc"
grid = "#4c566a"
accent = "#88c0d0"
secondary = "#81a1c1"
warning = "#ebcb8b"
selected_fg = "#2e3440"
selected_bg = "#88c0d0"

[spectrum]
colors = [
  "#2e3440",
  "#4c566a",
  "#5e81ac",
  "#88c0d0",
  "#8fbcbb",
  "#ebcb8b",
  "#bf616a",
]
```

To activate this theme in `config.toml`:

```toml
theme = "external:nord"
```
