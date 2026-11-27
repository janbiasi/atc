# macOS support through a small app shim around the same CLI

On macOS a default browser must be an app bundle that declares the http/https schemes, and links arrive as Apple Events
rather than command-line arguments. Instead of a separate Swift implementation, or Objective-C bindings inside atc
itself, a small Swift shim receives the event, reads the sending app (pid → name and bundle id) and runs the bundled
`atc open --source <app> URL`. All routing, config and fallback logic stays in atc, so both OSes share one
implementation and one config.

## Consequences

- OS-specific code is limited to browser paths, source detection and default-browser registration (`#[cfg(target_os)]`),
  plus the shim.
- `atc install` doesn't work on macOS; the user picks the app in System Settings.
- As of the first version, the shim and the macOS browser paths have never been compiled or run on a Mac.
