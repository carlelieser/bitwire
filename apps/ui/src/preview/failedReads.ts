// The first reads of each thing the main window loads that fail, as an engine
// that is not ready does.

import type { LoadKind } from "../engine/loadFailures";
import { refused } from "./refusals";

/** How many of the first reads of each thing fail. */
export type FailedReads = Partial<Record<LoadKind, number>>;

const METHODS: Record<LoadKind, string> = {
  downloads: "jobList",
  queues: "queueList",
  categories: "settingsGet",
  history: "engineStatus",
  counts: "jobCounts",
};

type Read = (...params: unknown[]) => Promise<unknown>;

/** Replaces the engine's read of each named thing with one that fails its first `n` calls. */
export function failFirstReads(engine: object, plan: FailedReads = {}): void {
  for (const [kind, count] of Object.entries(plan)) {
    const name = METHODS[kind as LoadKind];
    const read = Reflect.get(engine, name) as Read;
    let left = count;
    Reflect.set(engine, name, (...params: unknown[]) => {
      if (left > 0) {
        left -= 1;
        return Promise.reject(refused({ kind: "internal" }, "the engine is not ready"));
      }
      return read.apply(engine, params);
    });
  }
}
