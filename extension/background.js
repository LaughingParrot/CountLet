// Tells CountLet, on this computer, which site is in front. It sends the site's name, and only while Websites or
// Private windows is turned on in CountLet. If the user has named a part of a site in CountLet, such as
// video.example/shorts, it also says when that part is shown. Of a page of the browser itself it says the first word,
// such as "downloads". Nothing else of any address leaves the browser. Of a private window it says only that it is in
// use, and that only if the user has allowed the extension there.
// While CountLet's pause screen covers a site, it mutes the tabs of that site and no others.
// It says whether one of the sites that the user calls with can be heard, but not which one, so that no call is covered.
// For "Add to chat" it asks CountLet for the usage and hands it to the extension's own small window.
"use strict";

// Firefox loads both scripts by itself.
if (typeof importScripts === "function") importScripts("pages.js");

const api = globalThis.browser ?? globalThis.chrome;
const HOST = "com.countlet.host";
const RETRY_MS = 15000;
const AGAIN_MS = 300;
// So long an unknown page is in front before the question about it opens by itself.
const PATIENCE_MS = 10000;
const AMBER = "#eaaa14";
const OFF = { running: false, sites: false, private: false };

let port = null;
let tried = 0;
let state = OFF;
let last = "";
let looking = false;
let again = false;
// The sites under a pause screen, and the parts of sites that the user has named.
let quiet = [];
let parts = [];
// The sites that the user calls with, and whether CountLet was told that one of them can be heard.
let calls = [];
let calling = false;
// The pages of the browser for which the user has to say where their time counts, those of them that wait until the user
// looks, and the categories. Nothing if this CountLet does not know such pages.
let asks = null;
let later = [];
let categories = [];
// The page of the browser that is in front, and the wait until the question about it opens.
let page = null;
let offer = null;
// Those who asked for the usage, in the order in which CountLet answers.
let waiting = [];
// The windows for which CountLet knows a site, and what it was.
const told = new Map();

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
    if (m?.usage) {
      waiting.shift()?.(m.usage);
      return;
    }
    if (m?.look === true) {
      // A browser window has come to the front. The browser itself may notice that a little later.
      last = "";
      look();
      setTimeout(look, AGAIN_MS);
      return;
    }
    if (m?.check === true) {
      tellAccess();
      return;
    }
    const was = JSON.stringify([state, parts, !asks]);
    state = { running: m?.running === true, sites: m?.sites === true, private: m?.private === true };
    parts = words(m?.parts).filter((p) => p.includes("/"));
    asks = state.sites && Array.isArray(m?.asks) ? words(m.asks) : null;
    later = words(m?.later);
    categories = words(m?.pages);
    if (JSON.stringify([state, parts, !asks]) !== was) {
      last = "";
      told.clear();
      look();
      if (m?.access === true) tellAccess();
    }
    mark();
    quiet = words(m?.quiet);
    calls = words(m?.calls);
    hushAll();
    lookForCall();
    tellPopup();
  });
  mine.onDisconnect.addListener(() => {
    // Reading it keeps the browser from noting an error.
    void api.runtime.lastError;
    if (port !== mine) return;
    port = null;
    waiting.splice(0).forEach((answer) => answer({ failed: true }));
    state = OFF;
    last = "";
    told.clear();
    quiet = [];
    calls = [];
    calling = false;
    asks = null;
    mark();
    hushAll();
    tellPopup();
  });
  mine.postMessage({ is: "ask" });
}

function askUsage(days, answer) {
  connect(true);
  if (!port) return answer({ failed: true });
  waiting.push(answer);
  port.postMessage({ is: "usage", from: days?.from, to: days?.to });
}

function words(list) {
  return Array.isArray(list) ? list.filter((a) => typeof a === "string") : [];
}

// Whether the user has allowed the extension in private windows.
async function tellAccess() {
  const allowed = await api.extension.isAllowedIncognitoAccess().catch(() => false);
  port?.postMessage({ is: "access", private: allowed === true });
}

// Shows on the icon how many questions are open, and opens the one about the page in front once.
function mark() {
  const icon = api.action ?? api.browserAction;
  const count = asks?.length ?? 0;
  icon.setBadgeBackgroundColor({ color: AMBER });
  icon.setBadgeText({ text: count ? String(count) : "" });
  const wanted = asks?.includes(page) && !later.includes(page) ? page : null;
  if (offer?.page === wanted) return;
  clearTimeout(offer?.timer);
  offer = wanted ? { page: wanted, timer: setTimeout(ask, PATIENCE_MS, wanted) } : null;
}

async function ask(wanted) {
  // Some browsers open it only after a click. The number on the icon stays in any case.
  await (async () => (api.action ?? api.browserAction).openPopup())().catch(() => {});
  tellPlace(wanted);
}

// Without a category the question waits until the user looks.
function tellPlace(page, category) {
  port?.postMessage({ is: "answer", page, category });
}

// The site and the path of an address, without what follows ? or #.
function placeOf(address) {
  try {
    const u = new URL(address);
    if (u.protocol !== "https:" && u.protocol !== "http:") return null;
    return { site: u.hostname, path: u.pathname.toLowerCase() };
  } catch {
    return null;
  }
}

// Whether a place lies in what the user has named: site.example also means mail.site.example and
// site.example/images, and site.example/images also means site.example/images/a, but not /images2.
function isWithin(place, named) {
  const wide = placeOf(`https://${named}`);
  if (!wide) return false;
  const [site, whole] = [bare(place.site), bare(wide.site)];
  if (site !== whole && !site.endsWith(`.${whole}`)) return false;
  const start = wide.path.replace(/\/+$/, "");
  const path = place.path.replace(/\/{2,}/g, "/");
  return !start || path === start || path.startsWith(`${start}/`);
}

// What CountLet may know of a place: its site, and the longest part of it that the user has named.
function saidOf(place) {
  if (!place) return null;
  const mine = parts.filter((p) => isWithin(place, p)).map((p) => p.slice(p.indexOf("/")));
  const path = mine.sort((a, b) => b.length - a.length)[0];
  return path ? { site: place.site, path } : { site: place.site };
}

// CountLet says every site without its www.
function bare(site) {
  return site.startsWith("www.") && site.indexOf(".", 4) > 0 ? site.slice(4) : site;
}

function hush(tab) {
  if (tab.incognito) return;
  const place = placeOf(tab.url);
  const covered = !!place && quiet.some((q) => isWithin(place, q));
  const muted = tab.mutedInfo?.muted === true;
  // What the user has muted stays as it is.
  const mine = muted && tab.mutedInfo.extensionId === api.runtime.id;
  if (covered ? muted || !tab.audible : !mine) return;
  api.tabs.update(tab.id, { muted: covered }).catch(() => {});
}

function hushAll() {
  api.tabs.query({}).then((tabs) => tabs.forEach(hush)).catch(() => {});
}

// A call may go on in a tab in the background.
async function lookForCall() {
  const tabs = calls.length ? await api.tabs.query({ audible: true }).catch(() => null) : [];
  if (!tabs || !port) return;
  const on = tabs.some((t) => {
    const place = t.audible && !t.incognito && placeOf(t.url);
    return !!place && calls.some((c) => isWithin(place, c));
  });
  if (on === calling) return;
  calling = on;
  port.postMessage({ is: "call", on });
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
  if (w.incognito) return { is: state.private ? "private" : "nothing" };
  const [tab] = await api.tabs.query({ active: true, windowId: w.id });
  if (!tab || !state.sites) return { is: "nothing" };
  const page = pageOf(tab.url);
  if (page) return asks ? { is: "page", page, window: w.id } : { is: "nothing" };
  const said = saidOf(placeOf(tab.url));
  if (!said) return { is: "nothing" };
  told.set(w.id, JSON.stringify(said));
  return { is: "site", ...said, window: w.id };
}

// A window in the background shows something else than what CountLet knows of it.
async function lookBehind(tab) {
  if (!port || !told.has(tab.windowId)) return;
  const focused = await api.windows.getLastFocused().then((w) => w.focused && w.id === tab.windowId, () => true);
  if (focused || told.get(tab.windowId) === JSON.stringify(saidOf(placeOf(tab.url)))) return;
  told.delete(tab.windowId);
  port?.postMessage({ is: "left", window: tab.windowId });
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
      const front = await inFront();
      const text = JSON.stringify(front);
      if (port && (state.sites || state.private) && text !== last) {
        port.postMessage(front);
        last = text;
        page = front.page ?? null;
        mark();
      }
    } while (again);
  } catch {
    // The tab or window closed meanwhile. Its closing brings the next look.
  } finally {
    looking = false;
  }
}

function tellPopup() {
  const open = { asks: asks ?? [], pages: categories, page };
  api.runtime.sendMessage({ connected: !!port, ...state, parts: parts.length > 0, ...open }).catch(() => {});
}

api.windows.onFocusChanged.addListener(look);
api.windows.onRemoved.addListener((id) => {
  told.delete(id);
  look();
});
api.tabs.onActivated.addListener(({ tabId }) => {
  look();
  api.tabs.get(tabId).then(lookBehind).catch(() => {});
});
api.tabs.onReplaced?.addListener(look);
api.tabs.onRemoved.addListener(lookForCall);
api.tabs.onUpdated.addListener((id, change, tab) => {
  if (tab.active && (change.url || change.status)) {
    look();
    if (change.url) lookBehind(tab);
  }
  if (change.url || change.audible) hush(tab);
  if (change.url || change.audible !== undefined) lookForCall();
});
api.runtime.onStartup.addListener(() => connect(true));
api.runtime.onInstalled.addListener(() => connect(true));
api.runtime.onMessage.addListener((m, sender, answer) => {
  if (sender.id !== api.runtime.id) return;
  if (m?.usage) {
    askUsage(m.usage, answer);
    // The answer comes later.
    return true;
  }
  if (m?.answer) {
    tellPlace(m.answer.page, m.answer.category);
    return;
  }
  if (m !== "popup") return;
  connect(true);
  port?.postMessage({ is: "ask" });
  tellPopup();
});
connect(true);
