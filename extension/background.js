// @ts-check
// Sends links clicked or typed in this profile to atc's native host and closes the
// tab once atc has opened the link elsewhere (docs/adr/0009-in-browser-routing.md).
//
// The extension never decides anything itself: the host routes with the same
// rules as external links. Whenever something is unclear (not paired, host
// missing, error, no reply) the tab is left alone, so no link is ever lost.
//
// Every top-frame commit is logged to the service worker's console
// (chrome://extensions > atc > "service worker"), scheme and host only, so
// you can see why a link did or didn't move.

import { ask, getHere, message, onHereChanged, redact } from "./common.js";

// Tabs that haven't shown a web page yet: opened by a link (target=_blank,
// middle click) or by the user (a new tab, then a pasted URL). A moved link in
// such a tab closes the tab; in any other tab it goes back to the page before.
// Kept in memory only: if the service worker restarted in between, the tab
// goes back instead, which never closes a tab that has history.
/** @type {Set<number>} */
const freshTabs = new Set();

chrome.tabs.onCreated.addListener(({ id }) => {
  if (id !== undefined) freshTabs.add(id);
});

chrome.tabs.onRemoved.addListener((tabId) => freshTabs.delete(tabId));

chrome.webNavigation.onCommitted.addListener(async (nav) => {
  if (nav.frameId !== 0) return;
  // The browser's own pages (the new tab page) don't make a tab used.
  const fresh = freshTabs.has(nav.tabId);
  if (!isBrowserPage(nav.url)) freshTabs.delete(nav.tabId);

  const what = `${nav.transitionType} [${nav.transitionQualifiers.join(",")}] ${redact(nav.url)}`;
  if (!shouldRoute(nav)) {
    console.info(`atc: ignored ${what}`);
    return;
  }

  const here = await getHere();
  if (!here) {
    console.info(`atc: not paired, ignored ${what}`);
    return;
  }

  let reply;
  try {
    reply = await ask({ type: "route", url: nav.url, here });
  } catch (e) {
    console.warn(`atc: native host unavailable for ${what}: ${message(e)}`);
    return;
  }
  console.info(`atc: ${what} ->`, reply);
  if (reply?.type !== "moved") return;

  try {
    if (fresh) {
      await chrome.tabs.remove(nav.tabId);
    } else {
      await chrome.tabs.goBack(nav.tabId);
    }
  } catch {
    // The tab is gone or has no history; the link is open elsewhere anyway.
  }
});

/**
 * Only top-level pages the user asked for: a clicked link, or a URL typed or
 * pasted into the address bar. No redirects (OAuth/SSO logins),
 * back/forward, search suggestions ("generated"), bookmarks, reloads or form
 * posts.
 * UNVERIFIED: links atc opens arrive on the browser's command line and are
 * expected to commit as neither "link" nor "typed", so they aren't routed a
 * second time. The "ignored" lines in the console show what they commit as.
 * @param {chrome.webNavigation.WebNavigationTransitionCallbackDetails} nav
 */
function shouldRoute(nav) {
  if (!/^https?:/.test(nav.url)) return false;
  const q = nav.transitionQualifiers;
  switch (nav.transitionType) {
    case "link":
      return q.length === 0;
    case "typed":
      return q.every((x) => x === "from_address_bar");
    default:
      return false;
  }
}

/** @param {string} url */
function isBrowserPage(url) {
  return /^(about|chrome|chrome-search|brave|edge|vivaldi):/.test(url);
}

// ---- pairing state on the toolbar button ----

async function showPairing() {
  const here = await getHere();
  await chrome.action.setBadgeText({ text: here ? "" : "?" });
  await chrome.action.setTitle({
    title: here ? `ATC: ${here.label}` : "ATC: not paired, click to set this profile",
  });
}

chrome.action.onClicked.addListener(() => chrome.runtime.openOptionsPage());

chrome.runtime.onInstalled.addListener(async ({ reason }) => {
  await showPairing();
  if (reason === "install" && !(await getHere())) {
    chrome.runtime.openOptionsPage();
  }
});

chrome.runtime.onStartup.addListener(showPairing);
onHereChanged(showPairing);
