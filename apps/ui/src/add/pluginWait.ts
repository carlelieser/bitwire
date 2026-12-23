// Download held for plugin descriptions still coming (PLUGINS §7.5 "The add
// dialog", "Plugins not shown"): it waits at most 5 s on the dialog's
// scheduler; past that it adds nothing and the rows say so, and the next
// Download goes without the descriptions that are still to come. Closing the
// dialog ends the wait.

import { createEffect, createSignal, onCleanup } from "solid-js";

import type { Scheduler } from "../engine/scheduler";
import type { Entry } from "./model";

export const DESCRIPTION_WAIT_MS = 5_000;

export interface WaitingDeps {
  scheduler: Scheduler;
  /** The plugins a row names whose descriptions are still to come. */
  loading: (entry: Entry) => readonly string[];
}

interface Wait {
  rows: readonly Entry[];
  finish: (isReady: boolean) => void;
}

export function createWaiting(deps: WaitingDeps) {
  const [stalled, setStalled] = createSignal<ReadonlyMap<string, readonly string[]>>(new Map());
  const [wait, setWait] = createSignal<Wait | undefined>();
  const isGivenUp = (entry: Entry) => deps.loading(entry).every((plugin) => stalled().get(entry.input)?.includes(plugin) === true);
  const heldBy = (rows: readonly Entry[]) => rows.filter((entry) => !isGivenUp(entry));
  createEffect(() => {
    const now = wait();
    if (now !== undefined && now.rows.every((entry) => deps.loading(entry).length === 0)) {
      now.finish(true);
    }
  });
  const until = (rows: readonly Entry[]): Promise<boolean> => {
    const held = heldBy(rows);
    if (held.length === 0) {
      return Promise.resolve(true);
    }
    return new Promise((resolve) => {
      const giveUp = () => {
        setStalled((all) => new Map([...all, ...held.map((entry) => [entry.input, deps.loading(entry)] as const)]));
        finish(false);
      };
      const cancel = deps.scheduler.after(DESCRIPTION_WAIT_MS, giveUp);
      const finish = (isReady: boolean) => {
        cancel();
        setWait(undefined);
        resolve(isReady);
      };
      setWait({ rows: held, finish });
    });
  };
  onCleanup(() => wait()?.finish(false));
  /** The plugins whose descriptions a row gave up on and that are still to come. */
  const stalledFor = (entry: Entry) => (stalled().get(entry.input) ?? []).filter((plugin) => deps.loading(entry).includes(plugin));
  return { until, stalledFor };
}
