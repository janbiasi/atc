# atc extension

Moves links you click inside the browser to the profile your atc rules pick. It does no routing itself: it asks the
native host (`atc native-host`), so rules behave the same as for links from other apps. Design and trade-offs:
`docs/adr/0009-in-browser-routing.md`.

**Status: draft.** Tried by hand in Brave Origin on Linux; not yet on macOS or in other browsers. The host side is
covered by `make test` and `tests/e2e/native-host.sh`; the extension has no automated tests.

## No server

The browser starts `atc` itself, once per message, and talks to it over stdin and stdout. Nothing listens on a port and
nothing keeps running. The manifest that `atc native-host install` writes into each browser's `NativeMessagingHosts`
folder tells the browser where the `atc` binary is, and that only this extension may start it.

## Try it from a checkout

This leaves your default browser and your installed atc alone.

1. `make native-host-dev` builds `bin/atc`, renders the extension's icons into `icons/` (generated and gitignored;
   Chrome won't load the extension without them, `make icons` does only this), and registers `bin/atc` as the host with
   every installed browser. `bin/atc native-host install --dry-run` lists the files it writes;
   `bin/atc native-host uninstall` removes them.
2. In each profile you want to test, open `brave://extensions` (or `chrome://extensions`), turn on developer mode and
   "Load unpacked" this folder. The ID shown must be `fcobndelpkknfinjiekjpiigdnidmgpn`. Before you remove this
   checkout, run `bin/atc native-host uninstall`, or the browsers keep pointing at its `bin/atc`.
3. `bin/atc pair --dry-run brave-origin` (a browser name from `bin/atc profiles`) shows what it would open; without
   `--dry-run` it opens the pairing page in every profile of that browser (with no browser named, in every profile of
   every installed browser, starting browsers that aren't running). Each page should say "Paired with brave/Work by atc"
   (or similar). Profiles without the extension show an error page; close those. If no profile pairs this way, pair by
   hand: click the toolbar button and pick the profile.
4. Open the service worker console (extension details, "service worker") and click or paste links. Every top-frame page
   is logged with its transition type, qualifiers, scheme and host, and the host's reply.

What to look for:

- A link a rule sends to another profile opens there, whether clicked or typed into the address bar. The tab closes if
  it was new (a link opened it, or you pasted into a new tab) and goes back otherwise. Unmatched links stay.
- **The most important check:** what a link atc opens commits as in its new profile. The console should show it as
  `ignored`, not as a `link` or `typed` that gets routed again. Check both a moved in-browser link and one from another
  app (`bin/atc open --source slack https://...`).
- Logins (OAuth/SSO redirects) never move.
- `~/.local/state/atc/atc.log` shows an `in-browser` line for each move.

## Type checking

The JavaScript is loaded as is: no build step, no bundler. Each file starts with `// @ts-check` and uses JSDoc types,
and `make lint` runs `tsc -p extension` against `@types/chrome` (pinned in the root `package.json`). TypeScript never
emits anything.

## The ID and key

`manifest.json` has a `key`, so the extension ID is the same wherever it is loaded: `fcobndelpkknfinjiekjpiigdnidmgpn`.
It must match `atc_core::native::EXTENSION_ID`, because the host manifest only admits that origin; the e2e test checks
this. The matching private key is `extension-key.pem` at the repository root, outside this folder so a zip of it can't
ship the key. It is gitignored. Keep it safe: you need it to publish to the Chrome Web Store under the same ID.

## Open questions

- Whether Chromium opens a `chrome-extension://` URL given on its command line, which `atc pair` relies on.
- What transition type a link gets when atc hands it to a running browser (see "What to look for").
- A form POST without the `form_submit` transition type would be moved as a GET (Chromium says not every form submission
  gets that type).
- `freshTabs` lives in the service worker's memory. If the worker is suspended between a tab's creation and its first
  page, a moved link goes back instead of closing the tab, leaving the new tab page behind.
- Flatpak and Snap browsers keep `NativeMessagingHosts` in a different place and sandbox the host. They aren't handled.
- The macOS manifest paths come from the browser registry and have never run on a Mac.
