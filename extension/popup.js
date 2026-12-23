"use strict";
const api = globalThis.browser ?? globalThis.chrome;

function show(m) {
  const on = m.sites || m.private;
  const text = !m.connected
    ? "Not connected. Turn on Websites in Countlet, under Usage tracking."
    : !m.running
      ? "Countlet is not open"
      : on
        ? "Connected to Countlet"
        : "Connected. Websites is off in Countlet";
  const sends = !m.connected || !on
    ? "Nothing"
    : [m.sites && "The site, such as example.com", m.private && "That a private window is in front"].filter(Boolean).join(". ");
  document.getElementById("state").textContent = text;
  document.getElementById("state").className = m.connected && on ? "on" : "";
  document.getElementById("sends").textContent = sends;
}

api.runtime.onMessage.addListener((m) => {
  if (m && typeof m === "object" && "connected" in m) show(m);
});
api.runtime.sendMessage("popup").catch(() => {});
