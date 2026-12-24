// Runs in the page of an AI chat, and only after the user has pressed "Add to chat" there. It puts the text into the
// message box. It reads no message and presses nothing: the user looks at the text and sends it.
"use strict";

(() => {
  if (globalThis.countletIsHere) return;
  globalThis.countletIsHere = true;

  const KNOWN = ["#prompt-textarea", "rich-textarea .ql-editor", "fieldset .ProseMirror", ".ProseMirror"];
  const ANY = '[contenteditable="true"], textarea';
  const isUsable = (e) => e.matches(ANY) && !e.disabled && !e.readOnly && e.getClientRects().length > 0;

  // The box for a new message is the last one: an older message may be open for editing above it.
  function findBox() {
    for (const kind of [...KNOWN, ANY]) {
      const box = [...document.querySelectorAll(kind)].filter(isUsable).pop();
      if (box) return box;
    }
    return null;
  }

  const textOf = (box) => (box.matches("textarea") ? box.value : box.textContent).replace(/\s+/g, "");

  function goToEnd(box) {
    box.focus();
    if (box.matches("textarea")) {
      box.setSelectionRange(box.value.length, box.value.length);
      return;
    }
    const all = document.createRange();
    all.selectNodeContents(box);
    all.collapse(false);
    const now = getSelection();
    now.removeAllRanges();
    now.addRange(all);
  }

  function paste(box, text) {
    const data = new DataTransfer();
    data.setData("text/plain", text);
    box.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
  }

  function insert(text) {
    const box = findBox();
    if (!box) return false;
    const before = textOf(box);
    const whole = before ? `\n\n${text}` : text;
    // Editors differ in what they understand. The second way is only for those on which the first has no effect.
    for (const way of [() => document.execCommand("insertText", false, whole), () => paste(box, whole)]) {
      goToEnd(box);
      way();
      if (textOf(box) !== before) return true;
    }
    return false;
  }

  (globalThis.browser ?? globalThis.chrome).runtime.onMessage.addListener((m, sender, answer) => {
    if (typeof m?.insert === "string") answer({ done: insert(m.insert) });
  });
})();
