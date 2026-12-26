// The icon of the extension: a speech bubble on the websites of AI chats, and the minutes left before a limit ends, if
// the user wants to see them.
"use strict";

const SHOWN_FROM_MIN = 15;
const AMBER = "#8a5a00";
const icon = api.action ?? api.browserAction;
// The tabs that have the icon with the bubble.
const bubbles = new Set();

const pictures = (name) => ({ 16: `${name}-16.png`, 48: `${name}-48.png` });

async function showIcon(tab) {
  const wanted = !tab.incognito && !!frontOf(tab).chat && (await readSettings()).chatIcon;
  // The browser forgets the icon of a tab when that shows another page, so the bubble is set each time.
  if (!wanted && !bubbles.has(tab.id)) return;
  bubbles[wanted ? "add" : "delete"](tab.id);
  // The tab may be gone.
  await icon.setIcon({ tabId: tab.id, path: pictures(wanted ? "icon-chat" : "icon") }).catch(() => {});
}

function showIcons() {
  api.tabs.query({}).then((tabs) => tabs.forEach(showIcon), () => {});
  showMinutes();
}

// Asks for the limit of what is in front only while the user wants to see it.
async function showMinutes() {
  const text = (await readSettings()).minutes ? await minutesLeft() : "";
  icon.setBadgeBackgroundColor({ color: AMBER });
  icon.setBadgeText({ text });
}

async function minutesLeft() {
  if (!status?.tracking || status.frozen) return "";
  const { front } = await view();
  if (!front.key || !(front.kind === "private" ? status.private : status.websites)) return "";
  const limit = (await new Promise((done) => askFor({ want: "here", name: front.key }, done)))?.here?.limit;
  if (!limit || limit.free) return "";
  const mins = Math.ceil((limit.at - limit.spent) / 60000);
  return mins > 0 && mins <= SHOWN_FROM_MIN ? String(mins) : "";
}
