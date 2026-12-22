// Solid's side of the Request tab: the selected job's saved options, read
// while the tab shows.

import { type Accessor, batch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import type { EngineApi, RequestView } from "../engine/rpc.gen";
import type { Row } from "../jobs/table";
import { createRequestWatch } from "./requestReads";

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

/** What reads have told so far: the options, or why the last read failed, and how a retry the person asked for went. */
function createOutcome() {
  const [request, setRequest] = createSignal<RequestView>();
  const [failure, setFailure] = createSignal<unknown>();
  const [isRetrying, setRetrying] = createSignal(false);
  const [failureRun, setFailureRun] = createSignal(0);
  const [recoveries, setRecoveries] = createSignal(0);
  return {
    request,
    failure,
    isRetrying,
    failureRun,
    recoveries,
    reset: () =>
      batch(() => {
        setRequest(undefined);
        setFailure(undefined);
        setRetrying(false);
      }),
    asked: () => setRetrying(true),
    stopped: () => setRetrying(false),
    onRequest: (next: RequestView) =>
      batch(() => {
        setRecoveries(recoveries() + (isRetrying() && failure() !== undefined ? 1 : 0));
        setRequest(next);
        setFailure(undefined);
        setRetrying(false);
      }),
    /** A failure the person has not seen yet, or one that answers their retry, is a new run: it is announced again. */
    onFailure: (error: unknown) =>
      batch(() => {
        setFailureRun(failureRun() + (failure() === undefined || isRetrying() ? 1 : 0));
        setFailure(() => error);
        setRetrying(false);
      }),
  };
}

/** What the tab shows: the options once read, and why the last read failed. */
export function createRequest(api: EngineApi, row: Accessor<Row>, environment: RequestEnvironment) {
  const outcome = createOutcome();
  const [attempt, setAttempt] = createSignal(0);
  const reason = createMemo(() => ({ id: row().job.id, revision: row().revision, attempt: attempt() }), undefined, { equals: isSameReason });
  let read: Reason | undefined;
  let shownId: string | undefined;
  let askedAttempt = 0;
  /** A retry the person asked for was still waiting when the last read was stopped: the read that replaces it is for that retry too. */
  let isAskStillOpen = false;
  const watch = createRequestWatch(api);
  createEffect(
    on([reason, environment.isConnected, environment.isVisible], ([current, isConnected, isVisible]) => {
      const isSameJob = shownId === current.id;
      const isAsked = isAskStillOpen && isSameJob;
      isAskStillOpen = false;
      if (!isSameJob) {
        shownId = current.id;
        outcome.reset();
      }
      if (!isConnected) {
        read = undefined;
      }
      const isCurrent = isSameReason(read, current) && outcome.request() !== undefined && outcome.failure() === undefined;
      if (!isConnected || !isVisible || isCurrent) {
        return;
      }
      if (current.attempt !== askedAttempt || isAsked) {
        askedAttempt = current.attempt;
        outcome.asked();
      }
      read = current;
      onCleanup(watch(current.id, { onRequest: outcome.onRequest, onFailure: outcome.onFailure }));
      onCleanup(() => {
        isAskStillOpen = outcome.isRetrying();
        outcome.stopped();
      });
    }),
  );
  return {
    request: outcome.request,
    isLoaded: () => outcome.request() !== undefined,
    failure: outcome.failure,
    /** A retry the person asked for is waiting for its read. */
    isRetrying: outcome.isRetrying,
    /** Counts the failures to announce. */
    failureRun: outcome.failureRun,
    /** Counts the retries that ended a failure. */
    recoveries: outcome.recoveries,
    retry: () => setAttempt(attempt() + 1),
  };
}
