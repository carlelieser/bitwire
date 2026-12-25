// An engine whose every read waits until a test answers or fails it, so a test
// decides the order the replies arrive in.

import { vi } from "vitest";

import { DEFAULT_BUILTIN } from "../categories/list";
import type { EngineNotification, EngineTransport } from "../engine/transport";

interface Held {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
}

export const SETTINGS = { "categories.builtin": DEFAULT_BUILTIN, "categories.user": [], "storage.sort_by_category": false, "storage.default_dir": "/Downloads" };

const ANSWERS: Record<string, unknown> = {
  "job.list": { jobs: [] },
  "job.counts": { all: 0, states: [], queues: [], categories: [] },
  "queue.list": { queues: [] },
  "engine.status": { version: "1", runningJobs: 0, queuedJobs: 0, pausedJobs: 0, hasHadJobs: false },
  "settings.get": SETTINGS,
};

export function heldEngine() {
  const calls = new Map<string, Held[]>();
  const listeners = new Set<(notification: EngineNotification) => void>();
  const transport = {
    call: (method: string) =>
      new Promise((resolve, reject) => {
        calls.set(method, [...(calls.get(method) ?? []), { resolve, reject }]);
      }),
    listen: (listener: (notification: EngineNotification) => void) => (listeners.add(listener), () => void listeners.delete(listener)),
    watch: () => () => undefined,
  } as unknown as EngineTransport;
  const held = (method: string, nth: number): Held => {
    const call = calls.get(method)?.[nth];
    if (call === undefined) {
      throw new Error(`No ${method} read number ${nth} was made`);
    }
    return call;
  };
  return {
    transport,
    /** How many reads of `method` were made. */
    reads: (method: string) => calls.get(method)?.length ?? 0,
    /** The engine answers the `nth` read of `method`, with `reply` or an empty answer. */
    answer: async (method: string, nth = 0, reply: unknown = ANSWERS[method]) => {
      held(method, nth).resolve(reply);
      await vi.advanceTimersByTimeAsync(0);
    },
    /** The `nth` read of `method` fails with `reason`. */
    fail: async (method: string, reason: string, nth = 0) => {
      held(method, nth).reject(new Error(reason));
      await vi.advanceTimersByTimeAsync(0);
    },
    /** The `nth` read of `method` fails with `error`, as the shell rejects it. */
    failWith: async (method: string, error: Error, nth = 0) => {
      held(method, nth).reject(error);
      await vi.advanceTimersByTimeAsync(0);
    },
    /** The engine tells the window something. */
    send: async (method: string, params: unknown = {}) => {
      listeners.forEach((listener) => listener({ method, params }));
      await vi.advanceTimersByTimeAsync(0);
    },
  };
}
