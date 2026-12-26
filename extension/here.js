// What the window shows about the website, page of the browser or private window in front: its time and its buttons.
// Everything about it comes from CountLet. While tracking is off nothing is asked, so no name leaves the browser.
"use strict";

const RING = 2 * Math.PI * 50;
// A limit that ends in so many minutes is said.
const CLOSE_MIN = 15;
const OWN = "\nown";

const LOCAL = {
  // How it looks as long as CountLet is not asked.
  off: (front, status) => ({
    title: front.title,
    ms: null,
    visits: 0,
    limit: null,
    tracking: { on: false, usable: false, text: "Off", name: "Tracking: off in CountLet" },
    alerts: { on: false, usable: false, text: "Off", name: "Alerts: needs tracking" },
    time_limit: { on: false, usable: false, text: "–", name: "Time limit: needs tracking" },
    call: front.kind === "site" ? { on: front.call, usable: true, text: front.call ? "On" : "Off", name: `Call site: ${front.call ? "on" : "off"}` } : null,
    counts_as: null,
    note: null,
  }),
  // Private windows of which CountLet hears nothing yet. Their switch is here too.
  unknown: (front, status) => ({ ...LOCAL.off(front, status), tracking: { on: false, usable: true, text: "Off", name: "Tracking: off" } }),
};

function ring(h, onclick) {
  const NS = "http://www.w3.org/2000/svg";
  const [spent, of, free] = [h.limit?.spent ?? h.ms, h.limit?.at, h.limit?.free];
  const over = !!of && !free && spent >= of;
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("viewBox", "0 0 108 108");
  const circle = (kind, part) => {
    const c = document.createElementNS(NS, "circle");
    for (const [name, value] of Object.entries({ class: kind, cx: 54, cy: 54, r: 50, "stroke-dasharray": RING, "stroke-dashoffset": RING * (1 - part) })) {
      c.setAttribute(name, value);
    }
    svg.append(c);
  };
  circle("track", 1);
  if (of && !free && spent > 0) circle("part", Math.min(1, Math.max(0.01, spent / of)));
  const time = spent === null ? "–" : timeText(spent);
  const below = spent === null ? "not tracked" : over ? "limit reached" : free ? "no limit today" : of ? `of ${timeText(of)}` : "today";
  return el("button", { class: over ? "ring over" : "ring", title: "Show my day", "aria-label": `${time} ${below}. Show my day`, onclick },
    svg, el("b", { class: time.length > 8 ? "long" : "" }, time), el("small", {}, below));
}

function about(front, h) {
  if (front.kind === "private") return "All private windows together";
  if (front.kind === "page") return "A page of your browser";
  if (h.ms === null) return "Nothing is recorded";
  return h.visits > 1 ? `${h.visits} visits` : "First visit today";
}

function tile(icon, label, t, act) {
  const props = { class: t.on ? "tile on" : "tile", title: t.name, "aria-label": t.name, "aria-pressed": String(t.on), disabled: !t.usable };
  return el("button", { ...props, onclick: act }, symbol(icon), el("b", {}, label), el("small", {}, t.text));
}

// Where the time of a page counts. The list is the browser's own, so it works with the keyboard as well.
function countsTile(h, categories, choose) {
  const now = h.counts_as;
  const names = categories.includes(now) ? categories : [now, ...categories];
  const list = el("select", { "aria-label": "Counts as" },
    ...names.map((c) => el("option", { value: c, selected: c === now }, c)), el("option", { value: OWN }, "Own name…"));
  list.disabled = !h.tracking.on;
  list.addEventListener("change", () => choose(list.value));
  return el("div", { class: "tile counts", title: `Counts as: ${now}`, "aria-disabled": String(list.disabled) },
    symbol("counts"), el("b", {}, "Counts as", small("down")), el("small", {}, now), list);
}

function small(name) {
  const s = symbol(name);
  s.setAttribute("class", "symbol arrow");
  return s;
}

// `act` carries out a button and shows what came of it.
function hereView({ front, status, h, naming, act, go }) {
  const press = (what) => () => act({ want: "press", name: front.key, what }, what);
  const privateOff = front.kind === "private" && !status.private;
  const tracking = privateOff ? () => act({ want: "private", on: true }, "tracking") : press("tracking");
  const over = h.limit && !h.limit.free && h.limit.spent >= h.limit.at;
  const minutes = h.limit && !h.limit.free ? Math.ceil((h.limit.at - h.limit.spent) / 60000) : 0;
  const left = minutes > 0 && minutes <= CLOSE_MIN ? minutes : 0;
  const label = { site: "Call site", page: "Counts as" }[front.kind];
  const tiles = [
    tile("tracking", "Tracking", h.tracking, tracking),
    tile("alerts", "Alerts", h.alerts, press("alerts")),
    tile("limit", "Time limit", h.time_limit, press("limit")),
    label === "Call site" && h.call && tile("call", label, h.call, press("call")),
    label === "Counts as" && h.counts_as && countsTile(h, status.categories, (c) => (c === OWN ? go("naming") : act({ want: "counts", name: front.key, category: c }, "counts"))),
  ];
  return [
    status.in_call && el("div", { class: "banner good", role: "status" }, symbol("call"), el("span", {}, el("b", {}, "Call in progress"), el("br"), "Nothing will cover or mute it")),
    !status.tracking && el("div", { class: "banner" }, symbol("tracking"), el("span", {}, `Tracking off${status.until ? ` ${status.until}` : ""}`),
      el("button", { class: "button", onclick: () => act({ want: "track" }) }, "Turn on")),
    el("div", { class: "top" }, ring(h, () => go("day")), el("div", { class: "name" },
      el("h1", {}, h.title.replace(/ page$/, "")),
      el("p", { class: "soft" }, h.limit?.of ? `Limit for ${h.limit.of}` : about(front, h)),
      left > 0 && el("p", { class: "close" }, `${left} min left`),
      h.call?.on && el("span", { class: "tag" }, symbol("call"), "Call site"))),
    el("div", { class: "tiles" }, ...tiles.filter(Boolean)),
    naming && nameField(front, act, go),
    over && el("div", { class: "acts" },
      el("button", { class: "button", onclick: () => act({ want: "free", name: front.key }) }, "No limit today"),
      el("button", { class: "button main", onclick: () => act({ want: "more", name: front.key }) }, "15 more minutes")),
    h.note && el("p", { class: "soft", role: "status" }, h.note),
  ];
}

function nameField(front, act, go) {
  const name = el("input", { class: "field", maxlength: "30", placeholder: "Own name", "aria-label": "Own name" });
  const done = () => {
    const category = name.value.trim().replace(/\s+/g, " ");
    if (category) act({ want: "counts", name: front.key, category }, "counts").then(() => go("here"));
  };
  name.addEventListener("keydown", (e) => e.key === "Enter" && done());
  setTimeout(() => name.focus());
  return el("div", { class: "own" }, name, el("button", { class: "button main", onclick: done }, "Save"));
}

function sharedNow(front, status) {
  if (!status.tracking || (front.kind === "private" ? !status.private : !status.websites)) return "Nothing is shared now";
  if (front.kind === "private") return 'Only "private window" is shared';
  if (front.kind === "page") return `Only the word "${front.word}" is shared`;
  if (front.kind === "site") return front.part ? "Only the website's name and the part you named" : "Only the website's name is shared";
  return "Nothing is shared now";
}

function sharedList() {
  const list = (kind, icon, all) => all.map((text) => el("li", { class: kind }, symbol(icon), text));
  return el("ul", { class: "shared" },
    ...list("yes", "check", ["The website's name, such as shop.example", "The parts of websites that you named in CountLet", 'One word for a page of the browser, such as "downloads"', "That a private window is open, if you allow it"]),
    ...list("no", "cross", ["Full addresses", "What you search for", "What is on the page", "Any name in private windows"]));
}

function sharedView(back) {
  return [
    el("button", { class: "plain back", onclick: back, "aria-label": "Back" }, symbol("left"), "Back"),
    el("h1", {}, "What is shared"),
    el("p", { class: "soft" }, "Only with CountLet on this computer, never over the internet"),
    sharedList(),
  ];
}
