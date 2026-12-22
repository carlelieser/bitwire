// The keys of the search field (FEATURES §5 "Job list"): the shortcut that
// focuses it, and what ↓, Enter, and Esc do inside it.

import { onCleanup } from "solid-js";

import { isComposingKey } from "../components/composition";
import { isDialogShowing } from "../components/dialogShowing";

function hasOnlyPlatformModifier(event: KeyboardEvent, isMac: boolean): boolean {
  const isModifier = isMac ? event.metaKey : event.ctrlKey;
  return isModifier && !event.altKey && !event.shiftKey;
}

/** By the key's place on the keyboard, so a layout of another script finds it where the Latin one does. */
function isFindKey(event: KeyboardEvent, isMac: boolean): boolean {
  return event.code === "KeyF" && hasOnlyPlatformModifier(event, isMac);
}

/** ⌘/Ctrl+F, unless a dialog is open. */
export function createFocusShortcut(isMac: boolean, focus: () => void) {
  const onKey = (event: KeyboardEvent) => {
    if (isFindKey(event, isMac) && !isDialogShowing()) {
      event.preventDefault();
      focus();
    }
  };
  document.addEventListener("keydown", onKey);
  onCleanup(() => document.removeEventListener("keydown", onKey));
}

export interface FieldKeyActions {
  clear: () => void;
  leave: () => void;
}

/** Esc clears text, and leaves from an empty field; ↓ and Enter leave. The keys it takes go no further; those of an input method composing are its own. */
export function handleFieldKey(event: KeyboardEvent, value: string, actions: FieldKeyActions): void {
  if (isComposingKey(event)) {
    return;
  }
  const isLeaveKey = event.key === "ArrowDown" || event.key === "Enter";
  const isClearing = event.key === "Escape" && value !== "";
  const isLeaving = isLeaveKey || (event.key === "Escape" && value === "");
  if (!isClearing && !isLeaving) {
    return;
  }
  (isClearing ? actions.clear : actions.leave)();
  event.preventDefault();
  event.stopPropagation();
}
