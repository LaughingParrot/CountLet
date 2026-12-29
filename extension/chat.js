// On the websites of AI chats: asks CountLet for the usage of some days, shows it, and puts it into the message box
// when the user wants that. Nothing is ever sent by itself.
"use strict";

const LATE_MS = 6000;
const WEEK = 7;

// "2026-12-24" of the user's own clock.
function dayText(daysAgo) {
  const d = new Date();
  d.setDate(d.getDate() - daysAgo);
  const two = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

const why = (said) =>
  said?.off
    ? "To add your usage to a chat, turn on AI access in CountLet. It decides what is shared."
    : "CountLet couldn't give the usage. Look whether it is up to date.";

function hintView(name, go) {
  const icon = el("img", { src: "icon-chat-48.png", alt: "the icon with a speech bubble", width: "20", height: "20" });
  return [
    el("h1", {}, `You can ask ${name} about your day`),
    el("p", { class: "soft" }, "Shown once on each AI website"),
    el("ol", { class: "steps" }, el("li", {}, "Click ", icon, " when it looks like this"), el("li", {}, "Choose Today, 7 days or one day"),
      el("li", {}, 'Click "Add to chat"'), el("li", {}, "Read it, then press Send yourself")),
    el("div", { class: "acts" }, el("button", { class: "button", onclick: () => go("here") }, "Got it"),
      el("button", { class: "button main", onclick: () => go("chat") }, "Try it now")),
  ];
}

function chatView(name, tab, go) {
  let text = "";
  let rows = [];
  let turn = 0;
  const day = el("input", { type: "date", class: "field", id: "day", "aria-label": "Day", hidden: true });
  day.min = "1970-01-01";
  day.max = day.value = dayText(0);
  const preview = el("pre", { id: "preview", tabindex: "0", "aria-label": "Text to add" });
  const chart = el("div");
  const exact = el("button", { class: "line", id: "exact", "aria-expanded": "false" }, el("span", {}, "Show the exact text"), symbol("down"));
  const note = el("p", { id: "note", role: "status" });
  const [copy, add] = [el("button", { class: "button", id: "copy" }, "Copy"), el("button", { class: "button main", id: "add" }, "Add to chat")];
  preview.hidden = true;

  function show(said, usable) {
    note.textContent = said;
    preview.textContent = text;
    chart.replaceChildren(...(usable && rows.length ? [bars(rows)] : []));
    exact.hidden = add.disabled = copy.disabled = !usable;
    if (!usable) preview.hidden = true;
  }

  function daysOf(choice) {
    if (choice === "week") return { from: dayText(WEEK - 1), to: dayText(0) };
    const one = choice !== "day" ? dayText(0) : day.validity.valid ? day.value : "";
    return one ? { from: one, to: one } : null;
  }

  async function load() {
    const choice = days.querySelector(":checked").value;
    day.hidden = choice !== "day";
    const wanted = daysOf(choice);
    const mine = ++turn;
    text = "";
    if (!wanted) return show("Choose a day", false);
    show("Reading…", false);
    const late = new Promise((done) => setTimeout(done, LATE_MS));
    const said = await Promise.race([api.runtime.sendMessage({ usage: wanted }).catch(() => null), late]);
    // The user may have chosen other days meanwhile.
    if (mine !== turn) return;
    text = typeof said?.text === "string" ? said.text : "";
    rows = Array.isArray(said?.bars) ? said.bars : [];
    show(text ? "" : why(said), !!text);
  }

  async function addIt() {
    let done = false;
    try {
      if (api.scripting) await api.scripting.executeScript({ target: { tabId: tab }, files: ["insert.js"] });
      else await api.tabs.executeScript(tab, { file: "insert.js" });
      done = (await api.tabs.sendMessage(tab, { insert: text }))?.done === true;
    } catch {
      // The page was left, or the browser lets no extension in.
    }
    note.textContent = done ? "Added. Look at it, then press Send." : "The message box wasn't found. Copy the text instead.";
  }

  async function copyIt() {
    const done = await navigator.clipboard.writeText(text).then(() => true, () => false);
    note.textContent = done ? "Copied" : "The text couldn't be copied";
  }

  const choice = (value, label, checked) => el("label", {}, el("input", { type: "radio", name: "days", value, checked }), el("span", {}, label));
  const days = el("div", { class: "choice", role: "group", "aria-label": "Days" }, choice("today", "Today", true), choice("week", "7 days", false), choice("day", "One day", false));
  days.addEventListener("change", load);
  day.addEventListener("change", load);
  add.addEventListener("click", addIt);
  copy.addEventListener("click", copyIt);
  exact.addEventListener("click", () => {
    preview.hidden = !preview.hidden;
    exact.setAttribute("aria-expanded", String(!preview.hidden));
  });
  const all = el("section", { id: "chat" },
    el("h1", { id: "to" }, `Ask ${name} about your day`),
    el("p", { class: "soft" }, "The site can read your usage as soon as you click Add to chat, even before you press Send."), days, day, chart, exact, preview, note, el("div", { class: "acts" }, copy, add),
    el("button", { class: "line", onclick: () => go("here") }, symbol("tracking"), el("span", {}, "Time and limits of this website"), symbol("right")));
  load();
  return [all];
}
