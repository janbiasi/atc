# The config editor edits the shared config in place and keeps its formatting

A planned desktop config editor will change rules where they live: rules from the config are saved to `config.toml`
(through the dotfiles symlink, so a change becomes a dotfiles commit), and rules from the overlay are saved to
`config.local.toml`. Writing only to the overlay was rejected because rules made in the editor would never reach other
machines, and a read-only editor would leave the main job, editing rules, to the text file. The router itself still
never writes the config (ADR 0002).

Saving must be a surgical edit, not a re-serialisation: comments, blank lines, key order and rule order stay as the user
wrote them.

## Consequences

- Rule order is precedence (ADR 0006), so the editor only reorders rules when the user moves one.
- Rules whose profile or browser doesn't exist on this machine are shown as "not on this machine" and saved unchanged.
- The editor must write through the symlink rather than replacing it with a regular file.
- The config library has to support format-preserving edits, which narrows the choice of TOML library (and is an input
  to the implementation language).
