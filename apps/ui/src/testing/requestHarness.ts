import { createRoot, createSignal } from "solid-js";
import { vi } from "vitest";

import { EngineApi, type JobView, type RequestView } from "../engine/rpc.gen";
import { JobTable, type Row } from "../jobs/table";
import { refused } from "../preview/refusals";
import { job } from "../sidebar/fixtures";
import { createRequest } from "../detail/requestLive";

export const FIRST: RequestView = { headerNames: ["Authorization"] };
export const SECOND: RequestView = { cookies: { count: 1, names: ["session"] } };

/** An engine holding `views` by job id, whose keychain is locked while `isLocked` is set. */
function engine(views: Record<string, RequestView>, start: Start) {
  const reads: string[] = [];
  const keychain: { isLocked: boolean; detail?: Detail } = { isLocked: start.isLocked === true, ...(start.detail === undefined ? {} : { detail: start.detail }) };
  const api = new EngineApi({
    call: (_method, params) => {
      const { id } = params as { id: string };
      reads.push(id);
      if (!keychain.isLocked) {
        return Promise.resolve({ request: views[id] ?? {} });
      }
      const { detail } = keychain;
      return Promise.reject(detail === undefined ? new Error("locked") : refused({ kind: "storage", error: { kind: "storage", detail } }, "the credential store could not be reached"));
    },
  });
  return { api, reads, keychain };
}

export type Detail = "credentials_unavailable" | "credentials_unreadable";

export interface Start {
  isLocked?: boolean;
  detail?: Detail;
  isHidden?: boolean;
  isAway?: boolean;
}

/** A job table the tab's row comes from, as in the window: events change it, progress included. */
export function harness(views: Record<string, RequestView>, first: JobView = job("j1", { state: "paused" }), start: Start = {}) {
  const fake = engine(views, start);
  const table = new JobTable();
  table.load([first]);
  return createRoot((dispose) => {
    const [row, setRow] = createSignal<Row>(table.row(first.id) as Row);
    const [isVisible, setVisible] = createSignal(start.isHidden !== true);
    const [isConnected, setConnected] = createSignal(start.isAway !== true);
    const live = createRequest(fake.api, row, { isVisible, isConnected });
    const select = (next: JobView) => {
      table.load([next]);
      setRow(table.row(next.id) as Row);
    };
    const receive = (method: string, params: Record<string, unknown>) => {
      table.apply({ method, params: { seq: 1, ...params } });
      setRow(table.row(row().job.id) as Row);
    };
    return { ...fake, live, dispose, select, receive, setVisible, setConnected, job: () => row().job };
  });
}

export const progress = (completedBytes: number) => ({ jobs: [{ id: "j1", completedBytes, bytesPerSecond: 1000, connections: 2 }] });

export const settle = () => vi.advanceTimersByTimeAsync(0);

