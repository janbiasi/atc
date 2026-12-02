# atc

A Rust CLI (Cargo workspace) that acts as the system's default browser and opens each link in the right Chromium
profile. See `README.md` for usage, `CONTRIBUTING.md` for the setup and commands, and `CONTEXT.md` for the vocabulary.

## Working on atc

- Keep `atc_core::route` pure: routing takes the config, the URL and the sources, and returns a target. Launching and
  fallback live in `atc_core::opener`. Every entry point (the router, the macOS shim via the router, the native host,
  the future config editor) goes through `atc-core`, so `crates/atc` stays a thin wrapper.
- OS-specific code sits behind `#[cfg(target_os = ...)]`. On Linux, `make test` and `make lint` also check and clippy
  the `aarch64-apple-darwin` target, so a macOS-only break shows up there.
- The browser gets the URL string exactly as received; the parsed `Url` is only for matching and the log.
- Every command is a Makefile target; devenv tasks and hooks only call `make`. Cargo only exists inside the devenv
  shell.
- `make install` builds the static musl target, because a devenv build loads its libraries from `/nix/store`.
- Test against stubs only: `make e2e` runs a stub browser and xdg-open in temporary XDG dirs. Running `atc install` or
  `atc open` for real changes the developer's default browser or opens tabs in their running browser.
- atc only reads the config (it is usually a symlink into a dotfiles repo). State goes to `~/.local/state/atc`.
- The log records scheme and host only, because link paths carry login tokens.
- atc has no network code. `atc update` downloads and runs `install.sh --update`; install and update logic lives only in
  that script, and nothing checks for updates while routing a link.
- `install.sh` is POSIX sh (dash, macOS bash 3.2): no `local`, no arrays. Its body runs from `main` on the last line, so
  a truncated `curl | sh` runs nothing. `make e2e` tests it against fake `file://` releases.
- Use invented profile names in examples, tests and docs ("Work", "Personal"). Real profile names identify employers and
  clients.
- The macOS shim (`packaging/macos/`) and the darwin browser paths have never run on a Mac. Say so when touching them.
- `atc tui` (`crates/atc-tui`) is read-only: it never writes the config, the log or any other file, and typed links stay
  in memory. `e` hands the terminal to the user's `$EDITOR`; the editor writes, not atc. Nothing may print to stdout or stderr while it runs. It has never run on a Mac.
- The extension (`extension/`) is plain JavaScript with no build step, tried by hand in Brave Origin on Linux only. Keep
  `// @ts-check` and JSDoc types in every file; `make lint` runs `tsc` on them, and node and `node_modules` exist only
  for that. Its ID is pinned by the `key` in its manifest and must match `atc_core::native::EXTENSION_ID`.

## Agent skills

### Issue tracker

Issues live in GitHub Issues for janbiasi/atc, managed with the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The default five labels: needs-triage, needs-info, ready-for-agent, ready-for-human, wontfix. See
`docs/agents/triage-labels.md`.

### Domain docs

Single-context: `CONTEXT.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
