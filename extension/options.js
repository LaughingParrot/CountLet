// The settings of the extension itself, kept only in this browser, and a few that belong to CountLet.
"use strict";

{
  const main = document.getElementById("main");
  const NEWS = "https://github.com/LaughingParrot/CountLet/releases";
  const isFirefox = !!globalThis.browser?.runtime?.getBrowserInfo;
  const version = api.runtime.getManifest().version;
  const isNew = location.hash === "#welcome";
  let saved = null;
  let view = null;
  let access = false;
  let fromStore = false;
  let shared = location.hash === "#shared";
  // What came of the last press, by the title of its row.
  const notes = {};

  const row = (title, below, ...right) => el("div", { class: "row" }, el("div", {}, el("b", {}, title), el("small", {}, notes[title] ?? below)), ...right);
  const button = (text, act, props = {}) => el("button", { class: "button", onclick: act, ...props }, text);
  const card = (icon, title, ...rows) => el("section", { class: "card" }, el("h2", {}, symbol(icon), title), ...rows);
  const change = async (what) => {
    Object.assign(saved, what);
    applyTheme(saved.theme);
    await keep(what);
    draw();
  };

  function toggle(name, on, act, disabled = false) {
    const box = el("input", { type: "checkbox", class: "switch", role: "switch", "aria-label": name, checked: on, disabled });
    box.addEventListener("change", () => act(box.checked));
    return box;
  }

  function choice(name, now, all, act) {
    const one = ([value, text]) => el("label", {}, el("input", { type: "radio", name, value, checked: value === now, onchange: () => act(value) }), el("span", {}, text));
    return el("div", { class: "choice", role: "radiogroup", "aria-label": name }, ...all.map(one));
  }

  async function check() {
    const title = `Version ${version}`;
    // Firefox and the others answer in different shapes.
    const said = await Promise.resolve(api.runtime.requestUpdateCheck()).catch(() => null);
    const status = said?.status ?? (Array.isArray(said) ? said[0] : said);
    const text = { no_update: "Up to date", update_available: "An update is being fetched", throttled: "Checked a moment ago. Try again later" };
    notes[title] = text[status] ?? "The check didn't work";
    if (status === "no_update") await keep({ checked: (saved.checked = Date.now()) });
    draw();
  }

  function updates() {
    const checked = saved.checked ? `Up to date. Checked ${new Date(saved.checked).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })}` : "The browser looks for updates by itself";
    const news = row("What's new", "Opens the list of changes on GitHub", button("Open", () => api.tabs.create({ url: NEWS }), { "aria-label": "Open what's new" }));
    if (!fromStore) return card("updates", "Updates", row(`Version ${version}`, "Comes with CountLet and is updated together with it"), news);
    return card("updates", "Updates",
      saved.ready
        ? row(`Version ${saved.ready} is ready`, "It is used after the next browser start in any case", button("Use it now", () => api.runtime.reload(), { class: "button main" }))
        : row(`Version ${version}`, checked, button("Check now", check)),
      row("Install updates", saved.updates === "auto" ? "At once" : "Tells you here first, or at the next browser start", choice("Install updates", saved.updates, [["auto", "Automatic"], ["ask", "Ask me"]], (updates) => change({ updates }))),
      news);
  }

  function look() {
    return card("look", "Look",
      row("Theme", "", choice("Theme", saved.theme, [["browser", "Browser"], ["light", "Light"], ["dark", "Dark"]], (theme) => change({ theme }))),
      row("Window opens with", "", choice("Window opens with", saved.opens, [["here", "This website"], ["day", "My day"]], (opens) => change({ opens }))),
      row("Minutes left on the icon", "In the last 15 minutes of a limit", toggle("Minutes left on the icon", saved.minutes, (minutes) => change({ minutes }))));
  }

  const open = () => request({ want: "open" });

  function connection() {
    const { connected, state, status } = view;
    const [title, below] = !connected
      ? ["Not connected", "Open CountLet and turn on Websites in Usage tracking"]
      : !state.running
        ? ["CountLet is closed", "Nothing is counted now"]
        : [status ? `Connected to CountLet ${status.version}` : "Connected to an older CountLet", "On this computer, not over the internet"];
    return card("link", "Connection", row(title, below, connected && button("Open CountLet", open)));
  }

  function openAccess() {
    api.tabs.create({ url: `chrome://extensions/?id=${api.runtime.id}` }).catch(() => {
      notes["Not allowed in this browser"] = notes["Allowed in this browser"] = "Open the extension's page in your browser's menu";
      draw();
    });
  }

  function privateWindows() {
    const how = isFirefox ? "Change it under Add-ons, CountLet, Run in Private Windows" : "It would only see that one is open, never what is in it";
    return card("private", "Private windows", row(access ? "Allowed in this browser" : "Not allowed in this browser", access && !isFirefox ? "It only sees that one is open, never what is in it" : how,
      !isFirefox && button("Change", openAccess, { "aria-label": "Change private windows" })));
  }

  function pages() {
    const { status } = view;
    const ask = async (on) => {
      await request({ want: "pages", on });
      load();
    };
    return card("question", "Browser pages", row("Ask about new pages", status ? "In all browsers. Off: they count as Miscellaneous" : "Needs CountLet to be open",
      toggle("Ask about new pages", !!status?.pages, ask, !status)));
  }

  function chats() {
    const names = view.status?.chats.map((c) => c.name).join(", ");
    return card("chat", "Add usage to AI chats",
      row(names || "Off", names ? "The list is kept in CountLet, for all browsers" : "Turn on AI access in CountLet", button("Change", open, { "aria-label": "Change AI chats" })),
      row("Icon changes on these websites", "With a small speech bubble", toggle("Icon changes on these websites", saved.chatIcon, (chatIcon) => change({ chatIcon }))),
      row("Show the hint again", "How to add your usage", button("Show", async () => {
        notes["Show the hint again"] = "It appears when you next open the window on an AI chat";
        await change({ hinted: [] });
      }, { "aria-label": "Show the hint again" })));
  }

  function privacy() {
    const more = button(shared ? "Hide" : "Show", () => {
      shared = !shared;
      draw();
    }, { "aria-label": "What is shared", "aria-expanded": String(shared) });
    return card("lock", "Privacy", row("What is shared", "The website's name, and nothing on the page", more), shared && sharedList());
  }

  function welcome() {
    return el("section", { class: "card" }, el("h2", {}, symbol("tracking"), "Hello! Three steps, and your time on websites counts"),
      el("ol", { class: "steps" }, el("li", {}, "Open CountLet on this computer"), el("li", {}, "In Usage tracking, turn on Websites"),
        el("li", {}, "Pin CountLet beside the address bar. A click on it shows your time")));
  }

  function draw() {
    const focused = document.activeElement?.getAttribute("aria-label");
    main.replaceChildren(...[
      isNew && !view.state.sites && welcome(),
      el("div", { class: "columns" }, el("div", {}, updates(), connection(), privateWindows(), pages()), el("div", {}, look(), chats(), privacy())),
      el("section", { class: "card wide" }, el("span", { class: "soft" }, "Time limits, tracking and alerts are set in CountLet itself"), button("CountLet settings", open)),
    ].filter(Boolean));
    if (focused) [...main.querySelectorAll("[aria-label]")].find((e) => e.getAttribute("aria-label") === focused)?.focus();
  }

  async function load() {
    const now = await api.runtime.sendMessage("popup").catch(() => null);
    view = now ?? { connected: false, state: {}, status: null };
    access = await api.extension.isAllowedIncognitoAccess().catch(() => false);
    fromStore = await isFromStore();
    draw();
  }

  api.runtime.onMessage.addListener((m) => {
    if (!m?.view || !saved || JSON.stringify([m.view.status, m.view.state]) === JSON.stringify([view?.status, view?.state])) return;
    view = m.view;
    draw();
  });
  api.storage.onChanged.addListener(async () => {
    saved = await readSettings();
    if (view) draw();
  });
  readSettings().then((s) => {
    saved = s;
    applyTheme(s.theme);
    return load();
  });
}
