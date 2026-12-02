---
status: accepted
---

# The TUI has its own colors, overridable in theme.toml

`atc tui` draws with atc's own palette in 256 colors, in a dark and a light version. On startup it asks the terminal
for its background color (OSC 11, through `terminal-colorsaurus`) and picks the version that fits. A terminal that
doesn't answer within a second gets the dark one. `~/.config/atc/theme.toml`, next to the config, changes it:

```toml
base = "atc"          # or "terminal": the terminal's own 16 colors
background = "auto"   # or "dark" / "light", when the terminal doesn't answer

[dark]
accent = 141          # a number 0-255, a name ("blue") or "#rrggbb"
selected = "#2a2f3a"

[light]
accent = 98
```

The palette comes from the logo: violet for atc, and the cyan, pink and amber ends of its three routes for the three
tabs. The roles are `ok`, `bad`, `warn`, `accent`, `dim`, `strong`, `selected` (the selected row's background) and
`tab_test`, `tab_log` and `tab_machine`. [docs/theming.md](../theming.md) documents them. Only the
TUI reads the file. The router never does, so a mistake in it can't affect routing: the TUI falls back to the default
colors and says why in the status line and the Machine view. Like the config, atc never writes it, and the TUI reloads
it when it changes.

This reverses the TUI's first rule, which used only the terminal's 16 ANSI colors so the user's theme decided
everything. Those 16 look different in every theme, so atc couldn't make the TUI look the same anywhere or pick colors
that work together. `base = "terminal"` keeps that look for anyone who prefers it.

`NO_COLOR` wins over the file. Every color has a mark (✓ ✗ ·), so nothing is lost without color.

## Considered options

- **Only the terminal's 16 colors:** follows the user's theme for free, but atc's look depends on how each theme defines
  them, and subtle shades (a muted selected row) aren't available.
- **Truecolor by default:** 256 colors are enough for a small palette and work in every terminal and multiplexer
  without detecting color depth. `#rrggbb` stays available in the file.
- **A `[tui]` section in `config.toml`:** keeps one file, but the router would have to parse and validate settings it
  never uses, and a broken color could become a config error.

## Consequences

- The TUI writes a query to the terminal at startup. A reply that arrives after the one-second timeout would read as
  keys, so startup drops pending input.
- One more dependency, `terminal-colorsaurus`, in `atc-tui` only.
