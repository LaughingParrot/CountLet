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
  await page("<body>", ["pages.js", "background.js"], b);
  if (state) b.port().onMessage.fire(state);
  await soon();
  return b;
}

const pages = (b) => b.port().said.filter((m) => m.is !== "ask");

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
  for (const url of ["about:blank", "chrome://settings/x", "file:///C:/secret.txt", "view-source:https://a.example/", "", undefined]) {
    b.tabs[0].url = url;
    b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
    await soon();
  }
  same(pages(b).slice(1), [{ is: "nothing" }]);
});

check("of a page of the browser only one word is said", async () => {
  const b = await background([tab(1, "chrome://settings/passwords?q=secret#x")], { ...ON, asks: [], later: [], pages: [] });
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

check("the question about a page opens once and waits on the icon", async () => {
  const known = { ...ON, private: false, asks: [], later: [], pages: ["New tab"] };
  const b = await background([tab(1, "chrome://wallet/")], known);
  b.port().onMessage.fire({ ...known, asks: ["wallet"] });
  same([b.badge, b.opened], ["1", 0]);
  await soon(9000);
  same(b.opened, 0, "too early");
  await soon(1100);
  same([b.opened, pages(b).pop()], [1, { is: "answer", page: "wallet" }]);
  b.port().onMessage.fire({ ...known, asks: ["wallet"], later: ["wallet"] });
  await soon(11000);
  same([b.opened, b.badge], [1, "1"]);
  // One that is left sooner asks nothing by itself, and a browser that wants a click first does no harm.
  b.port().onMessage.fire({ ...known, asks: ["wallet", "rewards"], later: ["wallet"] });
  b.tabs[0].url = "chrome://rewards/";
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon(5000);
  b.tabs[0].url = "https://a.example/";
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon(11000);
  same([b.opened, b.badge], [1, "2"]);
  b.tabs[0].url = "chrome://rewards/";
  b.chrome.tabs.onUpdated.fire(1, { url: "x" }, b.tabs[0]);
  await soon(11000);
  same([b.opened, pages(b).pop()], [2, { is: "answer", page: "rewards" }]);
  b.chrome.runtime.onMessage.fire({ answer: { page: "wallet", category: "Money" } }, { id: "me" }, () => {});
  same(pages(b).pop(), { is: "answer", page: "wallet", category: "Money" });
  b.port().onDisconnect.fire();
  same(b.badge, "");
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
  b.port().onMessage.fire({ ...ON, calls: ["talk.example"] });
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
  b.tabs.splice(1, 1);
  b.chrome.tabs.onRemoved.fire(2);
  await soon();
  same(said().pop(), { is: "call", on: false }, "the tab was closed");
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
  for (const odd of [null, 7, "x", { parts: 7, quiet: "a.example" }, { parts: [null, {}], sites: "yes" }, { usage: {} }]) {
    b.port().onMessage.fire(odd);
    await soon();
  }
  same(b.muted, []);
  same(pages(b).length, 1);
});

// ---- The small window ----

async function popup(url, change = () => {}) {
  const b = makeBrowser();
  b.tabs = [tab(9, url)];
  change(b);
  const w = await page(files["popup.html"], ["popup.js", "question.js", "chat.js"], b);
  await soon();
  return { b, at: (id) => w.document.getElementById(id), w };
}

const CHAT = "https://claude.ai/chat/1";

check("adding is offered only on the websites of AI chats", async () => {
  for (const [url, name] of [[CHAT, "Claude"], ["https://chatgpt.com/", "ChatGPT"], ["https://gemini.google.com/app", "Gemini"]]) {
    const p = await popup(url);
    same([p.at("chat").hidden, p.at("to").textContent], [false, `Add usage to ${name}`]);
  }
  const others = ["http://claude.ai/", "https://claude.ai.evil.example/", "https://a.example/?claude.ai", "https://notclaude.ai/", "about:blank", undefined, "https://constructor/"];
  for (const url of others) {
    const p = await popup(url);
    same([p.at("chat").hidden, p.b.sent], [true, ["popup"]], url);
  }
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
  const p = await popup(CHAT);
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
  same([p.at("add").disabled, p.at("preview").hidden, p.at("note").textContent], [true, true, "Choose a day"]);
});

check("the text is shown as text, then goes into the box", async () => {
  const text = "<b>1 h</b>\n<img src=x onerror=alert(1)>";
  const p = await popup(CHAT, (b) => (b.usage = { text }));
  same([p.at("preview").textContent, p.at("preview").children.length, p.at("add").disabled], [text, 0, false]);
  p.at("add").click();
  await soon();
  same(p.b.scripts, [{ target: { tabId: 9 }, files: ["insert.js"] }]);
  same(p.b.sent.pop(), [9, { insert: text }]);
  same(p.at("note").textContent, "Added. Look at it, then press Send.");
});

check("it says why nothing can be added", async () => {
  const off = await popup(CHAT, (b) => (b.usage = { off: true }));
  same([off.at("add").disabled, off.at("copy").disabled, off.at("note").textContent.includes("turn on AI access")], [true, true, true]);
  for (const usage of [{ failed: true }, null, { text: 7 }, {}]) {
    const p = await popup(CHAT, (b) => (b.usage = usage));
    same([p.at("add").disabled, p.at("note").textContent.startsWith("CountLet couldn't")], [true, true]);
  }
  for (const change of [(b) => (b.box = { done: false }), (b) => (b.box = undefined), (b) => (b.closed = true)]) {
    const p = await popup(CHAT, change);
    p.at("add").click();
    await soon();
    same(p.at("note").textContent, "The message box wasn't found. Copy the text instead.");
  }
});

check("a late answer for other days is not shown", async () => {
  const answers = [];
  const p = await popup(CHAT, (b) => (b.usage = () => new Promise((done) => answers.push(done))));
  await choose(p, "week");
  answers[1]({ text: "week" });
  await soon();
  answers[0]({ text: "today" });
  await soon();
  same(p.at("preview").textContent, "week");
});

check("Firefox adds in its own way", async () => {
  const p = await popup(CHAT, (b) => {
    delete b.chrome.scripting;
    b.chrome.tabs.executeScript = async (...given) => b.scripts.push(given);
  });
  p.at("add").click();
  await soon();
  same(p.b.scripts, [[9, { file: "insert.js" }]]);
});

check("the window tells what is sent", async () => {
  const p = await popup("https://a.example/");
  const told = async (m) => {
    p.b.chrome.runtime.onMessage.fire({ connected: true, running: true, sites: false, private: false, ...m });
    return [p.at("state").textContent, p.at("sends").textContent];
  };
  same(await told({ connected: false }), ["Not connected. In CountLet, turn on Websites under Usage tracking.", "Nothing"]);
  same(await told({ running: false }), ["CountLet isn't open", "Nothing"]);
  same(await told({}), ["Connected. Website tracking is off in CountLet", "Nothing"]);
  same(await told({ sites: true }), ["Connected to CountLet", "The website, such as example.com. Of a page of the browser itself, one word"]);
  same((await told({ sites: true, parts: true, private: true }))[1],
    "The website, such as example.com, and the parts of websites that you named. Of a page of the browser itself, one word. Whether a private window is in use");
});

check("the small window asks about one page after the other", async () => {
  const p = await popup("https://a.example/");
  const tell = (m) => p.b.chrome.runtime.onMessage.fire({ connected: true, running: true, sites: true, ...m });
  const answers = () => p.b.sent.filter((m) => m.answer).map((m) => m.answer);
  tell({});
  same(p.at("ask").hidden, true, "an extension of before says nothing about it");
  tell({ asks: ["wallet", "rewards"], pages: ["New tab", "new"], page: "rewards" });
  same([p.at("ask").hidden, p.at("word").textContent], [false, "rewards"], "the one in front comes first");
  same([...p.at("place").options].map((o) => o.textContent), ["Miscellaneous", "New tab", "new", "New category…"]);
  same([p.at("name").hidden, p.at("save").disabled], [true, false]);
  p.at("place").value = "new";
  p.at("place").dispatchEvent(new p.w.Event("change"));
  same([p.at("name").hidden, p.at("save").disabled], [false, true]);
  p.at("name").value = " <b>Money ";
  p.at("name").dispatchEvent(new p.w.Event("input"));
  tell({ asks: ["wallet", "rewards"], pages: ["New tab", "new"], page: "wallet" });
  same([p.at("word").textContent, p.at("name").value], ["rewards", " <b>Money "], "it stays while the user types");
  p.at("save").click();
  same([answers(), p.at("word").textContent], [[{ page: "rewards", category: "<b>Money" }], "wallet"]);
  p.at("later").click();
  same([answers()[1], p.at("ask").hidden], [{ page: "wallet" }, true]);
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
