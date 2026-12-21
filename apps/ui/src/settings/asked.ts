// What the system says about Bitwire, asked again whenever the window comes
// forward, since the person may have changed it in the system's settings in
// the meantime. A failed question is an answer of its own, never a throw.

import { createEffect, createSignal, onCleanup, untrack } from "solid-js";

import { reasonOf } from "../engine/errors";

export type Asked<T> = { kind: "waiting" } | { kind: "known"; value: T } | { kind: "failed"; reason: string };

const WAITING = { kind: "waiting" } as const;

/** Tells when the window comes forward; the returned function stops it. */
export type OnForward = (listener: () => void) => () => void;

export const windowForward: OnForward = (listener) => {
  globalThis.addEventListener("focus", listener);
  return () => globalThis.removeEventListener("focus", listener);
};

/** The latest answer to `ask`, asked while `isAsking` holds and again on each `onForward`. */
export function createAsked<T>(ask: () => Promise<T>, isAsking: () => boolean, onForward: OnForward): () => Asked<T> {
  const [asked, setAsked] = createSignal<Asked<T>>(WAITING);
  let latest = 0;
  const run = () => {
    const ticket = ++latest;
    if (!isAsking()) {
      setAsked(WAITING);
      return;
    }
    const isLatest = () => ticket === latest;
    untrack(ask).then(
      (value) => isLatest() && setAsked({ kind: "known", value }),
      (error: unknown) => isLatest() && setAsked({ kind: "failed", reason: reasonOf(error) }),
    );
  };
  createEffect(run);
  onCleanup(onForward(run));
  return asked;
}

/** The value, when it is known. */
export function known<T>(asked: Asked<T>): T | undefined {
  return asked.kind === "known" ? asked.value : undefined;
}
