// A clock a test moves by hand: nothing happens until `advance`.

import type { Clock } from "./clock";

export interface ManualClock extends Clock {
  /** Moves time forward, running every timer that falls due in order, and waits for each run to finish. */
  advance: (ms: number) => Promise<void>;
}

export function createManualClock(start = 0): ManualClock {
  let time = start;
  const timers = new Map<number, { every: number; next: number; run: () => void | Promise<void> }>();
  let nextId = 0;
  const earliest = (limit: number) => [...timers.values()].filter((timer) => timer.next <= limit).sort((left, right) => left.next - right.next)[0];
  return {
    now: () => time,
    every: (ms, run) => {
      const id = nextId++;
      timers.set(id, { every: ms, next: time + ms, run });
      return () => void timers.delete(id);
    },
    advance: async (ms) => {
      const limit = time + ms;
      for (let timer = earliest(limit); timer !== undefined; timer = earliest(limit)) {
        time = timer.next;
        timer.next += timer.every;
        await timer.run();
      }
      time = limit;
    },
  };
}
