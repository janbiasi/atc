<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/icon/atc-dark.svg">
    <img src="assets/icon/atc.svg" width="128" alt="">
  </picture><br>
  atc
</h1>

<h4 align="center">
  Opens links in the right browser profile, like Arc's Air Traffic Control, for Chromium-based browsers.
</h4>

<!-- Add a release badge after the first release; until then it reads "no releases found". -->
<p align="center">
  <a href="https://github.com/janbiasi/atc/actions/workflows/cicd.yml"><img src="https://github.com/janbiasi/atc/actions/workflows/cicd.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-6d4dff" alt="License: Apache-2.0"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS-ffad1f" alt="Platform: Linux | macOS">
  <img src="https://img.shields.io/badge/browsers-Chromium--based-ff3d9e" alt="Browsers: Chromium-based">
</p>

> [!IMPORTANT]
> atc is a personal project. I build it for my own setup and share the code as is, with no support, roadmap or release
> schedule. For now I don't take issues or pull requests from others; that may change later. You're welcome to fork it
> under the [Apache-2.0 license](LICENSE). To report a security problem, see [SECURITY.md](SECURITY.md).

Works with Brave, Brave Origin, Chrome, Chromium, Vivaldi and Edge. atc registers itself as the default browser. When an
app opens a link, atc matches it against your rules and starts the real browser with `--profile-directory=<profile>`. A
running browser takes the URL over and the new process exits.

```mermaid
flowchart LR
    app(["Link in Slack, Mail,<br/>a terminal…"]) -- "xdg-open (Linux)<br/>atc.app (macOS)" --> atc
    tab(["Link clicked or typed<br/>inside a profile"]) -- "extension<br/>via atc native-host" --> atc
    atc{{"atc<br/>matches URL and source app<br/>against your rules"}}
    atc -- "*.atlassian.net<br/>or from Slack" --> work["Chrome · Work"]
    atc -- "vercel.com/side-project" --> side["Vivaldi · Side Project"]
    atc -- "no rule matches" --> personal["Brave Origin · Personal<br/>(the default)"]
```

## Install

```sh
curl -fsSL https://github.com/janbiasi/atc/releases/latest/download/install.sh | sh
```

- **Linux** (x86_64, ARM): installs a static `~/.local/bin/atc` and makes it the default browser (`atc install`, below).
- **macOS** (Apple Silicon): installs `~/Applications/atc.app` and an `atc` symlink in `~/.local/bin`. Open the app
  once, then pick atc in System Settings > Desktop & Dock > Default web browser.

The script checks every download against the release's `SHA256SUMS` and swaps files in with a rename, so a failed run
leaves the old install. `ATC_VERSION=v0.2.0`, `ATC_BIN_DIR`, `ATC_APP_DIR` and `ATC_NO_REGISTER=1` change what it does
(see the top of `install.sh`).

The checksum only catches a broken download: `SHA256SUMS` comes from the same release. If [gh](https://cli.github.com)
is installed and logged in, the script also checks the download's build attestation, a Sigstore signature proving that
this repository's release workflow built it for that tag, and stops if it doesn't match. Without gh it says it checked
the checksum only. `ATC_NO_ATTESTATION=1` skips the attestation check, for when gh can't reach GitHub or Sigstore.

Nothing checks `install.sh` itself when you pipe it to `sh`. To check it first:

```sh
curl -fsSLO https://github.com/janbiasi/atc/releases/latest/download/install.sh
gh attestation verify install.sh --repo janbiasi/atc --signer-workflow janbiasi/atc/.github/workflows/release.yml
sh install.sh
```

### Updating

```sh
atc update           # install the latest release
atc update --check   # only say whether there is one
```

`atc update` downloads the current `install.sh` and runs it with `--update`, so installing and updating are the same
code. It only works for an install made by the script (recorded in `~/.local/state/atc/installed-by`), and never
re-registers the default browser. atc doesn't check for updates on its own. Before running the downloaded `install.sh`,
it checks the script's build attestation by the same rules (gh installed and logged in, `ATC_NO_ATTESTATION=1` to
skip), and the script then checks the release it installs.

### Default browser registration (Linux)

`atc install` writes `~/.local/share/applications/atc.desktop`, remembers the current handlers in
`~/.local/state/atc/previous-defaults`, and makes atc the handler for http, https and HTML files via `xdg-mime`. Running
it again is safe. `atc uninstall` puts the previous browser back.

Use `atc install --dry-run` to see the steps first.

## Configure

```sh
atc profiles                 # installed browsers and their profile names
atc init > ~/.config/atc/config.toml   # starter config for this machine
atc check                    # validate rules against this machine
atc test https://foo.atlassian.net/x   # which rule matches, what would run
atc test --source slack https://example.com
atc tui                      # try rules as you type, follow the log
```

`atc test` lists the rules it checked before the one that matched, each with why it was skipped, so you can see why a
link didn't land where you expected.

See [examples/config.toml](examples/config.toml). URL patterns:

| pattern               | matches                                  |
| --------------------- | ---------------------------------------- |
| `example.com`         | the domain and all subdomains, any path  |
| `*.example.com`       | subdomains only                          |
| `example.com/team`    | `/team` and everything below it          |
| `example.com/*/wiki`  | `*` matches any characters, `/` included |
| `re:^https://x\.com/` | regular expression on the full URL       |

`source` patterns (globs, case-insensitive) match the app that opened the link. On Linux atc walks up its parent
processes, so any ancestor counts; `atc test URL` prints the chain. Links from Flatpak apps come through the desktop
portal, so the source app can't be seen.

### Trying rules in the terminal

`atc tui` opens a terminal UI with three views:

1. **Test**: type or paste a link and the app that opened it, and see where it would go as you type: every rule with
   ✓/✗ for its URL and source patterns, the winner, the exact command, and the fallbacks behind it. Select a rule to
   see which of its patterns match. Edit the config in another window and the TUI reloads it.
2. **Log**: follows `atc.log` as links arrive.
3. **Machine**: what `atc check` sees: config errors, whether each target exists here, the installed browsers and their
   profiles, and which browsers have the extension's host registered.

Keys work like vim (arrows too): `h`/`l` switch views, `j`/`k` move, `i` edits the link, `s` the source, Esc leaves
the field, `q` quits. `e` opens the config in `$VISUAL` or `$EDITOR` (`E` the overlay) and reloads it when the editor
exits.

It is read-only: it opens no links, never writes the config itself, and keeps typed links in memory. `atc tui URL` and
`--source APP` fill in the Test view. Unlike
`atc test`, an empty source field means no app opened the link, not the TUI's own parent processes. The TUI has not run
on macOS yet.

It picks a dark or light palette from your terminal's background. To change its colors, or use your terminal's own,
see [docs/theming.md](docs/theming.md). `NO_COLOR` turns colors off.

## Never losing a link

If a rule's profile doesn't exist on this machine, atc opens the link in the default target. If the config is broken, it
opens the first installed browser without a profile. If `config.local.toml` is broken, it is ignored and the main config
still applies.

Decisions are logged to `~/.local/state/atc/atc.log` (mode 0600) with scheme and host only, since link paths often carry
login tokens. Use `atc test URL` to see the full decision for a link.

[docs/how-it-works.md](docs/how-it-works.md) walks through routing, the fallback chain and profile lookup step by step,
with flowcharts.

## Gotchas

- Your browser can offer to make itself the default browser again; saying yes replaces atc. Run `atc install` again to
  fix it.
- Tools that read `$BROWSER` instead of using `xdg-open` bypass atc. Set `BROWSER=atc` (it is on your PATH) if you want
  them routed too.
- The atc path is written into `atc.desktop`, so it must not contain spaces (xdg-open's generic launcher can't handle
  them).

## Dotfiles

- The config is always `~/.config/atc/config.toml`, on macOS too (not `~/Library/Application Support`), so one stowed
  file works everywhere. `$XDG_CONFIG_HOME` and `$ATC_CONFIG` are respected.
- atc never writes to the config, so it can be a symlink into the repo. (A planned config editor will edit it in place,
  keeping comments; see `docs/adr/0007-config-editor-writes-shared-config.md`.)
- Rules name profiles by their display name. atc looks up the folder (`Profile 3` etc.) on each machine, since folders
  differ between machines.
- `config.local.toml` next to the config holds machine-specific overrides: its rules run first, and its `[default]` and
  `[browsers]` entries win. Keep it out of git. Example: use regular Brave on the Mac, Brave Origin on Linux:

  ```toml
  # ~/.config/atc/config.local.toml on the Mac
  [default]
  browser = "brave"
  ```

- Bootstrap: the install script is safe to run again, so a dotfiles setup script can call it on every machine.
  `atc check` warns about profiles missing on the current machine without failing.

## macOS (not tested yet)

On macOS a default browser must be an app bundle that receives links as Apple Events, so `atc install` doesn't work
there. The install script puts `atc.app` in `~/Applications`: a small Swift shim that receives the event, reads which
app sent it, and runs the bundled `atc open --source <app> URL`. Open it once, then pick atc in System Settings >
Desktop & Dock > Default web browser.

On macOS, `source` patterns match the sending app's name and bundle id (e.g. `Slack`, `com.tinyspeck.slackmacgap`). The
macOS browser paths in `crates/atc-core/src/browser.rs` follow each vendor's usual layout and are not verified yet.

## Links clicked inside the browser (draft)

Links you click inside a profile don't go through the system, so atc also ships an extension (`extension/`) and a native
host (`atc native-host`). The extension sends each link you click, and each URL you type or paste into the address bar,
to atc. When a rule sends the link to another profile, atc opens it there and the extension closes the tab, or goes back
if the tab already showed a page. Links no rule matches stay where they are: the default target only applies to links
from other apps. See `docs/adr/0009-in-browser-routing.md`.

### Set up the extension

The extension isn't in the Chrome Web Store yet, so you load it from a checkout of this repository.

1. Register atc with your browsers. The install script does this as part of `atc install`; an older install needs
   `atc native-host install` once.
2. In the checkout, run `make icons` to render the extension's icons. Chrome won't load it without them.
3. In each profile, open `chrome://extensions`, turn on developer mode, click "Load unpacked"
   and pick the `extension/` folder.
4. Run `atc pair`. It opens the pairing page in every profile and tells each one which profile it is.
   `atc pair brave-origin` limits it to one browser; `atc profiles` lists the names.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/pairing-page-dark.png">
    <img src="docs/images/pairing-page.png" width="600" alt="The pairing page, paired with brave-origin/Work">
  </picture>
</p>

If a profile doesn't pair this way, click the extension's toolbar button and pick the profile by hand; a `?` on the
button means the profile isn't paired. From then on, a link that a rule sends elsewhere opens in its profile, whether
you click it or paste it into the address bar. `extension/README.md` covers trying it from a checkout and what to check.

## Contributing

atc doesn't take issues or pull requests from others for now (see the note at the top).
[CONTRIBUTING.md](CONTRIBUTING.md) covers the development setup, tests, code layout and releasing, for example if you
work on a fork.
