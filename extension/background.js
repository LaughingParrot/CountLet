// Tells Countlet, on this computer, which site is in front. It sends the site's name and nothing else,
// and only while Websites or Private windows is turned on in Countlet.
"use strict";

const api = globalThis.browser ?? globalThis.chrome;
const HOST = "com.countlet.host";
const RETRY_MS = 15000;
const AGAIN_MS = 300;
const OFF = { running: false, sites: false, private: false };

let port = null;
let tried = 0;
let state = OFF;
let last = "";
let looking = false;
let again = false;

function connect(now) {
  if (port || (!now && Date.now() - tried < RETRY_MS)) return;
  tried = Date.now();
  let mine;
  try {
    mine = api.runtime.connectNative(HOST);
  } catch {
    return;
  }
  port = mine;
  mine.onMessage.addListener((m) => {
    if (port !== mine) return;
    if (m?.look === true) {
      // A browser window has come to the front. The browser itself may notice that a little later.
      last = "";
      look();
      setTimeout(look, AGAIN_MS);
      return;
    }
    const was = JSON.stringify(state);
    state = { running: m?.running === true, sites: m?.sites === true, private: m?.private === true };
    if (JSON.stringify(state) !== was) {
      last = "";
      look();
    }
    tellPopup();
  });
  mine.onDisconnect.addListener(() => {
    // Reading it keeps the browser from noting an error.
    void api.runtime.lastError;
    if (port !== mine) return;
    port = null;
    state = OFF;
    last = "";
    tellPopup();
  });
  mine.postMessage({ is: "ask" });
}

function siteOf(address) {
  try {
    const u = new URL(address);
    return u.protocol === "https:" || u.protocol === "http:" ? u.hostname : "";
  } catch {
    return "";
  }
}

async function inFront() {
  let w;
  try {
    w = await api.windows.getLastFocused();
  } catch {
    return { is: "elsewhere" };
  }
  if (!w || !w.focused) return { is: "elsewhere" };
  // Nothing about a private window is looked at.
  if (w.incognito) return { is: "private" };
  const [tab] = await api.tabs.query({ active: true, windowId: w.id });
  if (!tab || !state.sites) return { is: "nothing" };
  const site = siteOf(tab.url);
  return site ? { is: "site", site } : { is: "nothing" };
}

async function look() {
  connect(false);
  if (!port || !(state.sites || state.private)) return;
  if (looking) {
    again = true;
    return;
  }
  looking = true;
  try {
    do {
      again = false;
      const page = await inFront();
      const text = JSON.stringify(page);
      if (port && (state.sites || state.private) && text !== last) {
        port.postMessage(page);
        last = text;
      }
    } while (again);
  } catch {
    // The tab or window closed meanwhile. Its closing brings the next look.
  } finally {
    looking = false;
  }
}

function tellPopup() {
  api.runtime.sendMessage({ connected: !!port, ...state }).catch(() => {});
}

api.windows.onFocusChanged.addListener(look);
api.windows.onRemoved.addListener(look);
api.tabs.onActivated.addListener(look);
api.tabs.onReplaced?.addListener(look);
api.tabs.onUpdated.addListener((id, change, tab) => {
  if (tab.active && (change.url || change.status)) look();
});
api.runtime.onStartup.addListener(() => connect(true));
api.runtime.onInstalled.addListener(() => connect(true));
api.runtime.onMessage.addListener((m, sender) => {
  if (m !== "popup" || sender.id !== api.runtime.id) return;
  connect(true);
  port?.postMessage({ is: "ask" });
  tellPopup();
});
connect(true);
