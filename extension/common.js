// @ts-check
// Shared by the service worker and the pairing page.

/**
 * The pairing: which browser and profile folder this copy of the extension
 * runs in. The host reads `browser` and `profile`; `label` is the display
 * name for the toolbar button.
 * @typedef {{ browser: string, profile: string, label: string }} Here
 */

/** @typedef {{ dir: string, name: string }} ProfileInfo */
/** @typedef {{ name: string, profiles: ProfileInfo[] }} BrowserInfo */

/**
 * The host's replies (atc_core::native::Reply).
 * @typedef {{ type: "hello", version: string, browsers: BrowserInfo[] }
 *   | { type: "stay", why: string }
 *   | { type: "moved", rule: string, target: string }
 *   | { type: "error", error: string }} Reply
 */

// Must match atc_core::native::HOST_NAME.
export const HOST = "io.github.janbiasi.atc";

/**
 * Sends one message to the native host. Rejects when the host is missing or
 * fails to start.
 * @param {{ type: "hello" } | { type: "route", url: string, here: Here }} msg
 * @returns {Promise<Reply>}
 */
export async function ask(msg) {
  return /** @type {Reply} */ (await chrome.runtime.sendNativeMessage(HOST, msg));
}

/**
 * chrome.storage.local is per profile, so each profile keeps its own pairing.
 * @returns {Promise<Here | null>}
 */
export async function getHere() {
  const { here } = await chrome.storage.local.get("here");
  return isHere(here) ? here : null;
}

/** @param {Here | null} here */
export async function setHere(here) {
  if (here) {
    await chrome.storage.local.set({ here });
  } else {
    await chrome.storage.local.remove("here");
  }
}

/** @param {() => void} callback */
export function onHereChanged(callback) {
  chrome.storage.onChanged.addListener((changes, area) => {
    if (area === "local" && "here" in changes) callback();
  });
}

/**
 * @param {unknown} v
 * @returns {v is Here}
 */
function isHere(v) {
  if (typeof v !== "object" || v === null) return false;
  const h = /** @type {Record<string, unknown>} */ (v);
  return (
    typeof h.browser === "string" &&
    h.browser !== "" &&
    typeof h.profile === "string" &&
    h.profile !== "" &&
    typeof h.label === "string"
  );
}

/**
 * Scheme and host only, like atc's own log: link paths carry login tokens.
 * @param {string} url
 */
export function redact(url) {
  try {
    const u = new URL(url);
    return `${u.protocol}//${u.host}`;
  } catch {
    return "(not a URL)";
  }
}

/** @param {unknown} e */
export function message(e) {
  return e instanceof Error ? e.message : String(e);
}
