// @ts-check
// The pairing page. `atc pair` opens it in each profile with
// #browser=...&profile=... in the URL, because atc chose the profile it
// opened the page in. Opened any other way, the user picks the profile.

import { ask, getHere, message, setHere } from "./common.js";

/** @import { BrowserInfo, Here } from "./common.js" */

/**
 * @template {HTMLElement} T
 * @param {string} id
 * @param {new () => T} type
 * @returns {T}
 */
function byId(id, type) {
  const el = document.getElementById(id);
  if (!(el instanceof type)) throw new Error(`options.html has no #${id}`);
  return el;
}

const status = byId("status", HTMLParagraphElement);
const form = byId("form", HTMLFormElement);
const list = byId("browsers", HTMLDivElement);
const unpair = byId("unpair", HTMLButtonElement);

/**
 * Shows a status line; `kind` picks its colour in options.html.
 * @param {string} text
 * @param {"info" | "ok" | "error"} [kind]
 */
function say(text, kind = "info") {
  status.textContent = text;
  status.dataset.kind = kind;
}

/** @returns {HTMLInputElement[]} */
function radios() {
  return [...form.querySelectorAll("input[name=profile]")].filter(
    (el) => el instanceof HTMLInputElement,
  );
}

async function load() {
  let hello;
  try {
    hello = await ask({ type: "hello" });
  } catch (e) {
    say(
      `Can't reach atc (${message(e)}). Run "atc install" or ` +
        '"atc native-host install", which register atc with your browsers, then reload this page.',
      "error",
    );
    return;
  }
  if (hello.type !== "hello") {
    say(`atc answered unexpectedly: ${JSON.stringify(hello)}`, "error");
    return;
  }

  // Only accept a profile atc itself lists, so a stale or hand-edited link
  // can't pair the extension with a profile that doesn't exist.
  const assigned = fromFragment(hello.browsers);
  if (assigned) {
    await setHere(assigned);
    history.replaceState(null, "", location.pathname);
  }

  const here = await getHere();
  list.replaceChildren(
    ...hello.browsers
      .filter((b) => b.profiles.length > 0)
      .map((b) => browserFieldset(b, here)),
  );
  form.hidden = false;
  if (assigned) {
    say(`Paired with ${assigned.label} by atc. You can close this tab.`, "ok");
  } else {
    if (here) {
      say(`Paired with ${here.label} (atc ${hello.version}).`, "ok");
    } else {
      say(`Not paired yet (atc ${hello.version}). Run "atc pair", or pick this window's profile below.`);
    }
  }
}

/**
 * The pairing `atc pair` put in the URL, if atc lists that profile.
 * @param {BrowserInfo[]} browsers
 * @returns {Here | null}
 */
function fromFragment(browsers) {
  const params = new URLSearchParams(location.hash.slice(1));
  const browser = params.get("browser");
  const dir = params.get("profile");
  const profile = browsers
    .find((b) => b.name === browser)
    ?.profiles.find((p) => p.dir === dir);
  if (!browser || !profile) return null;
  return { browser, profile: profile.dir, label: `${browser}/${profile.name}` };
}

/**
 * @param {BrowserInfo} browser
 * @param {Here | null} here
 */
function browserFieldset(browser, here) {
  const fs = document.createElement("fieldset");
  const legend = document.createElement("legend");
  legend.textContent = browser.name;
  fs.append(legend);
  for (const p of browser.profiles) {
    const label = document.createElement("label");
    const input = document.createElement("input");
    input.type = "radio";
    input.name = "profile";
    input.value = JSON.stringify({
      browser: browser.name,
      profile: p.dir,
      label: `${browser.name}/${p.name}`,
    });
    input.checked = here?.browser === browser.name && here?.profile === p.dir;
    const dir = document.createElement("span");
    dir.className = "dir";
    dir.textContent = ` (${p.dir})`;
    label.append(input, ` ${p.name}`, dir);
    fs.append(label);
  }
  return fs;
}

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  const picked = radios().find((r) => r.checked);
  if (!picked) {
    say("Pick a profile first.", "error");
    return;
  }
  /** @type {Here} */
  const here = JSON.parse(picked.value);
  await setHere(here);
  say(`Paired with ${here.label}.`, "ok");
});

unpair.addEventListener("click", async () => {
  await setHere(null);
  for (const r of radios()) r.checked = false;
  say("Not paired: links clicked in this profile stay here.");
});

load();
