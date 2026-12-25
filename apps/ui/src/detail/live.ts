// Solid's side of the pane's data: the selected job's live detail, and
// the queues.

import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import { isStale } from "../engine/errors";
import type { LoadReport } from "../engine/loadFailures";
import { ReadOrder } from "../engine/readOrder";
import type { EngineApi, JobView, QueueView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { viewState } from "../jobs/format";
import { watchJob } from "./poll";
import { createBackoff } from "./retry";

export function createVisibility(): Accessor<boolean> {
  const [isVisible, setVisible] = createSignal(!document.hidden);
  const update = () => setVisible(!document.hidden);
  document.addEventListener("visibilitychange", update);
  onCleanup(() => document.removeEventListener("visibilitychange", update));
  return isVisible;
}

/** Reads again on every state change, and every `period` while the job runs and the window shows. */
export function createDetail(api: EngineApi, job: Accessor<JobView>, period: Accessor<number>) {
  const [detail, setDetail] = createSignal<JobView>();
  const [failure, setFailure] = createSignal<unknown>();
  const isVisible = createVisibility();
  const id = createMemo(() => job().id);
  const state = createMemo(() => job().state);
  const everyMs = createMemo(() => (isVisible() && viewState(state()) === "downloading" ? period() : null));
  createEffect(on(id, () => setDetail(undefined)));
  createEffect(
    on([id, state, everyMs], ([jobId, , every]) => {
      const onJob = (next: JobView) => {
        setDetail(next);
        setFailure(undefined);
      };
      /** One lost with an older connection says nothing of the current one (#438). */
      const onFailure = (error: unknown) => {
        if (!isStale(error)) {
          setFailure(error);
        }
      };
      onCleanup(watchJob(api, { id: jobId, everyMs: every }, { onJob, onFailure }));
    }),
  );
  return { detail, failure };
}

/** The queues, the default first, read again whenever one changes or the engine asks for a fresh read, and after a failed read on the detail pane's backoff; `null` until the first read. */
export function createQueues(api: EngineApi, transport: EngineTransport, report: LoadReport) {
  const [queues, setQueues] = createSignal<readonly QueueView[] | null>(null);
  const order = new ReadOrder();
  let nextRetry = createBackoff();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let isStopped = false;
  const load = () => {
    clearTimeout(timer);
    const mine = order.begin();
    api.queueList().then(
      (result) => {
        if (!isStopped && order.answers(mine)) {
          clearTimeout(timer);
          nextRetry = createBackoff();
          setQueues(result.queues);
          report.recovered();
        }
      },
      (error: unknown) => {
        // One lost with an older connection: the reconnection's `events.resync` reads again (#438).
        if (!isStopped && order.fails(mine) && !isStale(error)) {
          report.failed(error);
          clearTimeout(timer);
          timer = setTimeout(load, nextRetry());
        }
      },
    );
  };
  const asksForRead = (notification: EngineNotification) => notification.method === "queue.changed" || notification.method === "events.resync";
  onCleanup(transport.listen((notification) => asksForRead(notification) && load()));
  onCleanup(() => {
    isStopped = true;
    clearTimeout(timer);
  });
  load();
  return queues;
}
