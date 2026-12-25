// An engine whose `job.checkDuplicates` and `job.add` answer only when a test
// says so, for the add dialog's duplicate check; every other call hangs, so
// probes stay out.

import { createRoot } from "solid-js";

import { EngineError, LinkError } from "../engine/errors";
import { type AddResult, type CheckDuplicatesResult, type DuplicateRow, EngineApi, type JobAddParams, type JobCheckDuplicatesParams } from "../engine/rpc.gen";
import type { EngineChange, EngineNotification, EngineTransport } from "../engine/transport";
import { type AddFormOptions, createAddForm } from "../add/form";
import { ManualScheduler } from "./manualScheduler";

export interface Asked {
  params: JobCheckDuplicatesParams;
  answer: (rows: DuplicateRow[]) => void;
  refuse: (error: Error) => void;
}

/** A `job.add` the engine holds until a test says how it goes. */
export interface HeldAdd {
  params: JobAddParams;
  /** The add made one job for each of `ids`. */
  made: (ids: string[]) => void;
  refuse: (error: Error) => void;
}

export const existing = (job: string): DuplicateRow => ({ kind: "existing", job, state: "paused" });
export const fresh: DuplicateRow = { kind: "fresh" };

/** The engine refused the call for a reason of its own. */
export const refusal = () => new EngineError({ code: -32603, message: "check broke", data: { kind: "internal" } });

/** The engine refused the whole call for the link at `path`. */
export const refusalAt = (path: string) => new EngineError({ code: 1104, message: "unsupported", data: { kind: "unsupported_locator", path } as never });

/** The call never reached the engine. */
export const away = () => new LinkError({ kind: "notConnected" });

/** The connection the call was sent on closed; `isStale` once the window has heard of a newer one. */
export const closedOn = (generation: number, isStale: boolean) => new LinkError({ kind: "closed", cause: "early eof" }, { generation, isStale });

export function gatedEngine() {
  const asked: Asked[] = [];
  const adds: HeldAdd[] = [];
  const api = new EngineApi({
    call: (method, params) => {
      if (method === "job.add") {
        return new Promise((resolve, reject) =>
          adds.push({
            params: params as JobAddParams,
            made: (ids) => resolve({ ids, jobs: ids.map((id) => ({ id })) } as unknown as AddResult),
            refuse: reject,
          }),
        );
      }
      if (method !== "job.checkDuplicates") {
        return new Promise(() => undefined);
      }
      return new Promise((resolve, reject) =>
        asked.push({
          params: params as JobCheckDuplicatesParams,
          answer: (duplicates) => resolve({ duplicates } satisfies CheckDuplicatesResult),
          refuse: reject,
        }),
      );
    },
  });
  return { api, asked, adds, inputs: () => asked.map((call) => call.params.inputs) };
}

/** A transport that says what the engine says, when a test tells it to, on connection 1 until it reconnects. */
export function talkingTransport() {
  const listeners = new Set<(notification: EngineNotification) => void>();
  const watchers = new Set<(change: EngineChange) => void>();
  let generation = 1;
  const transport: Pick<EngineTransport, "listen" | "watch" | "generation"> = {
    listen: (listener) => (listeners.add(listener), () => void listeners.delete(listener)),
    watch: (watcher) => (watchers.add(watcher), () => void watchers.delete(watcher)),
    generation: () => generation,
  };
  const say = (method: string) => listeners.forEach((listener) => listener({ method, params: {} }));
  const change = (change: EngineChange) => watchers.forEach((watcher) => watcher(change));
  return {
    transport,
    say,
    change,
    /** The shell opened the next connection: the window hears it, then the resync it brings. */
    reconnect: () => {
      generation += 1;
      change({ kind: "connected", info: { engine: "x", apiVersion: 1, dataDir: "/", methods: [], generation } });
      say("events.resync");
    },
    count: () => listeners.size + watchers.size,
  };
}

/** The dialog's form over `api`, its checks timed by a scheduler the test moves. */
export function openForm(api: EngineApi, text: string, limits?: AddFormOptions["limits"]) {
  const scheduler = new ManualScheduler();
  const heard = talkingTransport();
  const form = createRoot((dispose) => ({ form: createAddForm(api, text, { scheduler, transport: heard.transport, limits }), dispose }));
  return { ...form, scheduler, heard };
}
