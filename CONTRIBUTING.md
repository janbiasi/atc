# Contributing to atc

> [!NOTE]
> atc is a personal project and doesn't take issues or pull requests from others for now. This guide is for the
> maintainer, coding agents and anyone working on a fork. Report security problems as described in
> [SECURITY.md](SECURITY.md).

Before changing code, read:

- [CONTEXT.md](CONTEXT.md) for the vocabulary (rule, source, target, profile vs. profile folder, fallback, overlay,
  router, config editor). Use those words in code, tests, issues and commits.
- [docs/adr/](docs/adr/) for the decisions that shape the code, such as why the router never drops a link or how rules
  match.
- [AGENTS.md](AGENTS.md) for the working rules. They are written for coding agents but apply to everyone, for example
  "the browser gets the URL exactly as received" or "use invented profile names".

Issues live in GitHub Issues on `janbiasi/atc`.

## Development environment

Install Nix and [devenv](https://devenv.sh/), then enter the environment:

```sh
devenv shell        # or, with direnv: direnv allow (once)
```

It provides a stable Rust toolchain with rust-analyzer, rustfmt and clippy, the `aarch64-apple-darwin` and
`*-unknown-linux-musl` targets, xdg-utils, shellcheck, actionlint, zizmor, rsvg-convert and make. Cargo exists only
inside this shell, so run commands there or through `devenv tasks run`.

Commit `Cargo.lock` and `devenv.lock` with dependency changes. Add crates with `cargo add` so versions come from the
registry.

## Commands

Every command is a Makefile target. The devenv tasks and git hooks only call `make`, so the shell, the hooks and CI run
the same thing.

| make                    | devenv task     | what it does                                                                       |
| ----------------------- | --------------- | ---------------------------------------------------------------------------------- |
| `make build`            | `rust:build`    | debug build, copied to `bin/atc`                                                   |
| `make test`             | `rust:test`     | unit tests; on Linux also type-checks the macOS build                              |
| `make lint`             | `rust:lint`     | `rustfmt --check`, clippy (Linux, macOS), shellcheck, actionlint, zizmor, `tsc`    |
| `make e2e`              | `rust:e2e`      | end-to-end scripts in `tests/e2e/` (Linux only)                                    |
| `make fmt`              | `rust:fmt`      | format the Rust code                                                               |
| `make bench`            |                 | time `atc test` as a fresh process per link, on several configs (musl on Linux)    |
| `make bench-compare`    |                 | the same, against atc built at `BASE=<commit>`, the two alternating (CI uses it)   |
| `make install`          | `atc:install`   | static build to `~/.local/bin/atc`, made the default browser (changes your system) |
| `make uninstall`        | `atc:uninstall` | restore the previous default browser                                               |
| `make icons`            |                 | render the light and dark icon PNGs from `assets/icon/`, the extension's too       |
| `make macos-app`        | `macos:app`     | build `dist/atc.app` (macOS only, untested)                                        |
| `make native-host-dev`  |                 | register `bin/atc` as the extension's host (changes your browsers)                 |
| `make release-artifact` |                 | build this machine's release asset into `dist/` (CI uses it)                       |

Before opening a pull request, run `make lint test e2e`.

### Git hooks

Entering the shell installs pre-commit hooks:

- whitespace and end-of-file fixers
- `rust:lint` and `rust:test`, when a staged change touches `*.rs` or `Cargo.*`

The fixers rewrite files and fail the commit. Stage their changes and commit again. The hooks are configured in
`devenv.nix`; the generated `.pre-commit-config.yaml` is ignored.

## Trying atc without changing your system

atc's real job is changing your default browser and opening tabs in your running browser, so be deliberate about running
it for real.

- `./bin/atc test URL` shows which rule matches and the exact command it would run, without opening anything.
- `./bin/atc tui` does the same as you type, and also follows the log and shows `atc check`. It never opens a link.
  `--source slack` simulates the app that opened the link.
- `ATC_CONFIG=examples/config.toml ./bin/atc check` validates a config against the browsers and profiles on your
  machine.
- `./bin/atc install --dry-run` prints what registration would do.
- To use your build for real, run `make install`. `atc uninstall` puts the previous browser back.

## Tests

**Unit tests** live next to the code (`#[cfg(test)]` modules) and use `tempfile` for anything on disk. Table tests are
the norm for routing and matching, so add a row rather than a new test where one fits.

**End-to-end scripts** in `tests/e2e/` take the binary to test as an argument, so they work with any build, including
the static release binary:

- `route.sh`: routing, fallbacks and logging, against a stub browser.
- `xdg-open.sh`: the real system path (`atc install`, then `xdg-open URL`, `atc.desktop`, atc, stub browser) and
  uninstall.
- `installer.sh`: `install.sh` and `atc update`, against fake releases served from `file://` URLs.
- `native-host.sh`: the native host, spoken to the way the browser does, plus `atc pair` and the host manifests.

They run in a temporary `HOME` and XDG dirs, with decoy browsers on `PATH`, so they never touch your session. Keep it
that way: a new case uses the script's `pass`/`fail`/`check` helpers and the stubs, never a real browser or your real
config. Each script exits non-zero if any check fails.

## Code layout

A Cargo workspace:

- `crates/atc`: the router binary. Argument parsing and output only.
- `crates/atc-tui`: `atc tui`, the read-only terminal UI (ratatui). `app` holds the state and handles keys, `ui` draws
  it, so the tests drive keys and render into ratatui's `TestBackend` without a terminal. `theme` holds the palettes
  and reads `theme.toml` (ADR 0010).
- `crates/atc-core`: everything else, shared with the planned config editor:
    - `route`: the pure decision function `route(config, url, sources)`, and `explain`, which shows how each rule fared
      for `atc test` and the TUI. No I/O.
    - `opener`: turns a decision into a running browser, with the fallback chain.
    - `browser`: built-in browsers per OS, profile lookup from `Local State`, launching.
    - `config`: loading the config and the overlay; config and state paths.
    - `source`: which app opened the link (Linux: `/proc`).
    - `install`: default-browser registration (Linux: xdg-mime).
    - `update`: the install record and handing off to `install.sh`.
    - `native`: the native host for the extension: protocol, the stay-or-move decision for in-browser links, pairing
      URLs, host manifests.
- `install.sh`: installer and updater (POSIX sh).
- `extension`: the browser extension, plain JavaScript with `// @ts-check` (see `extension/README.md`).
- `packaging/macos`: the Swift shim and `Info.plist` for `atc.app`.
- `tests/e2e`: the end-to-end scripts.
- `assets/icon`: the icon masters, `atc.svg` and its dark-mode twin `atc-dark.svg`. Change both together.

OS-specific code sits behind `#[cfg(target_os = ...)]`. Linux and macOS are the supported platforms. Keep `crates/atc`
thin: logic that the config editor or a native host would also need belongs in `atc-core`.

## macOS

The macOS parts (the shim, `atc.app`, the browser paths in `browser.rs`, the installer's app layout) have not run on a
Mac yet. If you have one, testing them is the most useful contribution right now.

On a Mac, `make macos-app` needs Xcode (`swiftc`, `iconutil`, `codesign`, and `actool` for the dark-mode icon) and
builds `dist/atc.app`. Builds inside devenv may link libraries from `/nix/store`, which is fine locally but not for
distribution. That's why the release workflow builds the macOS asset with the runner's own toolchain, and
`make release-artifact` refuses a binary that links into `/nix/store`.

## Releasing

Releases are cut by the maintainer, not by contributors. Write commit messages as
[Conventional Commits](https://www.conventionalcommits.org): the changelog is generated from them, and only `feat`,
`fix`, `perf` and breaking changes (`feat!:`, or a `BREAKING CHANGE:` footer) appear in it.

1. On a clean, up-to-date `main`, run `make release NEXT=0.2.0`. It runs `make lint test e2e`, sets the version in
   `Cargo.toml`, `Cargo.lock` and `extension/manifest.json` (the CLI and the extension share one version), writes
   `CHANGELOG.md` with [git-cliff](https://git-cliff.org) (configured in `cliff.toml`), commits and tags `v0.2.0`,
   both signed with your git signing key.
   `NEXT` is the version to release, plain `X.Y.Z`; it isn't the Makefile's `VERSION`, which is the tag a release build
   is for.
2. Check the commit and `CHANGELOG.md`. To back out: `git tag -d v0.2.0 && git reset --hard HEAD~1`.
3. Push both: `git push --atomic origin main v0.2.0`.
4. Approve the `release` environment's deployment in the workflow run.

Only the maintainer can release, through two repository settings. GitHub only offers both for public repositories on
the Free plan, so they take effect once the repository is public; until then, only collaborators can push tags at all.

- A tag ruleset for `refs/tags/v*` that restricts creations, updates and deletions, with only the Repository admin
  role allowed to bypass it. Nobody else can push a release tag.
- The `release` environment, with the maintainer as required reviewer and a deployment tag rule for `v*`. The job that
  publishes the release waits for that approval, even if a tag gets pushed.

A check inside the workflow (on `github.actor`, say) would not help: a tag runs the workflow file as it is in the
tagged commit, so whoever pushes the tag picks the checks.

[`cicd.yml`](.github/workflows/cicd.yml) lints, tests and builds on every pull request and every push to `main`, with the
Nix store and cargo's dependencies cached between runs. A `v*` tag runs
[`release.yml`](.github/workflows/release.yml) instead, which builds from scratch without any cache and publishes a
GitHub release with:

- `atc-x86_64-unknown-linux-musl.tar.gz` and `atc-aarch64-unknown-linux-musl.tar.gz` (static binaries)
- `atc-aarch64-apple-darwin.tar.gz` (`atc.app`)
- `install.sh` and `SHA256SUMS`
- a build provenance attestation for every file in `SHA256SUMS`, signed by
  [`actions/attest`](https://github.com/actions/attest) and stored with the repository, not as an asset

Its notes are the tag's section of `CHANGELOG.md`. Each asset is built with `make release-artifact` on a native runner.
A tag that doesn't match the Cargo version, or an extension version that doesn't match either, fails the build.
`install.sh` downloads from the release, so the repository must be public for it to work. Attestations need that too:
GitHub only signs them for public repositories outside Enterprise Cloud, so while the repository is private the
release job fails at the attestation step.

`install.sh` checks the attestation with `gh attestation verify` when gh is installed and logged in, requiring
`--repo`, `--signer-workflow .github/workflows/release.yml` and `--source-ref refs/tags/<tag>`. `atc update` checks
the `install.sh` it downloads the same way, without `--source-ref` because it doesn't know the latest tag
(`atc_core::update::RELEASE_WORKFLOW`). Renaming `release.yml` or attesting from another workflow makes both checks
fail for everyone with gh, so change both along with it.

## Documentation

- `README.md`: for users. Installing, configuring, limitations.
- `CONTRIBUTING.md`: for developers. This file.
- `docs/how-it-works.md`: how a link is routed, with flowcharts. Update the charts when routing, fallback or profile
  lookup changes.
- `CONTEXT.md`: the glossary, and nothing else. No implementation details.
- `docs/adr/`: decisions that are hard to reverse, surprising without context, and the result of a real trade-off. Skip
  an ADR when any of the three is missing.
- `AGENTS.md`: working rules for coding agents.

## Commits and pull requests

Keep changes focused. Write commit subjects in the imperative ("Add app icon"), and explain the why in the body when it
isn't obvious. A pull request should pass `make lint test e2e`, and should say what you couldn't test, for example
anything macOS-only.
