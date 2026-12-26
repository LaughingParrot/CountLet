// What all pages of the extension share: how they are built, their settings, and the way to CountLet.
"use strict";

const api = globalThis.browser ?? globalThis.chrome;

// Kept only in this browser. Everything else is kept in CountLet.
const FIRST = { theme: "browser", opens: "here", minutes: false, chatIcon: true, updates: "auto", hinted: [], ready: null, checked: 0 };

async function readSettings() {
  const kept = await api.storage.local.get(FIRST).catch(() => ({}));
  const all = { ...FIRST, ...kept };
  if (!Array.isArray(all.hinted)) all.hinted = [];
  return all;
}

function keep(change) {
  return api.storage.local.set(change).catch(() => {});
}

// An element with its properties and what is in it. Text is always text, whatever it holds.
function el(tag, props = {}, ...inside) {
  const e = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name.startsWith("on")) e.addEventListener(name.slice(2), value);
    else if (name === "class") e.className = value;
    else if (name in e && typeof value !== "string") e[name] = value;
    else e.setAttribute(name, value);
  }
  e.append(...inside.filter((i) => i !== null && i !== undefined && i !== false));
  return e;
}

// "1 h 20 min". Less than a minute is none.
function timeText(ms) {
  const mins = Math.floor(Math.max(0, ms) / 60000);
  const [h, m] = [Math.floor(mins / 60), mins % 60];
  return [h && `${h} h`, (m || !h) && `${m} min`].filter(Boolean).join(" ");
}

// Asks CountLet for something. Nothing if there is no answer.
function request(what) {
  return api.runtime.sendMessage({ do: what }).then((a) => a ?? null, () => null);
}

function applyTheme(theme) {
  document.documentElement.dataset.theme = theme === "light" || theme === "dark" ? theme : "browser";
}

// The version without a store is a folder that CountLet itself replaces.
async function isFromStore() {
  const me = await api.management?.getSelf?.().catch(() => null);
  return !!me && me.installType === "normal";
}
