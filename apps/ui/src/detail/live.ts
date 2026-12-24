// Solid's side of the pane's data: the selected job's live detail, and
// the queues.

import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import type { LoadReport } from "../engine/loadFailures";
import { ReadOrder } from "../engine/readOrder";
import type { EngineApi, JobView, QueueView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { viewState } from "../jobs/format";
import { watchJob } from "./poll";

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
      onCleanup(watchJob(api, { id: jobId, everyMs: every }, { onJob, onFailure: setFailure }));
    }),
  );
  return { detail, failure };
}

/** The queues, the default first, read again whenever one changes; `null` until the first read. */
export function createQueues(api: EngineApi, transport: EngineTransport, report: LoadReport) {
  const [queues, setQueues] = createSignal<readonly QueueView[] | null>(null);
  const order = new ReadOrder();
  const load = () => {
    const mine = order.begin();
    api.queueList().then(
      (result) => {
        if (order.answers(mine)) {
          setQueues(result.queues);
          report.recovered();
        }
      },
      (error: unknown) => order.fails(mine) && report.failed(error),
    );
  };
  onCleanup(transport.listen((notification) => notification.method === "queue.changed" && load()));
  load();
  return queues;
}
