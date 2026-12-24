// An engine whose `job.checkDuplicates` answers only when a test says so, for
// the add dialog's duplicate check; every other call hangs, so probes stay out.

import { createRoot } from "solid-js";

import { EngineError, LinkError } from "../engine/errors";
import { type CheckDuplicatesResult, type DuplicateRow, EngineApi, type JobCheckDuplicatesParams } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { createAddForm } from "../add/form";
import { ManualScheduler } from "./manualScheduler";

export interface Asked {
  params: JobCheckDuplicatesParams;
  answer: (rows: DuplicateRow[]) => void;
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

export function gatedEngine() {
  const asked: Asked[] = [];
  const api = new EngineApi({
    call: (method, params) => {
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
  return { api, asked, inputs: () => asked.map((call) => call.params.inputs) };
}

/** A transport that says what the engine says, when a test tells it to. */
export function talkingTransport() {
  const listeners = new Set<(notification: EngineNotification) => void>();
  const transport: Pick<EngineTransport, "listen"> = {
    listen: (listener) => (listeners.add(listener), () => void listeners.delete(listener)),
  };
  return { transport, say: (method: string) => listeners.forEach((listener) => listener({ method, params: {} })), count: () => listeners.size };
}

/** The dialog's form over `api`, its checks timed by a scheduler the test moves. */
export function openForm(api: EngineApi, text: string) {
  const scheduler = new ManualScheduler();
  const heard = talkingTransport();
  const form = createRoot((dispose) => ({ form: createAddForm(api, text, { scheduler, transport: heard.transport }), dispose }));
  return { ...form, scheduler, heard };
}
