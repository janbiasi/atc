---
status: proposed
---

# In-browser routing: an extension and a native host that only move links a rule claims

This lifts the deferral in ADR 0001. Links clicked inside the browser never reach the system's URL handler, so atc ships
a browser extension and a native host, `atc native-host`. The extension sends each top-level link navigation to the
host. The host routes the link with the same `route` function and, when a rule sends it to a different target, starts
the browser there. Only after the launch succeeds does the extension close the tab if it hadn't shown a web page before,
or go back if it had.

The in-browser path differs from the external path on purpose:

- **Unmatched links stay.** The default target applies only to links from outside the browser. Applied inside, every
  unmatched click in "Work" would jump to "Personal".
- **No fallback.** The link is already open, so staying where it is already keeps ADR 0003's promise. The host resolves
  only the rule's own target. If the profile is missing, the browser can't be found or the launch fails, the link stays,
  and running the fallback chain would only move it somewhere wrong. The extension also leaves the tab alone when the
  host is missing, errors or doesn't reply.
- **Only links the user clicks or types.** The extension acts on `webNavigation.onCommitted` in the top frame, when the
  transition type is `link` with no transition qualifiers, or `typed` with no qualifier but `from_address_bar`. Pasting
  a work URL into the wrong window is the most common way a link ends up in the wrong profile, so typed URLs move too.
  This skips server and client redirects (OAuth/SSO), back/forward, search suggestions (`generated`), bookmarks, reloads
  and form submissions. A link atc moves, or opens from another app, reaches the browser on its command line. Chromium's
  history API calls such visits `auto_toplevel`, and `webNavigation` has no such type (its nearest is `start_page`), so
  they should commit as neither `link` nor `typed` and should not be routed a second time. That is unverified. If they
  do commit as `link`, an external link sent by a `source` rule could be moved again by a later URL rule, and the host
  would need its own guard, e.g. remembering the links it just opened.
- **The source is the browser.** For an in-browser link the sources are the extension's browser name (e.g. `brave`), the
  same on Linux and macOS. A rule like `source = ["slack"]` never matches inside the browser; `source = ["brave"]`
  matches links clicked in Brave.

## Pairing: atc tells each profile's extension which profile it is in

No supported extension API reveals the profile, and the native host is started the same way from every profile. Chromium
does know the profile and can pass it: a host whose manifest sets `supports_native_initiated_connections` gets
`--reconnect-command`, a command line with `--profile-directory` and `--user-data-dir`. But Chromium only reads that
manifest key with the `OnConnectNative` feature, which is off by default.

So atc assigns the profile instead of discovering it. atc already decides which profile a URL opens in, so `atc pair`
opens the extension's pairing page in each profile with `--profile-directory`, and the page's URL names the browser and
profile folder. The page accepts only a profile the host lists. Opened any other way, it lets the user pick. The
extension keeps the browser name and profile folder in `chrome.storage.local`, which is per profile. An unpaired
extension does nothing. The folder is stored rather than the display name, because users rename profiles and folders
differ between machines but not within one.

Unverified: whether Chromium opens a `chrome-extension://` URL given on its command line. If it doesn't, the manual
picker is the only way to pair.

## Considered options

- **Read `--reconnect-command`:** Chromium's own data, and nothing to click. It needs every browser started with
  `--enable-features=OnConnectNative`, which atc doesn't control. The host could still use it when present.
- **Search the profile folders for a token:** the extension writes a random token to `chrome.storage.local`, and the
  host looks for it in each profile's `Local Extension Settings/<extension id>/` LevelDB files. This works without
  flags, but it depends on Chromium's on-disk layout, and a wrong match would pair the wrong profile without anyone
  noticing.
- **`chrome.identity.getProfileUserInfo` matched against `Local State`:** this only works for profiles signed in to a
  Google account, so never in Brave. `chrome.instanceID` tells profiles apart but can't be mapped to a profile folder.
- **Block the navigation before it starts** (`declarativeNetRequest` rules built from the config, or
  `onBeforeNavigate`): the link would never load in the wrong profile. Rejected for three reasons:
    - **It breaks logins.** Before the request, Chromium doesn't yet say why the navigation happened, so redirects,
      back/forward and reloads that pass a rule's URL would move too, and a sign-in flow through such a URL would break
      in this profile.
    - **It needs a second copy of the rules.** The URL patterns would have to be translated into Chromium's rule format,
      outside `route`.
    - **That copy goes stale.** The extension would have to re-sync it whenever the config changes, and until it does,
      links follow the old rules.

    The cost of acting at commit: a link that moves loads in the wrong profile until the server answers, with that
    profile's cookies. That wait is visible on slow sites.

- **Intercept clicks with a content script:** this knows a click is real before anything loads, but it needs access to
  every site, misses typed URLs, and still needs the rules copied into the extension.
- **A long-lived host over `connectNative`:** saves a process start per click, but an MV3 service worker gets suspended
  and the port with it. `sendNativeMessage` starts a host per message, which the static binary does in milliseconds.

## Consequences

- `atc install` also writes a native-messaging manifest into each installed browser's `NativeMessagingHosts` folder, and
  `atc uninstall` removes it. `atc native-host install` does only that, without touching the default browser. The
  manifest only admits the extension's pinned ID, so a Web Store release needs the same key or a second allowed origin.
- A rule that moves a whole site makes links inside that site jump profiles when clicked in another one. That is
  intended, but it makes rule order and specificity matter more than with external links alone.
- POST navigations are recognised only by the `form_submit` transition type. Chromium notes that not every form
  submission gets it.
