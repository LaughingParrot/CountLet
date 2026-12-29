// Tells CountLet, on this computer, which site is in front. It sends the site's name, and only while Websites or
// Private windows is turned on in CountLet. If the user has named a part of a site in CountLet, such as
// video.example/shorts, it also says when that part is shown. Of a page of the browser itself it says the first word,
// such as "downloads". Nothing else of any address leaves the browser. Of a private window it says only that it is in
// use, and that only if the user has allowed the extension there.
// While CountLet's pause screen covers a site, it mutes the tabs of that site and no others.
// It says whether one of the sites that the user calls with can be heard, but not which one, so that no call is covered.
// It hands what the extension's own window asks to CountLet, and the answers back.
"use strict";

// Firefox loads these scripts by itself.
if (typeof importScripts === "function") importScripts("kit.js", "pages.js", "icon.js");

const HOST = "com.countlet.host";
const RETRY_MS = 15000;
const AGAIN_MS = 300;
const LATE_MS = 5000;
const MINUTE_MS = 60000;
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
// Whether CountLet was told that a site that the user calls with can be heard.
let calling = false;
// How CountLet stands, or nothing if it is closed or older than this extension.
let status = null;
// Those who asked for the usage, in the order in which CountLet answers.
let waiting = [];
// Those who asked for something else, by the number of their question.
const asking = new Map();
let number = 0;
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
    if (m?.answer) {
      answered(m.id, m.answer);
      return;
    }
    if (m?.status) {
      heardStatus(m.status);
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
    const was = JSON.stringify([state, parts]);
    state = { running: m?.running === true, sites: m?.sites === true, private: m?.private === true };
    parts = words(m?.parts).filter((p) => p.includes("/"));
    if (!state.running) heardStatus(null);
    if (JSON.stringify([state, parts]) !== was) {
      last = "";
      told.clear();
      look();
      if (m?.access === true) tellAccess();
    }
    quiet = words(m?.quiet);
    hushAll();
    tellPages();
  });
  mine.onDisconnect.addListener(() => {
    // Reading it keeps the browser from noting an error.
    void api.runtime.lastError;
    if (port !== mine) return;
    port = null;
    waiting.splice(0).forEach((answer) => answer({ failed: true }));
    [...asking.keys()].forEach((id) => answered(id, null));
    state = OFF;
    last = "";
    told.clear();
    quiet = [];
    calling = false;
    hushAll();
    heardStatus(null);
  });
  mine.postMessage({ is: "ask" });
}

function askUsage(days, answer) {
  connect(true);
  if (!port) return answer({ failed: true });
  waiting.push(answer);
  port.postMessage({ is: "usage", from: days?.from, to: days?.to });
}

// Asks CountLet for something. Without CountLet the answer is nothing.
function askFor(what, answer) {
  connect(true);
  if (!port) return answer(null);
  number += 1;
  const id = number;
  asking.set(id, answer);
  setTimeout(answered, LATE_MS, id, null);
  port.postMessage({ id, do: what });
}

function answered(id, answer) {
  asking.get(id)?.(answer);
  asking.delete(id);
}

function heardStatus(now) {
  status = now;
  if (status) status = { ...now, calls: words(now.calls), categories: words(now.categories), chats: Array.isArray(now.chats) ? now.chats : [] };
  lookForCall(!!now);
  showIcons();
  tellPages();
}

function words(list) {
  return Array.isArray(list) ? list.filter((a) => typeof a === "string") : [];
}

// Whether the user has allowed the extension in private windows.
async function tellAccess() {
  const allowed = await api.extension.isAllowedIncognitoAccess().catch(() => false);
  port?.postMessage({ is: "access", private: allowed === true });
}

// What CountLet may know of a place: its site, and the longest part of it that the user has named.
function saidOf(place) {
  if (!place) return null;
  const mine = parts.filter((p) => isWithin(place, p)).map((p) => p.slice(p.indexOf("/")));
  const path = mine.sort((a, b) => b.length - a.length)[0];
  return path ? { site: place.site, path } : { site: place.site };
}

// What is in a tab, in the words of CountLet. This stays in the browser until the user looks at it or CountLet may know it.
function frontOf(tab) {
  if (tab?.incognito) return { kind: "private", key: "private:windows", title: "Private browsing" };
  const word = pageOf(tab?.url);
  if (word) return { kind: "page", key: `page:${word}`, title: word.charAt(0).toUpperCase() + word.slice(1).replace(/-/g, " "), word };
  const place = placeOf(tab?.url);
  if (!place) return { kind: "none", key: null, title: "" };
  const said = saidOf(place);
  const key = bare(said.site) + (said.path ?? "");
  const chat = tab.url.startsWith("https:") ? status?.chats.find((c) => isWithin(place, c.site)) : null;
  const call = !!status?.calls.some((c) => isWithin(place, c));
  return { kind: "site", key, title: key, part: !!said.path, call, tab: tab.id, chat: chat?.name ?? null, site: chat?.site ?? null };
}

function hush(tab) {
  const place = tab.incognito ? null : placeOf(tab.url);
  const inside = tab.incognito ? "private:windows" : `page:${pageOf(tab.url)}`;
  const covered = quiet.includes(inside) || (!tab.incognito && !!place && quiet.some((q) => isWithin(place, q)));
  const muted = tab.mutedInfo?.muted === true;
  // What the user has muted stays as it is.
  const mine = muted && tab.mutedInfo.extensionId === api.runtime.id;
  if (covered ? muted || !tab.audible : !mine) return;
  api.tabs.update(tab.id, { muted: covered }).catch(() => {});
}

function hushAll() {
  api.tabs.query({}).then((tabs) => tabs.forEach(hush)).catch(() => {});
}

// A call may go on in a tab in the background. With `repeat`, CountLet may have been opened again and hear of it anew.
async function lookForCall(repeat = false) {
  const calls = status?.calls ?? [];
  const tabs = calls.length ? await api.tabs.query({ audible: true }).catch(() => null) : [];
  if (!tabs || !port) return;
  const on = tabs.some((t) => {
    const place = t.audible && !t.incognito && placeOf(t.url);
    return !!place && calls.some((c) => isWithin(place, c));
  });
  if (on === calling && !(on && repeat)) return;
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
  if (page) {
    told.set(w.id, `page:${page}`);
    return { is: "page", page, window: w.id };
  }
  const said = saidOf(placeOf(tab.url));
  if (!said) return { is: "nothing" };
  told.set(w.id, JSON.stringify(said));
  return { is: "site", ...said, window: w.id };
}

function nameOf(tab) {
  const page = pageOf(tab.url);
  return page ? `page:${page}` : JSON.stringify(saidOf(placeOf(tab.url)));
}

// A window in the background shows something else than what CountLet knows of it.
async function lookBehind(tab) {
  if (!port || !told.has(tab.windowId)) return;
  const focused = await api.windows.getLastFocused().then((w) => w.focused && w.id === tab.windowId, () => true);
  if (focused || told.get(tab.windowId) === nameOf(tab)) return;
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
        showMinutes();
        tellPages();
      }
    } while (again);
  } catch {
    // The tab or window closed meanwhile. Its closing brings the next look.
  } finally {
    looking = false;
  }
}

// For the extension's own pages.
async function view() {
  const w = await api.windows.getLastFocused().catch(() => null);
  const [tab] = w ? await api.tabs.query({ active: true, windowId: w.id }).catch(() => []) : [];
  return { connected: !!port, state, status, front: frontOf(tab) };
}

async function tellPages() {
  api.runtime.sendMessage({ view: await view() }).catch(() => {});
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
api.tabs.onCreated?.addListener(showIcon);
api.tabs.onReplaced?.addListener(look);
api.tabs.onRemoved.addListener(() => lookForCall());
api.tabs.onUpdated.addListener((id, change, tab) => {
  if (tab.active && (change.url || change.status)) {
    look();
    if (change.url) lookBehind(tab);
  }
  if (change.url || change.status) showIcon(tab);
  if (change.url || change.audible) hush(tab);
  if (change.url || change.audible !== undefined) lookForCall();
});
api.runtime.onStartup.addListener(() => connect(true));
api.runtime.onInstalled.addListener((why) => {
  connect(true);
  if (why?.reason === "install") api.tabs.create({ url: "options.html#welcome" });
});
api.runtime.onUpdateAvailable?.addListener(async ({ version }) => {
  if ((await readSettings()).updates === "auto") api.runtime.reload();
  else keep({ ready: version });
});
api.storage.onChanged.addListener(showIcons);
api.runtime.onMessage.addListener((m, sender, answer) => {
  if (sender.id !== api.runtime.id) return;
  if (m === "popup") {
    connect(true);
    port?.postMessage({ is: "ask" });
    view().then(answer);
  } else if (m?.usage) askUsage(m.usage, answer);
  else if (m?.do) askFor(m.do, answer);
  else return;
  // The answer comes later.
  return true;
});
setInterval(showMinutes, MINUTE_MS);
// What was ready to install is what runs now.
keep({ ready: null });
connect(true);
