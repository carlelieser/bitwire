// The wait before a refused duplicate check is asked again: 1 s, doubling up
// to 30 s, on the scheduler it is given.

import type { Scheduler } from "../engine/scheduler";

export const RETRY_FIRST_MS = 1_000;

export const RETRY_MAX_MS = 30_000;

export function createBackoff(scheduler: Scheduler, run: () => void) {
  let delay = RETRY_FIRST_MS;
  let cancel: (() => void) | undefined;
  const stop = () => {
    cancel?.();
    cancel = undefined;
  };
  return {
    stop,
    /** The next wait is the first again. */
    reset: () => {
      stop();
      delay = RETRY_FIRST_MS;
    },
    later: () => {
      stop();
      const wait = delay;
      delay = Math.min(delay * 2, RETRY_MAX_MS);
      cancel = scheduler.after(wait, () => {
        cancel = undefined;
        run();
      });
    },
  };
}
