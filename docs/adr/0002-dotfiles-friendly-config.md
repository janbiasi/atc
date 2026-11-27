# Config lives in ~/.config/atc on every OS and names profiles by display name

The config is meant to be shared across Linux and macOS machines through a dotfiles repo (stow into `$HOME`). So it is
always `~/.config/atc/config.toml` (honouring `$XDG_CONFIG_HOME` and `$ATC_CONFIG`), also on macOS, where
`~/Library/Application Support` would be the platform default. atc never writes to it, so it can be a symlink. Rules
name profiles by the display name ("Work"), and atc finds the profile folder from the browser's `Local State` on each
machine, because folders like `Profile 3` differ between machines. Profile folder names are accepted too, for profiles
with duplicate display names. Machine-specific differences go in the overlay (`config.local.toml`), which stays out of
git.

The planned config editor is the one exception to "never writes": it edits the config in place, keeping its formatting
(ADR 0007). The router stays read-only.

## Consequences

- A profile or browser missing on one machine is a warning (`atc check`) plus a fallback at runtime, not an error.
- State (log, remembered previous default browser) goes to `~/.local/state/atc`, never next to the config.
