// A question takes no key but Esc as it opens (P-101 b): a key typed or held
// before the person saw it must not move off or press its safe button.

import { onCleanup } from "solid-js";

/** How long after a question opens that only `Esc` gets through. */
export const TYPED_AHEAD_MS = 250;

const KEY_EVENTS = ["keydown", "keypress", "keyup"] as const;

/** Ignores every key but `Esc` for the first `TYPED_AHEAD_MS` of the calling component's life. */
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
