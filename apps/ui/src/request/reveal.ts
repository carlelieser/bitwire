// A closed Advanced section opens when something in it needs the person, and
// from then on it is the person's to close.

import { createEffect, on } from "solid-js";

/** Calls `reveal` when `key` becomes a different, non-blank text, and once at the start if it is not blank. */
export function revealOnChange(key: () => string, reveal: () => void): void {
  createEffect(
    on(key, (now) => {
      if (now !== "") {
        reveal();
      }
    }),
  );
}
