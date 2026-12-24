// "Add to chat" in the small window of the extension. It is there only on the websites of AI chats. It asks CountLet
// for the usage of some days, shows it, and puts it into the message box when the user wants that.
"use strict";

{
  const api = globalThis.browser ?? globalThis.chrome;
  const CHATS = { "claude.ai": "Claude", "chatgpt.com": "ChatGPT", "gemini.google.com": "Gemini" };
  const PATIENCE_MS = 6000;
  const WEEK = 7;
  const at = (id) => document.getElementById(id);
  let tab = null;
  let text = "";
  let turn = 0;

  // "2026-12-24" of the user's own clock.
  function dayText(daysAgo) {
    const d = new Date();
    d.setDate(d.getDate() - daysAgo);
    const two = (n) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
  }

  function daysOf(choice) {
    if (choice === "week") return { from: dayText(WEEK - 1), to: dayText(0) };
    const day = choice === "day" ? at("day").value : dayText(0);
    return day ? { from: day, to: day } : null;
  }

  function show(note, usable) {
    at("note").textContent = note;
    at("preview").hidden = !usable;
    at("preview").textContent = text;
    at("add").disabled = at("copy").disabled = !usable;
  }

  const why = (said) =>
    said?.off
      ? "To add your usage to a chat, turn on AI access in CountLet. It decides what is shared."
      : "CountLet couldn't give the usage. Look whether it is up to date.";

  async function load() {
    const choice = document.querySelector("input[name=days]:checked").value;
    at("day").hidden = choice !== "day";
    const days = daysOf(choice);
    const mine = ++turn;
    text = "";
    if (!days) return show("Choose a day", false);
    show("Reading…", false);
    const late = new Promise((done) => setTimeout(done, PATIENCE_MS));
    const said = await Promise.race([api.runtime.sendMessage({ usage: days }).catch(() => null), late]);
    // The user may have chosen other days meanwhile.
    if (mine !== turn) return;
    text = typeof said?.text === "string" ? said.text : "";
    show(text ? "This is all that is added. You press Send yourself." : why(said), !!text);
  }

  async function add() {
    let done = false;
    try {
      if (api.scripting) await api.scripting.executeScript({ target: { tabId: tab.id }, files: ["insert.js"] });
      else await api.tabs.executeScript(tab.id, { file: "insert.js" });
      done = (await api.tabs.sendMessage(tab.id, { insert: text }))?.done === true;
    } catch {
      // The page was left, or the browser lets no extension in.
    }
    at("note").textContent = done ? "Added. Look at it, then press Send." : "The message box wasn't found. Copy the text instead.";
  }

  async function copy() {
    const done = await navigator.clipboard.writeText(text).then(() => true, () => false);
    at("note").textContent = done ? "Copied" : "The text couldn't be copied";
  }

  async function start() {
    [tab] = await api.tabs.query({ active: true, currentWindow: true });
    let url;
    try {
      url = new URL(tab.url);
    } catch {
      return;
    }
    const name = url.protocol === "https:" && Object.hasOwn(CHATS, url.hostname) && CHATS[url.hostname];
    if (!name) return;
    at("to").textContent = `Add usage to ${name}`;
    at("day").max = at("day").value = dayText(0);
    at("chat").hidden = false;
    at("chat").addEventListener("change", load);
    at("add").addEventListener("click", add);
    at("copy").addEventListener("click", copy);
    await load();
  }

  start().catch(() => {});
}
