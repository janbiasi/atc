# atc

A Go CLI that acts as the system's default browser and opens each link in the right Chromium profile. See `README.md` for usage and `CONTEXT.md` for the vocabulary.

## Working on atc

- Keep `internal/route` pure: routing takes the config, the URL and the sources, and returns a target. Launching and fallback live in `internal/opener`. Every entry point (CLI, macOS shim via the CLI, future native host or GUI) goes through these two, so `cmd/` stays a thin wrapper.
- OS-specific code lives behind Go build tags (`_linux.go`, `_darwin.go`, `_other.go`). `make test` also vets for darwin, so a macOS-only break shows up on Linux.
- Every command is a Makefile target; devenv tasks and hooks only call `make`.
- Test against stubs only: `make e2e` runs a stub browser and xdg-open in temporary XDG dirs. Running `atc install` or `atc open` for real changes the developer's default browser or opens tabs in their running browser.
- atc only reads the config (it is usually a symlink into a dotfiles repo). State goes to `~/.local/state/atc`.
- The log records scheme and host only, because link paths carry login tokens.
- Use invented profile names in examples, tests and docs ("Work", "Personal"). Real profile names identify employers and clients.
- The macOS shim (`build/package/macos/`) and the darwin browser paths have never run on a Mac. Say so when touching them.

## Agent skills

### Issue tracker

Issues live in GitHub Issues for janbiasi/atc, managed with the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The default five labels: needs-triage, needs-info, ready-for-agent, ready-for-human, wontfix. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `CONTEXT.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
