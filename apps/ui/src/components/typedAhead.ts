// A key typed or held before the person saw a question must not move off or press its safe button.

import { onCleanup } from "solid-js";

export const TYPED_AHEAD_MS = 250;

const KEY_EVENTS = ["keydown", "keypress", "keyup"] as const;

/** Only `Esc` gets through for the first `TYPED_AHEAD_MS`. */
export function ignoreTypedAhead(): void {
  const ignore = (event: KeyboardEvent) => {
    if (event.key !== "Escape") {
      event.preventDefault();
      event.stopPropagation();
    }
  };
  const stop = () => KEY_EVENTS.forEach((name) => document.removeEventListener(name, ignore, true));
  KEY_EVENTS.forEach((name) => document.addEventListener(name, ignore, true));
  const timer = setTimeout(stop, TYPED_AHEAD_MS);
  onCleanup(() => {
    clearTimeout(timer);
    stop();
  });
}
