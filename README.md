# atc

Opens links in the right browser profile, like Arc's Air Traffic Control,
for Chromium-based browsers (Brave, Brave Origin, Chrome, Chromium, Vivaldi,
Edge).

atc registers itself as the default browser. When an app opens a link, atc
matches it against your rules and starts the real browser with
`--profile-directory=<profile>`. A running browser takes the URL over and
the new process exits.

```
Slack ──xdg-open──▶ atc ──rules──▶ brave-origin --profile-directory="Profile 1" URL
```

## Install (Linux)

```sh
make install        # builds a static ~/.local/bin/atc, registers atc.desktop, runs `atc check`
```

`atc install` writes `~/.local/share/applications/atc.desktop`, remembers
the current handlers in `~/.local/state/atc/previous-defaults`, and makes atc
the handler for http, https and HTML files via `xdg-mime`. Running it again
is safe. `atc uninstall` puts the previous browser back.

Use `atc install --dry-run` to see the steps first.

The installed binary is statically linked (musl). A normal build inside
devenv loads its libraries from `/nix/store`, and the link handler would
stop working after a Nix garbage collection.

## Tests

```sh
make test   # unit tests, plus a type-check of the macOS build (on Linux)
make lint   # rustfmt --check and clippy, for Linux and macOS
make e2e    # routing and the full xdg-open path, against a stub browser in temp dirs
```

## Configure

```sh
atc profiles                 # installed browsers and their profile names
atc init > ~/.config/atc/config.toml   # starter config for this machine
atc check                    # validate rules against this machine
atc test https://foo.atlassian.net/x   # which rule matches, what would run
atc test --source slack https://example.com
```

See [examples/config.toml](examples/config.toml). URL patterns:

| pattern | matches |
| --- | --- |
| `example.com` | the domain and all subdomains, any path |
| `*.example.com` | subdomains only |
| `example.com/team` | `/team` and everything below it |
| `example.com/*/wiki` | `*` matches any characters, `/` included |
| `re:^https://x\.com/` | regular expression on the full URL |

`source` patterns (globs, case-insensitive) match the app that opened the
link. On Linux atc walks up its parent processes, so any ancestor counts;
`atc test URL` prints the chain. Links from Flatpak apps come through the
desktop portal, so the source app can't be seen.

## Never losing a link

If a rule's profile doesn't exist on this machine, atc opens the link in the
default target. If the config is broken, it opens the first installed
browser without a profile. If `config.local.toml` is broken, it is ignored
and the main config still applies.

Decisions are logged to `~/.local/state/atc/atc.log` (mode 0600) with
scheme and host only, since link paths often carry login tokens. Use
`atc test URL` to see the full decision for a link.

## Gotchas

- Brave can offer to "make Brave your default browser" again; saying yes
  replaces atc. Run `atc install` again to fix it.
- Tools that read `$BROWSER` instead of using `xdg-open` bypass atc. Set
  `BROWSER=atc` (it is on your PATH) if you want them routed too.
- The atc path is written into `atc.desktop`, so it must not contain
  spaces (xdg-open's generic launcher can't handle them).

## Dotfiles

- The config is always `~/.config/atc/config.toml`, on macOS too (not
  `~/Library/Application Support`), so one stowed file works everywhere.
  `$XDG_CONFIG_HOME` and `$ATC_CONFIG` are respected.
- atc never writes to the config, so it can be a symlink into the repo. (A
  planned config editor will edit it in place, keeping comments; see
  `docs/adr/0007-config-editor-writes-shared-config.md`.)
- Rules name profiles by their display name. atc looks up the folder
  (`Profile 3` etc.) on each machine, since folders differ between machines.
- `config.local.toml` next to the config holds machine-specific overrides:
  its rules run first, and its `[default]` and `[browsers]` entries win.
  Keep it out of git. Example: use regular Brave on the Mac, Brave Origin on
  Linux:

  ```toml
  # ~/.config/atc/config.local.toml on the Mac
  [default]
  browser = "brave"
  ```
- Bootstrap: `make -C path/to/atc install` is idempotent; `atc check` warns
  about profiles missing on the current machine without failing.

## macOS (not tested yet)

On macOS a default browser must be an app bundle that receives links as
Apple Events, so `atc install` doesn't work there. `packaging/macos/` has a small
Swift shim that receives the event, reads which app sent it, and runs the
bundled `atc open --source <app> URL`.

```sh
make macos-app && cp -R dist/atc.app ~/Applications/
open ~/Applications/atc.app   # once, so macOS registers it
# System Settings > Desktop & Dock > Default web browser > atc
```

On macOS, `source` patterns match the sending app's name and bundle id
(e.g. `Slack`, `com.tinyspeck.slackmacgap`). The macOS browser paths in
`crates/atc-core/src/browser.rs` follow each vendor's usual layout and are
not verified yet.

## Development

`devenv shell` (or direnv) gives a stable Rust toolchain (with
rust-analyzer and the macOS and musl targets) and xdg-utils, plus git hooks
for rustfmt, clippy and the unit tests. Every command is a Makefile target;
devenv tasks only call them (`devenv tasks run rust:test`).

## Layout

A Cargo workspace:

- `crates/atc`: the router binary (argument parsing and output only).
- `crates/atc-core`: everything else, shared with the planned config
  editor:
  - `route`: the pure decision function `route(config, url, sources)`.
  - `opener`: turns a decision into a running browser, with the fallback
    chain.
  - `browser`: browser registry per OS, profile lookup from `Local State`,
    launching.
  - `config`: loading the config and the overlay.
  - `source`: which app opened the link (Linux: `/proc`).
  - `install`: default-browser registration (Linux: xdg-mime).
- `packaging/macos`: the macOS app shim; `make macos-app` builds it into
  `dist/`.
- `tests/e2e`: end-to-end scripts against a stub browser. They take the
  binary as an argument, so they test any build.

## Not done yet

Routing links clicked inside the browser needs a browser extension and a
native messaging host (`atc native-host`), which would call the same
`route` and `opener`.
