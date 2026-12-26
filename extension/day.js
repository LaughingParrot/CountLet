// "My day": the websites with the most time today.
"use strict";

function bars(sites) {
  const most = Math.max(1, ...sites.map(([, ms]) => ms));
  return el("ul", { class: "bars" }, ...sites.map(([name, ms]) => {
    const part = el("u");
    part.style.width = `${Math.max(1, (100 * ms) / most)}%`;
    return el("li", {}, el("div", {}, el("span", { title: name }, name), el("span", { class: "soft" }, timeText(ms))), el("i", {}, part));
  }));
}

function dayView(day, go) {
  return [
    el("button", { class: "plain back", onclick: () => go("here"), "aria-label": "Back" }, symbol("left"), "This page"),
    el("h1", {}, "My day"),
    el("p", { class: "soft" }, !day ? "Tracking is off" : day.sites.length ? `${timeText(day.ms)} on websites today` : "Nothing is recorded yet today"),
    day && bars(day.sites),
  ];
}
