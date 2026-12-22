// Solid's side of the Request tab: the selected job's saved options, read
// while the tab shows.

import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import type { EngineApi, RequestView } from "../engine/rpc.gen";
import type { Row } from "../jobs/table";
import { watchRequest } from "./requestFeed";

/** What decides whether the options can be read now. */
export interface RequestEnvironment {
  /** The window shows. */
  isVisible: Accessor<boolean>;
  /** The engine answers; the options are read again when it returns. */
  isConnected: Accessor<boolean>;
}

/** What a read was made for: a different one is a reason to read again. */
interface Reason {
  id: string;
  /** The job's added, updated, and state events so far; its progress is not one (`Row.revision`). */
  revision: number;
  attempt: number;
}

function isSameReason(first: Reason | undefined, second: Reason): boolean {
  return first?.id === second.id && first.revision === second.revision && first.attempt === second.attempt;
}

/** What the tab shows: the options once read, and why the last read failed. */
export function createRequest(api: EngineApi, row: Accessor<Row>, environment: RequestEnvironment) {
  const [request, setRequest] = createSignal<RequestView>();
  const [failure, setFailure] = createSignal<unknown>();
  const [attempt, setAttempt] = createSignal(0);
  const reason = createMemo(() => ({ id: row().job.id, revision: row().revision, attempt: attempt() }), undefined, { equals: isSameReason });
  let read: Reason | undefined;
  let shownId: string | undefined;
  const reset = () => {
    setRequest(undefined);
    setFailure(undefined);
  };
  createEffect(
    on([reason, environment.isConnected, environment.isVisible], ([current, isConnected, isVisible]) => {
      if (shownId !== current.id) {
        shownId = current.id;
        reset();
      }
      if (!isConnected) {
        read = undefined;
      }
      const isCurrent = isSameReason(read, current) && request() !== undefined && failure() === undefined;
      if (!isConnected || !isVisible || isCurrent) {
        return;
      }
      read = current;
      const listener = { onRequest: (next: RequestView) => (setRequest(next), setFailure(undefined)), onFailure: setFailure };
      onCleanup(watchRequest(api, current.id, listener));
    }),
  );
  return { request, isLoaded: () => request() !== undefined, failure, retry: () => setAttempt(attempt() + 1) };
}
