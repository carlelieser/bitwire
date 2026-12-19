// Solid's side of the pane's data: the selected job's live detail, and
// queue names.

import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { viewState } from "../jobs/format";
import { watchJob } from "./poll";

function createVisibility(): Accessor<boolean> {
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

/** Queue names by id, read again whenever a queue changes. */
export function createQueueNames(api: EngineApi, transport: EngineTransport, onFailure: (error: unknown) => void) {
  const [names, setNames] = createSignal<ReadonlyMap<string, string>>(new Map());
  const load = () => {
    api.queueList().then((result) => setNames(new Map(result.queues.map((queue) => [queue.id, queue.name]))), onFailure);
  };
  onCleanup(transport.listen((notification) => notification.method === "queue.changed" && load()));
  load();
  return names;
}
