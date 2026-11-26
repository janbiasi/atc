# Rust for the router and the config editor, in one Cargo workspace

atc started as a Go CLI. The planned config editor changed the trade-off: it must edit the shared config without losing comments or order (ADR 0007), which `toml_edit` (Cargo's own format-preserving TOML editor) does well and Go's TOML libraries don't. The editor will be built with gpui. The router and the editor must agree exactly on config loading, rule matching and profile lookup (ADR 0006), so they share one core library in a Cargo workspace instead of living in two languages. The rewrite happened while the router was still about 1,500 lines.

## Considered options

- Go router plus a Rust editor: no rewrite, but config semantics would exist twice or the editor would depend on `atc --json` for everything it shows.
- Go everywhere (Wails or Fyne editor): one language, but comment-preserving TOML edits in Go are immature.

## Consequences

- Go's free macOS cross-builds are gone; macOS builds happen on a Mac or in CI.
- gpui is pre-1.0 (the last crates.io release, 0.2.2, is from October 2025; most users pin Zed's git repo), so expect breaking changes. That risk is limited to the editor crate.
- It may later be possible for the gpui editor to also receive macOS link events and replace the Swift shim (ADR 0004). That is unverified.
