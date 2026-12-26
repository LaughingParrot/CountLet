// What an address is called: a website by its name, and a page of the browser itself, such as its settings, by the first
// word of its address.
"use strict";

const INSIDE = ["about", "chrome", "edge", "brave", "opera", "vivaldi", "chrome-search"];
const OF_EXTENSIONS = ["chrome-extension", "moz-extension", "extension"];
// Vivaldi's own pages belong to an extension that is a part of it.
const VIVALDI = "mpognobbkildjkofajifpdfhcoklimli";
// Edge shows its new tab from the web.
const EDGE_NEW_TAB = "ntp.msn.com";

// The word for a page of the browser, or nothing for a website, a file, and everything else.
function pageOf(address) {
  const [, scheme, host, path] = /^([a-z-]+):(?:\/\/)?([^/?#]*)([^?#]*)/.exec(String(address).toLowerCase()) ?? [];
  if (scheme === "https") return host === EDGE_NEW_TAB ? "newtab" : null;
  const parts = (path ?? "").split("/").filter(Boolean);
  let word = null;
  if (INSIDE.includes(scheme)) {
    word = host === "vivaldi-webui" ? parts[0] : host;
  } else if (OF_EXTENSIONS.includes(scheme)) {
    word = host === VIVALDI ? parts[parts.indexOf("components") + 1] : "extensions";
  }
  return /^[a-z0-9-]{1,40}$/.test(word ?? "") ? word : null;
}

// The site and the path of an address, without what follows ? or #.
function placeOf(address) {
  try {
    const u = new URL(address);
    if (u.protocol !== "https:" && u.protocol !== "http:") return null;
    return { site: u.hostname, path: u.pathname.toLowerCase() };
  } catch {
    return null;
  }
}

// Whether a place lies in what the user has named: site.example also means mail.site.example and
// site.example/images, and site.example/images also means site.example/images/a, but not /images2.
function isWithin(place, named) {
  const wide = placeOf(`https://${named}`);
  if (!wide) return false;
  const [site, whole] = [bare(place.site), bare(wide.site)];
  if (site !== whole && !site.endsWith(`.${whole}`)) return false;
  const start = wide.path.replace(/\/+$/, "");
  const path = place.path.replace(/\/{2,}/g, "/");
  return !start || path === start || path.startsWith(`${start}/`);
}

// CountLet says every site without its www.
function bare(site) {
  return site.startsWith("www.") && site.indexOf(".", 4) > 0 ? site.slice(4) : site;
}
