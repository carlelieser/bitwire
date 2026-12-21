// The ways the add dialog opens from the keyboard (FEATURES §5 "Add dialog").

import { onCleanup } from "solid-js";

import type { AddSession } from "./session";

export function isTextField(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
}

/** ⌘/Ctrl+N opens it, and so does a paste outside a text field. */
export function createAddTriggers(session: AddSession, isMac: boolean, onPaste: (text: string) => void): void {
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "n" && (isMac ? event.metaKey : event.ctrlKey) && !session.isOpen()) {
      event.preventDefault();
      session.open("");
    }
  };
  const paste = (event: ClipboardEvent) => {
    const text = event.clipboardData?.getData("text/plain").trim() ?? "";
    if (text !== "" && !isTextField(event.target) && !session.isOpen()) {
      event.preventDefault();
      onPaste(text);
    }
  };
  document.addEventListener("keydown", onKey);
  document.addEventListener("paste", paste);
  onCleanup(() => {
    document.removeEventListener("keydown", onKey);
    document.removeEventListener("paste", paste);
  });
}
