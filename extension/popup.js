// The small window of the extension: finds out how things are and shows the right part. The background script says how
// CountLet stands and what is in front.
"use strict";

{
  const at = (id) => document.getElementById(id);
  const EACH_MS = 2000;
  const TICK_MS = 1000;
  let saved = null;
  let view = null;
  // Which part is open, and what CountLet has last said for it.
  let part = null;
  let here = null;
  let day = null;
  let built = "";

  function message(icon, title, text, button, act) {
    return el("div", { class: "message" }, symbol(icon), el("h1", {}, title), el("p", { class: "soft" }, text),
      button && el("button", { class: "button main", onclick: act }, button));
  }

  const ask = async (what) => {
    await request(what);
    await look();
  };

  // Everything that has to be right before there is anything to show.
  function obstacle() {
    const { connected, state, status } = view;
    if (!connected) {
      return message("link", "Not connected to CountLet", "Open CountLet and turn on Websites in Usage tracking. Without CountLet on this computer the extension does nothing.");
    }
    if (!state.running) {
      return message("power", "CountLet is closed", "Nothing is counted now", "Open CountLet", () => {
        request({ want: "open" });
        at("main").querySelector("button").disabled = true;
      });
    }
    if (!status) return message("updates", "CountLet is older than this extension", "Update CountLet to see your time here.", "Open CountLet", () => request({ want: "open" }));
    if (status.frozen) return message("frozen", "CountLet is frozen", capital(status.frozen), "Resume", () => ask({ want: "resume" }));
    return null;
  }

  const capital = (text) => text.charAt(0).toUpperCase() + text.slice(1);

  // The parts of the window for what is in front.
  function main() {
    const { front, status } = view;
    if (part === "shared") return sharedView(() => go("here"));
    if (part === "day") return dayView(day, go);
    if (part === "hint") return hintView(front.chat, go);
    if (part === "chat") return chatView(front.chat, front.tab, go);
    const bottom = el("button", { class: "line", onclick: () => go("shared"), id: "shared" }, symbol("lock"), el("span", {}, sharedNow(front, status)), symbol("right"));
    if (front.kind === "none") {
      return [message("tracking", "Nothing to count by name", "The time here counts for the browser."), bottom];
    }
    if (!status.websites && front.kind !== "private") {
      return [message("tracking", "One step left", "CountLet counts your time on each website once you turn this on.", "Turn on Websites", () => ask({ want: "websites" })), bottom];
    }
    if (!here) return [bottom];
    const back = front.chat && el("button", { class: "line", onclick: () => go("chat") }, symbol("chat"), el("span", {}, `Ask ${front.chat} about your day`), symbol("right"));
    return [...hereView({ front, status, h: here, naming: part === "naming", act, go }), back, bottom];
  }

  function draw() {
    const { connected, state, status, front } = view;
    at("light").className = connected && state.running && status?.tracking && !status.frozen ? "on" : "";
    const stop = obstacle();
    // What the user is typing or choosing in stays as it is. The chat keeps itself up to date.
    const now = JSON.stringify([!!stop, connected, state, status, front, part, part === "day" ? day : here]);
    const isChat = !stop && part === "chat" && at("chat");
    if (now === built || isChat || (!stop && (at("main").querySelector(".own") || document.activeElement?.tagName === "SELECT") && part === "naming")) return;
    built = now;
    const focused = document.activeElement?.getAttribute("aria-label")?.split(":")[0];
    at("main").replaceChildren(...[stop ?? main()].flat().filter(Boolean));
    // A button that was pressed with the keyboard keeps it.
    if (focused) [...at("main").querySelectorAll("[aria-label]")].find((e) => e.getAttribute("aria-label").split(":")[0] === focused)?.focus();
  }

  async function go(to) {
    part = to;
    built = "";
    await look();
  }

  // Asks CountLet for what is shown now.
  async function look() {
    const { state, status, front } = view;
    if (view.connected && state.running && status && !status.frozen) {
      if (part === "day") {
        day = status.tracking ? ((await request({ want: "day" }))?.day ?? day) : null;
      } else if (!status.tracking) {
        here = LOCAL.off(front, status);
      } else if (front.kind === "private" && !status.private) {
        here = LOCAL.unknown(front, status);
      } else if (front.kind !== "none" && status.websites) {
        take(await request({ want: "here", name: front.key }));
      } else if (front.kind === "private") {
        take(await request({ want: "here", name: front.key }));
      }
    }
    draw();
  }

  function take(answer) {
    if (answer?.here && answer.here.name === view.front.key) here = answer.here;
  }

  // Carries out a button. A tick shows for a moment that it is done.
  async function act(what, tile) {
    const answer = await request(what);
    take(answer);
    // Without tracking nothing else is asked, so the window works out by itself how it looks.
    if (!answer?.here || !view.status.tracking) await look();
    draw();
    if (tile && answer && !answer.gone && !here?.note) tick(tile);
  }

  function tick(name) {
    const place = { tracking: 0, alerts: 1, limit: 2, call: 3, counts: 3 }[name];
    const old = at("main").querySelectorAll(".tile")[place]?.querySelector(".symbol");
    if (!old) return;
    const done = symbol("check");
    done.classList.add("done");
    old.replaceWith(done);
    setTimeout(() => done.isConnected && done.replaceWith(old), TICK_MS);
  }

  function first() {
    const { front, status } = view;
    if (front.chat && status?.tracking) {
      const isNew = !saved.hinted.includes(front.site);
      if (isNew) keep({ hinted: [...saved.hinted, front.site] });
      return isNew ? "hint" : "chat";
    }
    return saved.opens === "day" ? "day" : "here";
  }

  async function show(now) {
    const before = view;
    view = now;
    if (before?.status && before.front.key !== now.front.key) return window.close();
    part ??= now.status ? first() : null;
    await look();
  }

  api.runtime.onMessage.addListener((m) => {
    if (m?.view) show(m.view);
  });
  at("settings").append(symbol("gear"));
  at("settings").addEventListener("click", () => {
    api.runtime.openOptionsPage();
    window.close();
  });
  readSettings().then(async (s) => {
    saved = s;
    applyTheme(s.theme);
    const now = await api.runtime.sendMessage("popup").catch(() => null);
    if (now) await show(now);
    setInterval(() => view && part !== "chat" && look(), EACH_MS);
  });
}
