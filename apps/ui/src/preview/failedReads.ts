import type { LoadKind } from "../engine/loadFailures";
import { refused } from "./refusals";

export type FailedReads = Partial<Record<LoadKind, number>>;

const METHODS: Record<LoadKind, string> = {
  downloads: "jobList",
  queues: "queueList",
  categories: "settingsGet",
  history: "engineStatus",
  counts: "jobCounts",
};

type Read = (...params: unknown[]) => Promise<unknown>;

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
