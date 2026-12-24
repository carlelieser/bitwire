// The sidebar's counts as the engine holds them: `job.counts`, read again at
// most once per window after an event that changes one (ARCHITECTURE §9.4),
// on the window's trailing edge, never while the engine is away.

import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { EngineTransport } from "../engine/transport";
import { changesCounts } from "./countEvents";
import { type Counts, countsFromResult, sameCounts } from "./counts";

/** Events within this long of the first one are answered by one read, made when it ends. */
export const COUNTS_WINDOW_MS = 500;

export interface CountsLink {
  isConnected: Accessor<boolean>;
  scheduler: Scheduler;
}

/** `null` until the engine's first answer; a failed read leaves the last numbers and is reported. */
export function createLiveCounts(api: Pick<EngineApi, "jobCounts">, transport: EngineTransport, link: CountsLink, onFailure: (error: unknown) => void): Accessor<Counts | null> {
  const [counts, setCounts] = createSignal<Counts | null>(null, {
    equals: (left, right) => left === right || (left !== null && right !== null && sameCounts(left, right)),
  });
  let cancelWait: (() => void) | undefined;
  let started = 0;
  let applied = 0;
  let isStopped = false;
  const stopWaiting = () => {
    cancelWait?.();
    cancelWait = undefined;
  };
  const read = () => {
    stopWaiting();
    started += 1;
    const mine = started;
    api.jobCounts().then(
      (result) => {
        if (!isStopped && mine > applied) {
          applied = mine;
          setCounts(countsFromResult(result));
        }
      },
      (error: unknown) => !isStopped && onFailure(error),
    );
  };
  const readAfterWindow = () => {
    if (cancelWait === undefined && link.isConnected()) {
      cancelWait = link.scheduler.after(COUNTS_WINDOW_MS, () => {
        cancelWait = undefined;
        if (link.isConnected()) {
          read();
        }
      });
    }
  };
  onCleanup(transport.listen((notification) => changesCounts(notification) && readAfterWindow()));
  createEffect(on(link.isConnected, (isConnected) => (isConnected ? read() : stopWaiting())));
  onCleanup(() => {
    isStopped = true;
    stopWaiting();
  });
  return counts;
}
