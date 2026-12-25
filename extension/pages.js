// The pages of a browser itself, such as its settings. Only the first word of their address is ever said.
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
