// The one clock behind every "retry in" countdown. It ticks only while a
// waiting row watches it (FEATURES §5 "State").

import { createEffect, createSignal, onCleanup } from "solid-js";

export interface RetryClock {
  /** Unix seconds as of the last tick. */
  now: () => number;
  /** Starts the ticks if none run; the returned function stops watching. */
  watch: () => () => void;
}

const TICK_MS = 1000;

export function createRetryClock(readSeconds: () => number, tickMs: number = TICK_MS): RetryClock {
  const [now, setNow] = createSignal(readSeconds());
  let watchers = 0;
  let timer: ReturnType<typeof setInterval> | undefined;
  const watch = () => {
    if (watchers === 0) {
      setNow(readSeconds());
      timer = setInterval(() => setNow(readSeconds()), tickMs);
    }
    watchers += 1;
    return () => {
      watchers -= 1;
      if (watchers === 0) {
        clearInterval(timer);
        timer = undefined;
      }
    };
  };
  return { now, watch };
}

export const retryClock = createRetryClock(() => Date.now() / 1000);

/** Watches the clock while `isWaiting()` holds, and stops when it ceases or the owner goes. */
export function watchWhile(isWaiting: () => boolean, clock: RetryClock = retryClock): void {
  createEffect(() => {
    if (isWaiting()) {
      onCleanup(clock.watch());
    }
  });
}
