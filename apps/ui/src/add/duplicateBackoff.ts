// The wait before a refused duplicate check is asked again: 1 s, doubling up
// to 30 s, on the scheduler it is given.

import type { Scheduler } from "../engine/scheduler";

/** The first wait before a refused check is asked again. */
export const RETRY_FIRST_MS = 1_000;

/** The longest wait between asks of a refused check. */
export const RETRY_MAX_MS = 30_000;

/** Runs `run` after each wait `later` starts, one at a time. */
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
