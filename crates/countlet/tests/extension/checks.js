// What the extension must do, checked in a real browser with a pretended API. `files` holds the extension.
"use strict";

const checks = [];
const check = (name, f) => checks.push([name, f]);
const soon = (ms = 0) => new Promise((done) => setTimeout(done, ms));

function same(got, want, what = "") {
  const [a, b] = [JSON.stringify(got), JSON.stringify(want)];
  if (a !== b) throw new Error(`${what} got ${a}, wanted ${b}`);
}

// A page of its own for these scripts, so that every check starts anew.
async function page(html, scripts, b) {
  const frame = document.createElement("iframe");
  frame.style.cssText = "width: 400px; height: 500px";
  document.body.append(frame);
  const doc = frame.contentDocument;
  doc.open();
  doc.write(html.replace(/<script src=[^>]*><\/script>/g, ""));
  doc.close();
  if (b) frame.contentWindow.chrome = b.chrome;
  for (const name of scripts) {
    const s = doc.createElement("script");
    s.textContent = files[name];
    doc.body.append(s);
  }
  await soon();
  return frame.contentWindow;
}

// ---- The part in the background ----

const tab = (id, url, more) => ({ id, url, windowId: 1, active: true, ...more });
const ON = { running: true, sites: true, private: true, parts: [], quiet: [] };

async function background(tabs, state) {
  const b = makeBrowser();
  b.tabs = tabs;
  await page("<body>", ["kit.js", "pages.js", "icon.js", "background.js"], b);
  if (state) b.port().onMessage.fire(state);
  await soon();
  return b;
}

const pages = (b) => b.port().said.filter((m) => m.is && m.is !== "ask");

const STATUS = {
  version: "1.3.0", tracking: true, until: null, frozen: null, websites: true, private: true, pages: true,
  categories: ["Miscellaneous", "Settings"], calls: [], in_call: false, chats: [{ name: "Claude", site: "claude.ai" }],
};

check("it asks before it says anything", async () => {
  const b = await background([tab(1, "https://a.example/secret?q=1")]);
  same(b.port().host, "com.countlet.host");
  same(b.port().said, [{ is: "ask" }]);
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon();
  same(b.port().said.length, 1, "still nothing");
});

check("only the site leaves the browser", async () => {
  const b = await background([tab(1, "https://www.a.example:8080/secret/way?q=1#x")], ON);
  same(pages(b), [{ is: "site", site: "www.a.example", window: 1 }]);
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon();
  same(pages(b).length, 1, "nothing twice");
  for (const url of ["file:///C:/secret.txt", "view-source:https://a.example/", "", undefined]) {
    b.tabs[0].url = url;
    b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
    await soon();
  }
  same(pages(b).slice(1), [{ is: "nothing" }]);
});

check("of a page of the browser only one word is said", async () => {
  const b = await background([tab(1, "chrome://settings/passwords?q=secret#x")], ON);
  same(pages(b), [{ is: "page", page: "settings", window: 1 }]);
  for (const [url, word] of [
    ["about:preferences#privacy", "preferences"],
    ["edge://favorites/", "favorites"],
    ["https://ntp.msn.com/edge/ntp?locale=en", "newtab"],
    ["chrome-extension://abcdef/secret.html", "extensions"],
    ["moz-extension://1234-5678/popup.html", "extensions"],
    ["chrome-extension://mpognobbkildjkofajifpdfhcoklimli/components/startpage/startpage.html", "startpage"],
    ["chrome://vivaldi-webui/startpage?section=x", "startpage"],
  ]) {
    b.tabs[0].url = url;
    b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
    await soon();
    same(pages(b).pop().page, word, url);
  }
  b.tabs[0].url = "file:///C:/secret.txt";
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon();
  same(pages(b).pop(), { is: "nothing" });
});

check("a page that stays in the background is forgotten when it shows something else", async () => {
  const b = await background([tab(1, "chrome://settings/")], ON);
  b.front = { id: 2, focused: true, incognito: false };
  b.tabs[0].url = "chrome://settings/privacy";
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon(5);
  same(pages(b).filter((m) => m.is === "left"), []);
  b.tabs[0].url = "https://b.example/";
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon(5);
  same(pages(b).filter((m) => m.is === "left"), [{ is: "left", window: 1 }]);
});

check("each question gets its own answer", async () => {
  const b = await background([tab(1, "https://a.example/")], ON);
  const got = [];
  const ask = (n, id = "me") => b.chrome.runtime.onMessage.fire({ do: { want: "day", n } }, { id }, (a) => got.push([n, a]));
  same(ask(0, "somebody else"), [undefined]);
  same([ask(1), ask(2), ask(3)], [[true], [true], [true]]);
  const ids = b.port().said.filter((m) => m.do).map((m) => m.id);
  b.port().onMessage.fire({ id: ids[1], answer: { done: {} } });
  b.port().onMessage.fire({ id: ids[0], answer: { gone: {} } });
  b.port().onMessage.fire({ id: 999, answer: { done: {} } });
  same(got, [[2, { done: {} }], [1, { gone: {} }]]);
  b.port().onDisconnect.fire();
  same(got[2], [3, null], "CountLet has ended");
  b.noHost = true;
  ask(4);
  same(got[3], [4, null]);
});

check("a question without an answer ends by itself", async () => {
  const b = await background([], ON);
  const got = [];
  b.chrome.runtime.onMessage.fire({ do: { want: "day" } }, { id: "me" }, (a) => got.push(a));
  await soon(5100);
  same(got, [null]);
});

check("the window learns what is in front, in the words of CountLet", async () => {
  const b = await background([tab(1, "https://www.claude.ai/chat/secret")], { ...ON, parts: ["a.example/images"] });
  b.port().onMessage.fire({ status: { ...STATUS, calls: ["a.example"] } });
  const view = async (url, incognito = false) => {
    Object.assign(b.tabs[0], { url, incognito });
    const got = [];
    b.chrome.runtime.onMessage.fire("popup", { id: "me" }, (v) => got.push(v));
    await soon(2);
    same([got[0].connected, got[0].state.sites, got[0].status.version], [true, true, "1.3.0"]);
    return got[0].front;
  };
  const chat = await view("https://www.claude.ai/chat/secret");
  same([chat.kind, chat.key, chat.chat, chat.site, chat.call], ["site", "claude.ai", "Claude", "claude.ai", false]);
  same((await view("http://claude.ai/")).chat, null, "nothing goes into a page that anybody could change");
  for (const url of ["https://claude.ai.evil.example/", "https://a.example/?claude.ai", "https://notclaude.ai/"]) same((await view(url)).chat, null, url);
  const part = await view("https://www.a.example/images/7?q=1");
  same([part.key, part.part, part.call], ["a.example/images", true, true]);
  same([(await view("chrome://password-manager/x")).key, (await view("chrome://password-manager/x")).title], ["page:password-manager", "Password manager"]);
  same(await view("https://secret.example/", true), { kind: "private", key: "private:windows", title: "Private browsing" });
  same((await view("file:///C:/secret.txt")).kind, "none");
});

check("the icon has a bubble only on the websites of AI chats", async () => {
  const b = await background([tab(1, "https://claude.ai/"), tab(2, "https://a.example/", { active: false }), tab(3, "https://claude.ai/", { active: false, incognito: true })], ON);
  b.port().onMessage.fire({ status: STATUS });
  await soon(5);
  same(b.icons, [[1, "icon-chat-16.png"]]);
  b.tabs[0].url = "https://a.example/";
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon(5);
  same(b.icons.slice(1), [[1, "icon-16.png"]]);
  b.tabs[0].url = "https://claude.ai/";
  b.icons.length = 0;
  await b.chrome.storage.local.set({ chatIcon: false });
  await soon(5);
  same(b.icons, [], "turned off");
});

check("the minutes left are asked for only if the user wants to see them", async () => {
  const b = await background([tab(1, "https://a.example/")], ON);
  const asked = () => b.port().said.filter((m) => m.do);
  b.port().onMessage.fire({ status: STATUS });
  await soon(5);
  same([asked().length, b.badge], [0, ""]);
  await b.chrome.storage.local.set({ minutes: true });
  await soon(5);
  const answer = async (limit) => {
    const q = asked().pop();
    b.port().onMessage.fire({ id: q.id, answer: { here: { name: "a.example", limit } } });
    await soon(5);
    return b.badge;
  };
  same(asked().pop().do, { want: "here", name: "a.example" });
  same(await answer({ spent: 60000, at: 600000, of: null, free: false }), "9");
  for (const limit of [null, { spent: 0, at: 3600000, free: false }, { spent: 7, at: 7, free: false }, { spent: 60000, at: 600000, free: true }]) {
    await b.chrome.storage.local.set({ minutes: true });
    await soon(5);
    same(await answer(limit), "", JSON.stringify(limit));
  }
  const before = asked().length;
  b.port().onMessage.fire({ status: { ...STATUS, tracking: false } });
  await soon(5);
  same(asked().length, before, "nothing is asked while tracking is off");
});

check("an update waits if the user wants to be asked", async () => {
  const b = await background([], ON);
  await b.chrome.storage.local.set({ updates: "ask" });
  b.chrome.runtime.onUpdateAvailable.fire({ version: "9" });
  await soon(2);
  same([b.reloaded, b.kept.ready], [undefined, "9"]);
  await b.chrome.storage.local.set({ updates: "auto" });
  b.chrome.runtime.onUpdateAvailable.fire({ version: "9" });
  await soon(2);
  same(b.reloaded, true);
  b.chrome.runtime.onInstalled.fire({ reason: "update" });
  same(b.opened, []);
  b.chrome.runtime.onInstalled.fire({ reason: "install" });
  same(b.opened, ["options.html#welcome"]);
});

check("whether private windows are allowed is said when CountLet wants to know", async () => {
  const b = await background([], { ...ON, sites: false, access: true });
  const said = () => pages(b).filter((m) => m.is === "access").map((m) => m.private);
  same(said(), [true]);
  b.port().onMessage.fire({ ...ON, sites: false, access: true });
  await soon();
  same(said(), [true], "once is enough");
  b.allowed = false;
  b.port().onMessage.fire({ check: true });
  await soon();
  same(said(), [true, false]);
});

check("a part of a site is said only if the user has named it", async () => {
  const named = { ...ON, parts: ["a.example/images", "a.example/images/cats", "b.example"] };
  const b = await background([tab(1, "https://m.a.example/Images/Cats/7?x")], named);
  same(pages(b), [{ is: "site", site: "m.a.example", path: "/images/cats", window: 1 }]);
  b.tabs[0].url = "https://a.example/images2/secret";
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon();
  same(pages(b)[1], { is: "site", site: "a.example", window: 1 });
});

check("nothing is said while websites are off", async () => {
  const b = await background([tab(1, "https://a.example/")], { ...ON, sites: false, private: false });
  same(pages(b), []);
  b.port().onMessage.fire({ ...ON, sites: false });
  await soon();
  same(pages(b), [{ is: "nothing" }], "only private windows are on");
});

check("a private window is said without what is in it", async () => {
  const b = await background([tab(1, "https://secret.example/")], { ...ON, sites: false, private: false });
  b.front.incognito = true;
  b.port().onMessage.fire(ON);
  await soon();
  same(pages(b), [{ is: "private" }]);
  b.front = null;
  b.chrome.windows.onFocusChanged.fire(-1);
  await soon();
  same(pages(b)[1], { is: "elsewhere" });
});

check("a private window that is not to be tracked is not said", async () => {
  const b = await background([tab(1, "https://secret.example/")], { ...ON, sites: false, private: false });
  b.front.incognito = true;
  b.port().onMessage.fire({ ...ON, private: false });
  await soon();
  same(pages(b), [{ is: "nothing" }]);
});

check("a window in the background that shows something else", async () => {
  const b = await background([tab(1, "https://a.example/")], ON);
  b.front = { id: 2, focused: true, incognito: false };
  b.tabs[0].url = "https://b.example/";
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon(5);
  same(pages(b).filter((m) => m.is === "left"), [{ is: "left", window: 1 }]);
});

check("only covered websites are muted, and the sound comes back", async () => {
  const b = await background([
    tab(1, "https://m.a.example/x", { audible: true, active: false }),
    tab(2, "https://b.example/", { audible: true }),
    tab(3, "https://a.example/", { audible: true, active: false, mutedInfo: { muted: true, extensionId: null } }),
    tab(4, "https://a.example/", { audible: true, active: false, incognito: true }),
    tab(5, "https://a.example/", { audible: false, active: false }),
    tab(6, "https://a.example/", { audible: true, active: false, incognito: true }),
  ], ON);
  b.port().onMessage.fire({ ...ON, quiet: ["a.example"] });
  await soon();
  same(b.muted, [[1, true]]);
  b.tabs[4].audible = true;
  b.chrome.tabs.onUpdated.fire(5, { audible: true }, b.tabs[4]);
  same(b.muted[1], [5, true], "it begins to play");
  b.port().onDisconnect.fire();
  await soon();
  same(b.muted.slice(2), [[1, false], [5, false]], "CountLet has ended");
});

check("a call website is said without its name, also in the background", async () => {
  const b = await background([
    tab(1, "https://b.example/", { audible: true }),
    tab(2, "https://talk.example/room/secret", { audible: false, active: false }),
    tab(3, "https://talk.example/", { audible: true, active: false, incognito: true }),
  ], ON);
  const said = () => pages(b).filter((m) => m.is === "call");
  b.tabs[1].audible = true;
  b.chrome.tabs.onUpdated.fire(2, { audible: true }, b.tabs[1]);
  await soon();
  same(said(), [], "an earlier CountLet does not ask for it");
  b.tabs[1].audible = false;
  b.port().onMessage.fire({ status: { ...STATUS, calls: ["talk.example"] } });
  await soon();
  same(said(), [], "another website, and a private window");
  const turn = async (on) => {
    b.tabs[1].audible = on;
    b.chrome.tabs.onUpdated.fire(2, { audible: on }, b.tabs[1]);
    await soon();
  };
  await turn(true);
  same(said(), [{ is: "call", on: true }]);
  await turn(false);
  await turn(true);
  same(said().map((m) => m.on), [true, false, true]);
  b.port().onMessage.fire({ status: { ...STATUS, calls: ["talk.example"] } });
  await soon();
  same(said().map((m) => m.on), [true, false, true, true], "a CountLet that was opened again hears it too");
  b.tabs.splice(1, 1);
  b.chrome.tabs.onRemoved.fire(2);
  await soon();
  same(said().pop(), { is: "call", on: false }, "the tab was closed");
});

check("private windows and pages of the browser are muted under their own names", async () => {
  const b = await background([
    tab(1, "https://a.example/", { audible: true, active: false, incognito: true }),
    tab(2, "https://a.example/", { audible: true, active: false }),
    tab(3, "chrome://newtab/", { audible: true, active: false }),
  ], ON);
  let reads = 0;
  Object.defineProperty(b.tabs[0], "url", { get() { reads++; return "https://private.example/"; } });
  b.port().onMessage.fire({ ...ON, quiet: ["private:windows", "page:newtab"] });
  await soon();
  same(b.muted, [[1, true], [3, true]]);
  same(reads, 0, "mute decisions must not inspect a private address");
});

check("nothing stays muted when nothing is covered any more", async () => {
  const b = await background([tab(1, "https://a.example/", { audible: true, active: false })], { ...ON, quiet: ["a.example"] });
  b.port().onMessage.fire(ON);
  await soon();
  same(b.muted, [[1, true], [1, false]]);
});

check("the usage goes to those who asked, in their order", async () => {
  const b = await background([], ON);
  const got = [];
  const ask = (n, from, id = "me") =>
    b.chrome.runtime.onMessage.fire({ usage: { from, to: from } }, { id }, (a) => got.push([n, a]));
  same(ask(0, "2026-12-24", "somebody else"), [undefined]);
  same(ask(1, "2026-12-23"), [true]);
  ask(2, "2026-12-24");
  same(b.port().said.filter((m) => m.is === "usage"), [
    { is: "usage", from: "2026-12-23", to: "2026-12-23" },
    { is: "usage", from: "2026-12-24", to: "2026-12-24" },
  ]);
  b.port().onMessage.fire({ usage: { text: "one" } });
  b.port().onMessage.fire(ON);
  same(got, [[1, { text: "one" }]]);
  b.port().onDisconnect.fire();
  same(got[1], [2, { failed: true }]);
  b.noHost = true;
  ask(3, "2026-12-24");
  same(got[2], [3, { failed: true }], "CountLet is not there");
});

check("anything strange from the other side changes nothing", async () => {
  const b = await background([tab(1, "https://a.example/")], ON);
  for (const odd of [null, 7, "x", { parts: 7, quiet: "a.example" }, { parts: [null, {}], sites: "yes" }, { usage: {} }, { status: 7 }, { status: { chats: "x", calls: 7 } }, { answer: {} }]) {
    b.port().onMessage.fire(odd);
    await soon();
  }
  same(b.muted, []);
  same(pages(b).length, 1);
});

// ---- The small window ----

const tile = (text, more) => ({ on: text !== "Off" && text !== "None", usable: true, text, name: `x: ${text.toLowerCase()}`, ...more });
const SITE = { kind: "site", key: "a.example", title: "a.example", part: false, call: false, tab: 9, chat: null, site: null };
const HERE = {
  name: "a.example", title: "a.example", ms: 4800000, visits: 5, limit: null, tracking: tile("On"), alerts: tile("On"),
  time_limit: tile("None"), call: tile("Off"), counts_as: null, note: null,
};
const PAGE = { ...HERE, name: "page:wallet", title: "Wallet page", call: null, counts_as: "Miscellaneous" };
const PRIVATE = { ...HERE, name: "private:windows", title: "Private browsing", call: null };
const VIEW = { connected: true, state: { running: true, sites: true, private: true }, status: STATUS, front: SITE };
const DAY = { ms: 9000000, sites: [["a.example", 4800000], ["b.example", 2100000]] };
const styled = (html) => html.replace(/<link rel="stylesheet" href="([^"]+)">/g, (_, name) => `<style>${files[name]}</style>`);

async function popup(view = {}, change = () => {}) {
  const b = makeBrowser();
  b.view = { ...VIEW, ...view };
  b.here = HERE;
  b.answer = (what) => (what.want === "day" ? { day: DAY } : what.name ? { here: b.here } : { done: {} });
  change(b);
  const w = await page(styled(files["popup.html"]), ["kit.js", "symbols.js", "here.js", "day.js", "chat.js", "popup.js"], b);
  let closed = false;
  w.close = () => (closed = true);
  await soon(5);
  const all = (what) => [...w.document.querySelectorAll(what)];
  const press = async (text) => {
    const found = all("button").find((e) => e.textContent.includes(text) || e.title === text);
    if (!found) throw new Error(`no button "${text}"`);
    found.click();
    await soon(5);
  };
  return { b, w, all, press, text: () => w.document.getElementById("main").innerText, at: (id) => w.document.getElementById(id), isClosed: () => closed };
}

check("the window shows the time and the buttons of what is in front", async () => {
  const p = await popup();
  same(p.b.asked, [{ want: "here", name: "a.example" }]);
  same(p.all(".tile b").map((e) => e.textContent), ["Tracking", "Alerts", "Time limit", "Call site"]);
  same(p.all(".tile small").map((e) => e.textContent), ["On", "On", "None", "Off"]);
  same([p.all(".ring b")[0].textContent, p.all(".ring small")[0].textContent, p.all(".part").length], ["1 h 20 min", "today", 0]);
  same(p.text().includes("5 visits") && p.text().includes("Only the website's name is shared"), true);
  await p.press("Alerts");
  same(p.b.asked.slice(1), [{ want: "press", name: "a.example", what: "alerts" }]);
});

check("a limit fills the ring, and its end has two buttons", async () => {
  const p = await popup({}, (b) => (b.here = { ...HERE, limit: { spent: 5400000, at: 5400000, of: null, free: false }, time_limit: tile("1 h 30 min") }));
  same([p.all(".ring.over").length, p.all(".ring small")[0].textContent], [1, "limit reached"]);
  p.b.here = { ...HERE, limit: { spent: 5400000, at: 6300000, of: "b.example", free: false } };
  await p.press("15 more minutes");
  same(p.b.asked.filter((a) => a.want === "more"), [{ want: "more", name: "a.example" }]);
  same([p.all(".ring.over").length, p.all(".ring small")[0].textContent, p.text().includes("Limit for b.example")], [0, "of 1 h 45 min", true]);
});

check("a page of the browser says where it counts", async () => {
  const front = { kind: "page", key: "page:wallet", title: "Wallet", word: "wallet" };
  const p = await popup({ front }, (b) => (b.here = PAGE));
  same([p.all("h1")[0].textContent, p.all(".tile").length], ["Wallet", 4]);
  same(p.text().includes('Only the word "wallet" is shared'), true);
  const list = p.all("select")[0];
  const choose = async (value) => {
    const list = p.all("select")[0];
    list.value = value;
    list.dispatchEvent(new p.w.Event("change"));
    await soon(5);
  };
  same([...list.options].map((o) => o.textContent), ["Miscellaneous", "Settings", "Own name…"]);
  await choose("Settings");
  same(p.b.asked.filter((a) => a.want === "counts"), [{ want: "counts", name: "page:wallet", category: "Settings" }]);
  await choose(list.options[2].value);
  p.all(".own input")[0].value = " <b>My  money ";
  p.b.chrome.runtime.onMessage.fire({ view: { ...VIEW, front, status: { ...STATUS, in_call: true } } });
  await soon(5);
  same(p.all(".own input")[0].value, " <b>My  money ", "it stays while the user types");
  await p.press("Save");
  same(p.b.asked.filter((a) => a.want === "counts").pop().category, "<b>My money");
  same(p.all(".own").length, 0);
});

check("private windows have one time together", async () => {
  const front = { kind: "private", key: "private:windows", title: "Private browsing" };
  const p = await popup({ front }, (b) => (b.here = PRIVATE));
  same([p.all(".tile").length, p.text().includes("All private windows together"), p.text().includes('Only "private window" is shared')], [3, true, true]);
  const off = await popup({ front, status: { ...STATUS, private: false } });
  same(off.b.asked, [], "CountLet does not hear of it");
  await off.press("Tracking");
  same(off.b.asked, [{ want: "private", on: true }]);
});

check("while tracking is off nothing leaves the browser", async () => {
  const p = await popup({ status: { ...STATUS, tracking: false, until: "until 7:45 PM" }, front: { ...SITE, call: true } });
  same(p.b.asked, []);
  same([p.text().includes("Tracking off until 7:45 PM"), p.text().includes("Nothing is shared now"), p.all(".ring b")[0].textContent], [true, true, "–"]);
  same(p.all(".tile").map((e) => e.disabled), [true, true, true, false]);
  await p.press("Turn on");
  same(p.b.asked, [{ want: "track" }]);
});

check("the window says what is missing", async () => {
  const said = async (view) => {
    const p = await popup(view);
    return [p.all(".message h1")[0]?.textContent, p.all(".message button")[0]?.textContent, p.b.asked.length];
  };
  same(await said({ connected: false }), ["Not connected to CountLet", undefined, 0]);
  same(await said({ state: { running: false }, status: null }), ["CountLet is closed", "Open CountLet", 0]);
  same(await said({ status: null }), ["CountLet is older than this extension", "Open CountLet", 0]);
  same(await said({ status: { ...STATUS, frozen: "until 7:45 PM" } }), ["CountLet is frozen", "Resume", 0]);
  same(await said({ status: { ...STATUS, websites: false } }), ["One step left", "Turn on Websites", 0]);
  same(await said({ front: { kind: "none", key: null, title: "" } }), ["Nothing to count by name", undefined, 0]);
  const p = await popup({ status: { ...STATUS, frozen: "until 7:45 PM" } });
  await p.press("Resume");
  same(p.b.asked, [{ want: "resume" }]);
});

check("my day, what is shared, and a window that is about something else", async () => {
  const p = await popup();
  await p.press("Show my day");
  same([p.text().includes("2 h 30 min on websites today"), p.all(".bars li").length], [true, 2]);
  await p.press("This page");
  await p.press("Only the website's name");
  same(p.all(".shared .no").length, 4);
  same((await popup({}, (b) => (b.kept = { opens: "day" }))).all(".bars li").length, 2);
  p.b.chrome.runtime.onMessage.fire({ view: VIEW });
  await soon(5);
  same(p.isClosed(), false);
  p.b.chrome.runtime.onMessage.fire({ view: { ...VIEW, front: { ...SITE, key: "b.example" } } });
  await soon(5);
  same(p.isClosed(), true);
});

check("a call is said", async () => {
  same((await popup({ status: { ...STATUS, in_call: true } })).text().includes("Nothing will cover or mute it"), true);
});

// ---- Usage for a chat ----

const CHAT = { front: { ...SITE, key: "claude.ai", title: "claude.ai", chat: "Claude", site: "claude.ai" } };
const chat = (change = () => {}) =>
  popup(CHAT, (b) => {
    b.kept = { hinted: ["claude.ai"] };
    change(b);
  });

check("the first time an AI chat explains it, and only then", async () => {
  const p = await popup(CHAT);
  same([p.all(".steps li").length, p.b.kept.hinted], [4, ["claude.ai"]]);
  await p.press("Try it now");
  same(p.at("to").textContent, "Ask Claude about your day");
  same((await chat()).all(".steps li").length, 0);
  same((await popup()).at("chat"), null);
});

const choose = async (p, value) => {
  p.w.document.querySelector(`input[value=${value}]`).click();
  await soon();
};

const day = (ago) => {
  const d = new Date();
  d.setDate(d.getDate() - ago);
  return new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 10);
};

check("the days are the user's own", async () => {
  const p = await chat();
  await choose(p, "week");
  same(p.at("day").hidden, true);
  await choose(p, "day");
  same(p.at("day").hidden, false);
  p.at("day").value = "2026-03-10";
  p.at("day").dispatchEvent(new p.w.Event("change", { bubbles: true }));
  await soon();
  const asked = p.b.sent.filter((m) => m.usage).map((m) => [m.usage.from, m.usage.to]);
  same(asked, [[day(0), day(0)], [day(6), day(0)], [day(0), day(0)], ["2026-03-10", "2026-03-10"]]);
  p.at("day").value = "";
  p.at("day").dispatchEvent(new p.w.Event("change", { bubbles: true }));
  await soon();
  same([p.at("add").disabled, p.at("exact").hidden, p.at("note").textContent], [true, true, "Choose a day"]);
});

check("the text is shown as text, then goes into the box", async () => {
  const text = "<b>1 h</b>\n<img src=x onerror=alert(1)>";
  const p = await chat((b) => (b.usage = { text, bars: [["<i>a", 60000]] }));
  same(p.at("chat").textContent.includes("even before you press Send"), true);
  same([p.at("preview").hidden, p.all(".bars li span")[0].textContent], [true, "<i>a"]);
  p.at("exact").click();
  same([p.at("preview").hidden, p.at("preview").textContent, p.at("preview").children.length, p.at("add").disabled], [false, text, 0, false]);
  p.at("add").click();
  await soon();
  same(p.b.scripts, [{ target: { tabId: 9 }, files: ["insert.js"] }]);
  same(p.b.sent.pop(), [9, { insert: text }]);
  same(p.at("note").textContent, "Added. Look at it, then press Send.");
});

check("it says why nothing can be added", async () => {
  const off = await chat((b) => (b.usage = { off: true }));
  same([off.at("add").disabled, off.at("copy").disabled, off.at("note").textContent.includes("turn on AI access")], [true, true, true]);
  for (const usage of [{ failed: true }, null, { text: 7 }, {}]) {
    const p = await chat((b) => (b.usage = usage));
    same([p.at("add").disabled, p.at("note").textContent.startsWith("CountLet couldn't")], [true, true]);
  }
  for (const change of [(b) => (b.box = { done: false }), (b) => (b.box = undefined), (b) => (b.closed = true)]) {
    const p = await chat(change);
    p.at("add").click();
    await soon();
    same(p.at("note").textContent, "The message box wasn't found. Copy the text instead.");
  }
});

check("a late answer for other days is not shown", async () => {
  const answers = [];
  const p = await chat((b) => (b.usage = () => new Promise((done) => answers.push(done))));
  await choose(p, "week");
  answers[1]({ text: "week" });
  await soon();
  answers[0]({ text: "today" });
  await soon();
  same(p.at("preview").textContent, "week");
});

check("Firefox adds in its own way", async () => {
  const p = await chat((b) => {
    delete b.chrome.scripting;
    b.chrome.tabs.executeScript = async (...given) => b.scripts.push(given);
  });
  p.at("add").click();
  await soon();
  same(p.b.scripts, [[9, { file: "insert.js" }]]);
});

// ---- The settings page ----

async function options(change = () => {}) {
  const b = makeBrowser();
  b.view = VIEW;
  change(b);
  const w = await page(styled(files["options.html"]), ["kit.js", "symbols.js", "here.js", "options.js"], b);
  await soon(10);
  return { b, w, text: () => w.document.getElementById("main").innerText, named: (name) => w.document.querySelector(`[aria-label="${name}"]`), all: (what) => [...w.document.querySelectorAll(what)] };
}

check("the settings page keeps its own settings in the browser", async () => {
  const p = await options();
  same(p.all(".card").length, 8);
  same([p.text().includes("Connected to CountLet 1.3.0"), p.text().includes("Comes with CountLet")], [true, true]);
  p.w.document.querySelector("input[value=dark]").click();
  p.named("Minutes left on the icon").click();
  await soon(5);
  same([p.b.kept.theme, p.b.kept.minutes, p.w.document.documentElement.dataset.theme], ["dark", true, "dark"]);
  p.named("Ask about new pages").click();
  await soon(5);
  same(p.b.asked, [{ want: "pages", on: false }], "this one belongs to CountLet");
  p.named("Change private windows").click();
  same(p.b.opened, ["chrome://extensions/?id=me"]);
});

check("updates of the version from a store", async () => {
  const p = await options((b) => (b.fromStore = true));
  p.all("button").find((e) => e.textContent === "Check now").click();
  await soon(5);
  same([p.text().includes("Up to date"), p.b.kept.checked > 0], [true, true]);
  await p.b.chrome.storage.local.set({ ready: "9.9" });
  await soon(5);
  p.all("button").find((e) => e.textContent === "Use it now").click();
  same([p.text().includes("Version 9.9 is ready"), p.b.reloaded], [true, true]);
});

check("the settings page without CountLet", async () => {
  const p = await options((b) => (b.view = { connected: false, state: {}, status: null, front: { kind: "none" } }));
  same([p.text().includes("Not connected"), p.named("Ask about new pages").disabled], [true, true]);
});

// ---- In the page of the chat ----

const TEXT = "My use\n\n- A: 1 h\n  - b: 5 min";

async function insert(html) {
  const b = makeBrowser();
  const w = await page(`<body>${html}`, ["insert.js", "insert.js"], b);
  let said = [];
  b.chrome.runtime.onMessage.fire({ insert: TEXT }, {}, (a) => said.push(a.done));
  b.chrome.runtime.onMessage.fire({ other: 1 }, {}, () => said.push("?"));
  return { said, w, at: (id) => w.document.getElementById(id) };
}

const plain = (text) => text.replace(/\s+/g, "");

check("the text goes into the box once, after what is there", async () => {
  const area = await insert('<textarea id="x">Hello</textarea>');
  same([area.said, area.at("x").value], [[true], `Hello\n\n${TEXT}`]);
  const empty = await insert('<div class="ProseMirror" id="x" contenteditable="true"><p><br></p></div>');
  same([empty.said, plain(empty.at("x").textContent)], [[true], plain(TEXT)]);
  const full = await insert('<div id="prompt-textarea" contenteditable="true"><p>Hello</p></div>');
  same([full.said, plain(full.at("prompt-textarea").textContent)], [[true], "Hello" + plain(TEXT)]);
});

check("only the box for a new message is used", async () => {
  const p = await insert(
    '<div contenteditable="true" id="old">Old</div><textarea id="x"></textarea><textarea readonly></textarea>' +
      '<textarea disabled></textarea><div style="display:none"><textarea id="no"></textarea></div>',
  );
  same([p.said, p.at("old").textContent, p.at("x").value, p.at("no").value], [[true], "Old", TEXT, ""]);
  same((await insert("<p>Sign in</p><input>")).said, [false]);
});

check("an editor that only knows pasting", async () => {
  const b = makeBrowser();
  const w = await page('<body><div id="x" contenteditable="true"></div>', ["insert.js"], b);
  const box = w.document.getElementById("x");
  box.addEventListener("input", () => (box.textContent = ""));
  box.addEventListener("paste", (e) => {
    e.preventDefault();
    box.textContent += e.clipboardData.getData("text/plain");
  });
  b.chrome.runtime.onMessage.fire({ insert: TEXT }, {}, () => {});
  same(box.textContent, TEXT);
});

(async () => {
  const said = [];
  for (const [name, f] of checks) {
    try {
      await f();
      said.push(`ok ${name}`);
    } catch (e) {
      said.push(`FAILED ${name}: ${e?.message ?? e}`);
    }
  }
  document.body.textContent = "";
  const end = document.createElement("pre");
  end.id = "said";
  end.textContent = [...said, `checked ${checks.length}`].join("\n");
  document.body.append(end);
})();
