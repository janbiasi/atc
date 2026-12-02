# Theming the TUI

`atc tui` has its own colors, in a dark and a light version. You can change any of them, or switch to your terminal's
own colors, in `theme.toml`. Only the TUI reads this file; routing never looks at it.

- [Where the file lives](#where-the-file-lives)
- [Settings](#settings)
- [Roles](#roles)
- [Colors](#colors)
- [Dark or light](#dark-or-light)
- [Your terminal's colors](#your-terminals-colors)
- [Turning colors off](#turning-colors-off)
- [Mistakes](#mistakes)

## Where the file lives

`theme.toml` sits next to the config: `~/.config/atc/theme.toml`, or `$XDG_CONFIG_HOME/atc/theme.toml`. With
`$ATC_CONFIG` set, it is the `theme.toml` in that file's folder. The file is optional, and so is every setting in it.
atc never writes it, so like the config it can be a symlink into a dotfiles repo.

The TUI picks up changes while it runs, so you can keep it open in one window and edit the file in another.

## Settings

```toml
base = "atc"          # "atc" (default) or "terminal"
background = "auto"   # "auto" (default), "dark" or "light"

[dark]                # used on a dark background
accent = 141
selected = "#2a2f3a"

[light]               # used on a light background
accent = 98
```

| Setting      | Values                          | Default  | What it does                                                    |
| ------------ | ------------------------------- | -------- | --------------------------------------------------------------- |
| `base`       | `"atc"`, `"terminal"`           | `"atc"`  | The colors to start from, before `[dark]` and `[light]` apply   |
| `background` | `"auto"`, `"dark"`, `"light"`   | `"auto"` | Which version to use; `"auto"` asks the terminal                |
| `[dark]`     | [roles](#roles)                 | none     | Colors that replace the base's on a dark background             |
| `[light]`    | [roles](#roles)                 | none     | Colors that replace the base's on a light background            |

Roles you leave out keep the base's color.

## Roles

| Role          | Used for                                                                           | Dark | Light | `terminal` base |
| ------------- | ---------------------------------------------------------------------------------- | ---- | ----- | --------------- |
| `ok`          | ✓ marks, the target a link goes to, where a logged link went                       | 114  | 28    | green           |
| `bad`         | ✗ marks, errors, failed launches in the log                                        | 203  | 160   | red             |
| `warn`        | `!` marks, warnings, a missing config                                              | 214  | 136   | yellow          |
| `accent`      | the `ATC` label, the focused box's border, headings, status messages               | 141  | 63    | magenta         |
| `dim`         | box borders, inactive tabs, key hints, rules after the winning one, log timestamps | 244  | 243   | faint text      |
| `strong`      | box titles, key names in the footer; always bold, a color is optional              | none | none  | none            |
| `selected`    | the background of the selected rule row                                            | 238  | 253   | blue            |
| `tab_test`    | the Test tab while it's active                                                     | 45   | 32    | cyan            |
| `tab_log`     | the Log tab while it's active                                                      | 205  | 162   | magenta         |
| `tab_machine` | the Machine tab while it's active                                                  | 214  | 136   | yellow          |

atc's colors come from its logo: violet for atc itself, and the cyan, pink and amber ends of the logo's three routes
for the three tabs.

Every role except `selected` sets the text color; `selected` sets a background. Giving `dim` a color in the `terminal`
base replaces the faint text with that color.

## Colors

A color can be written three ways:

- **A number from 0 to 255**: a color from the terminal's 256-color palette, e.g. `141`. Numbers 0 to 15 are your
  terminal theme's own colors, 16 to 231 a fixed color cube and 232 to 255 a gray ramp.
- **A name**: one of your terminal theme's 16 colors. `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan` and
  `gray`, plus their bright versions `darkgray`, `lightred`, `lightgreen`, `lightyellow`, `lightblue`, `lightmagenta`,
  `lightcyan` and `white`. Case, spaces, `-` and `_` don't matter, and `bright` works in place of `light` (`"bright
  red"`). `reset` means the terminal's default color.
- **`"#rrggbb"`**: an exact color, e.g. `"#8b5cf6"`. Most terminals show it exactly; tmux needs truecolor turned on,
  otherwise it rounds to the nearest of 256.

atc's own palette uses numbers only, so it looks the same in every terminal and multiplexer.

## Dark or light

With `background = "auto"`, the TUI asks the terminal for its background color when it starts and uses `[dark]` or
`[light]` to match. Most terminals answer at once. One that doesn't answer delays the start by up to a
second and gets the dark version.

If your terminal doesn't answer, or picks the wrong one, set `background = "dark"` or `"light"`. The TUI then doesn't ask
at all.

## Your terminal's colors

`base = "terminal"` uses only your terminal theme's 16 colors, so the TUI follows your theme, light or dark, without any
detection. `[dark]` and `[light]` still apply on top:

```toml
base = "terminal"

[dark]
selected = "darkgray"
```

## Turning colors off

Set `NO_COLOR` to any value to turn colors off (<https://no-color.org>). It wins over `theme.toml`. Every color in the
TUI comes with a mark (✓ ✗ ! ·) or bold text, so nothing is lost without color.

## Mistakes

A mistake in `theme.toml` never stops the TUI. It uses the default colors instead and says what's wrong in the footer
and under Config in the Machine view, e.g.

```text
theme.toml: accent = 300: use a color name, "#rrggbb" or a number from 0 to 255
```

Unknown settings and roles count as mistakes, so a typo like `acent` doesn't go unnoticed.

The reasoning behind the theme is in [ADR 0010](adr/0010-tui-theme.md).
