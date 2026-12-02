# atc

atc stands in as the system's default browser and sends each link to the right browser profile, like Arc's Air Traffic
Control, for Chromium-based browsers.

## Language

### Links and rules

**Link**:
A URL (or local HTML file) that another app asks the system to open.
_Avoid_: request, navigation

**Source**:
The app that opened a link, identified by process name on Linux and by app name or bundle id on macOS.
_Avoid_: origin, caller, sender, referrer

**Rule**:
A named set of URL patterns and source patterns pointing at a target. It matches when one of its URL patterns and one of
its source patterns match; an empty list doesn't constrain. The first matching rule wins.
_Avoid_: filter, route, policy

**URL pattern**:
A domain (which includes its subdomains), an optional path prefix, `*` wildcards, or a `re:` regular expression, matched
against the parsed URL.
_Avoid_: match string, glob

**Routing**:
Deciding which target a link goes to. It never touches the system.
_Avoid_: dispatching, resolving

### Where links go

**Browser**:
A Chromium-based browser atc can start, either built-in (brave, brave-origin, chrome, chromium, vivaldi, edge) or
defined in the config.
_Avoid_: app, client

**Profile**:
A browser profile, named by the display name the user sees in the browser's profile menu (e.g. "Work").
_Avoid_: space, workspace, account, user

**Profile folder**:
The folder the browser stores a profile in (`Default`, `Profile 3`). It differs between machines, so it is found from
the profile at launch time.
_Avoid_: profile id, profile directory name

**Target**:
A browser plus an optional profile.
_Avoid_: destination

**Default target**:
The target for links no rule matches.

**Fallback**:
Opening a link in the default target, or in the detected browser, when its target can't be launched.
_Avoid_: retry, error handling

### Configuration

**Config**:
The shared rule file at `~/.config/atc/config.toml`, kept in dotfiles. The router only reads it; the config editor edits
it in place.

**Overlay**:
The machine-specific `config.local.toml` next to the config. Its rules run first and its default target and browsers
override the config's.
_Avoid_: local config, override file

### Platform pieces

**Router**:
The part of atc that receives links from the system, routes them and launches the browser. It only ever reads the
config.
_Avoid_: daemon, handler, CLI (when meaning the role)

**Config editor**:
The planned desktop app for viewing and changing rules, profiles and the default target. It saves changes into the
config or the overlay they came from.
_Avoid_: GUI, settings app, manager, control panel

**TUI**:
The read-only terminal UI (`atc tui`) for trying links against the rules, following the log and checking this machine.
It never changes the config, so it is not the config editor.
_Avoid_: dashboard, console

**Shim**:
The small macOS app that receives links as Apple Events and hands them, with their source, to atc.
_Avoid_: wrapper, launcher

**Installer**:
`install.sh`, the script that installs atc from a release and, run by `atc update`, updates it.
_Avoid_: setup script, bootstrap, updater

**Install record**:
What the installer writes to say it installed atc, which version, and where. `atc update` only acts on an install that
has one.
_Avoid_: marker, receipt, manifest

**Extension**:
atc's browser extension, installed in each profile. It sends links clicked inside the browser to the native host and
closes the tab once the link has moved.
_Avoid_: plugin, add-on

**Native host**:
The atc mode the extension talks to (`atc native-host`). It routes in-browser links and starts the browser for those
that move.
_Avoid_: helper, daemon

**In-browser link**:
A link clicked, or a URL typed into the address bar, inside a browser profile rather than opened by another app. It
moves only when a rule matches; otherwise it stays where it is.
_Avoid_: internal link

**Pairing**:
Telling a profile's extension which browser and profile it runs in. Extensions can't find this out themselves, so atc
assigns it.
_Avoid_: registration, setup
