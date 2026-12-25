"use strict";
const api = globalThis.browser ?? globalThis.chrome;

function show(m) {
  const on = m.sites || m.private;
  const text = !m.connected
    ? "Not connected. In CountLet, turn on Websites under Usage tracking."
    : !m.running
      ? "CountLet isn't open"
      : on
        ? "Connected to CountLet"
        : "Connected. Website tracking is off in CountLet";
  const sends = !m.connected || !on
    ? "Nothing"
    : [m.sites && `The website, such as example.com${m.parts ? ", and the parts of websites that you named" : ""}. Of a page of the browser itself, one word`, m.private && "Whether a private window is in use"].filter(Boolean).join(". ");
  document.getElementById("state").textContent = text;
  document.getElementById("state").className = m.connected && on ? "on" : "";
  document.getElementById("sends").textContent = sends;
}

api.runtime.onMessage.addListener((m) => {
  if (m && typeof m === "object" && "connected" in m) show(m);
});
api.runtime.sendMessage("popup").catch(() => {});
