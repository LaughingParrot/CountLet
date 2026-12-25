// Asks in the small window of the extension where the time on a page of the browser counts, when only the user can say
// it. The answer goes to CountLet and is kept there.
"use strict";

{
  const api = globalThis.browser ?? globalThis.chrome;
  const MISCELLANEOUS = "Miscellaneous";
  const NEW = "new";
  const at = (id) => document.getElementById(id);
  // The page that is asked about, and those that were answered or put off in this window.
  let page = null;
  const over = new Set();

  function option(value, text) {
    const o = document.createElement("option");
    o.value = value;
    o.textContent = text;
    return o;
  }

  function ready() {
    const typing = at("place").value === NEW;
    at("name").hidden = !typing;
    at("save").disabled = typing && !at("name").value.trim();
  }

  function show({ asks = [], pages = [], page: front = null }) {
    const open = asks.filter((a) => !over.has(a));
    at("ask").hidden = !open.length;
    // What the user is choosing just now stays.
    if (!open.length || open.includes(page)) return;
    page = open.includes(front) ? front : open[0];
    at("word").textContent = page;
    at("place").replaceChildren(
      option(MISCELLANEOUS, MISCELLANEOUS),
      ...pages.map((p) => option(`in ${p}`, p)),
      option(NEW, "New category…"),
    );
    at("name").value = "";
    ready();
  }

  let last = {};
  function answer(category) {
    over.add(page);
    api.runtime.sendMessage({ answer: { page, category } }).catch(() => {});
    show(last);
  }

  at("place").addEventListener("change", () => {
    ready();
    if (!at("name").hidden) at("name").focus();
  });
  at("name").addEventListener("input", ready);
  at("later").addEventListener("click", () => answer());
  at("ask").addEventListener("submit", (e) => {
    e.preventDefault();
    const place = at("place").value;
    answer(place === NEW ? at("name").value.trim() : place.replace(/^in /, ""));
  });
  api.runtime.onMessage.addListener((m) => {
    if (m && typeof m === "object" && "connected" in m) show((last = m));
  });
}
