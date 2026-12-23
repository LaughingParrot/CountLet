"use strict";
const api = globalThis.browser ?? globalThis.chrome;

function show(m) {
  const on = m.sites || m.private;
  const text = !m.connected
    ? "Not connected. In Countlet, turn on Websites under Usage tracking."
    : !m.running
      ? "Countlet isn't open"
      : on
        ? "Connected to Countlet"
        : "Connected. Website tracking is off in Countlet";
  const sends = !m.connected || !on
    ? "Nothing"
    : [m.sites && "The website, such as example.com", m.private && "Whether a private window is in use"].filter(Boolean).join(". ");
  document.getElementById("state").textContent = text;
  document.getElementById("state").className = m.connected && on ? "on" : "";
  document.getElementById("sends").textContent = sends;
}

api.runtime.onMessage.addListener((m) => {
  if (m && typeof m === "object" && "connected" in m) show(m);
});
api.runtime.sendMessage("popup").catch(() => {});
