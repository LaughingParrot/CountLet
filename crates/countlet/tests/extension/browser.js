// A pretended browser for the scripts of the extension: what they may call, and what they called.
"use strict";

function makeBrowser() {
  const event = () => {
    const all = [];
    return { addListener: (f) => all.push(f), fire: (...given) => all.map((f) => f(...given)) };
  };
  const b = { ports: [], sent: [], muted: [], scripts: [], tabs: [], icons: [], opened: [], asked: [], badge: "", allowed: true, kept: {}, front: { id: 1, focused: true, incognito: false } };
  // What the page answers to the text for its message box.
  b.box = { done: true };
  b.usage = { text: "Usage text" };
  b.chrome = {
    runtime: {
      id: "me",
      lastError: null,
      connectNative(host) {
        if (b.noHost) throw new Error("no host");
        const port = { host, said: [], onMessage: event(), onDisconnect: event(), postMessage: (m) => port.said.push(m) };
        b.ports.push(port);
        return port;
      },
      sendMessage: async (m) => {
        b.sent.push(m);
        if (m?.do) b.asked.push(m.do);
        if (m === "popup") return b.view;
        if (m?.do) return b.answer?.(m.do) ?? null;
        return m?.usage ? (typeof b.usage === "function" ? b.usage(m.usage) : b.usage) : undefined;
      },
      onMessage: event(),
      onStartup: event(),
      onInstalled: event(),
      onUpdateAvailable: event(),
      getManifest: () => ({ version: "1.4.0" }),
      requestUpdateCheck: async () => ({ status: "no_update" }),
      reload: () => (b.reloaded = true),
      openOptionsPage: () => (b.options = true),
    },
    storage: {
      local: {
        get: async (first) => ({ ...first, ...b.kept }),
        set: async (change) => {
          Object.assign(b.kept, change);
          b.chrome.storage.onChanged.fire(change);
        },
      },
      onChanged: event(),
    },
    management: { getSelf: async () => ({ installType: b.fromStore ? "normal" : "development" }) },
    windows: {
      getLastFocused: async () => {
        if (!b.front) throw new Error("no window");
        return b.front;
      },
      onFocusChanged: event(),
      onRemoved: event(),
    },
    tabs: {
      query: async (q) => b.tabs.filter((t) => (!q.active || t.active) && (!q.audible || t.audible) && (q.windowId === undefined || t.windowId === q.windowId)),
      create: async ({ url }) => b.opened.push(url),
      get: async (id) => b.tabs.find((t) => t.id === id),
      update: async (id, change) => {
        b.muted.push([id, change.muted]);
        b.tabs.find((t) => t.id === id).mutedInfo = { muted: change.muted, extensionId: "me" };
      },
      sendMessage: async (id, m) => {
        b.sent.push([id, m]);
        return b.box;
      },
      onActivated: event(),
      onReplaced: event(),
      onRemoved: event(),
      onUpdated: event(),
    },
    extension: { isAllowedIncognitoAccess: async () => b.allowed },
    action: {
      setBadgeText: ({ text }) => (b.badge = text),
      setBadgeBackgroundColor: () => {},
      setIcon: async ({ tabId, path }) => b.icons.push([tabId, path[16]]),
    },
    scripting: {
      executeScript: async (what) => {
        if (b.closed) throw new Error("not allowed");
        b.scripts.push(what);
      },
    },
  };
  b.port = () => b.ports[b.ports.length - 1];
  return b;
}
