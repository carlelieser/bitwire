// What the jobs view reads: the table kept current from the engine, the
// queues, and the live counts shared with the sidebar.

import { createComputed, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import { createQueues } from "../detail/live";
import { EngineApi } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { categoryNames } from "../categories/list";
import { createLiveCategories } from "../categories/live";
import { countOf } from "../sidebar/counts";
import { type CountsLink, createLiveCounts } from "../sidebar/liveCounts";
import type { SidebarState } from "../sidebar/state";
import { createLoadFailures } from "../engine/loadFailures";
import { createRefresh } from "./hooks";
import { createHistory } from "./history";
import { JobSync } from "./sync";
import { type Change, JobTable } from "./table";

export type AppliedListener = (notification: EngineNotification, change: Change) => void;

export function createJobsData(transport: EngineTransport, sidebar: SidebarState, link: CountsLink) {
  const api = new EngineApi(transport);
  const table = new JobTable();
  const refresh = createRefresh();
  const failures = createLoadFailures();
  const downloads = failures.report("downloads");
  const [isLoaded, setLoaded] = createSignal(false);
  const listeners = new Set<AppliedListener>();
  const sync = new JobSync(api, table, {
    changed: (change, notification) => {
      refresh.markDirty();
      if (notification !== null) {
        listeners.forEach((listener) => listener(notification, change));
      }
    },
    failed: (error) => (error === null ? downloads.recovered() : downloads.failed(error)),
  });
  /** Hears each event after the table has applied it, with what it did; returns how to stop. */
  const onApplied = (listener: AppliedListener) => (listeners.add(listener), () => void listeners.delete(listener));
  onCleanup(() => sync.stop());
  void sync.start(transport).then(() => setLoaded(true));
  const queues = createQueues(api, transport, failures.report("queues").failed);
  const queueNames = createMemo(() => new Map((queues() ?? []).map((queue) => [queue.id, queue.name])));
  const liveCategories = createLiveCategories(api, transport, failures.report("categories").failed);
  const categoryLabels = createMemo(() => categoryNames(liveCategories().items));
  const counts = createLiveCounts(api, transport, link, failures.report("counts"));
  const viewCount = () => {
    const current = counts();
    return current === null ? undefined : countOf(current, sidebar.view());
  };
  const hasHadJobs = createHistory(api, () => (counts()?.all ?? 0) > 0, failures.report("history").failed);
  createEffect(() => sidebar.setQueues(queues()));
  createEffect(() => {
    const live = liveCategories();
    if (live.isLoaded) {
      sidebar.setCategories(live);
    }
  });
  createEffect(() => sidebar.setCounts(counts()));
  createComputed(
    on(sidebar.view, (view) => {
      table.setView(view);
      refresh.now();
    }),
  );
  return { api, table, refresh, isLoaded, onApplied, failure: failures.message, queueNames, liveCategories, categories: () => liveCategories().items, categoryLabels, isCategoriesLoaded: () => liveCategories().isLoaded, counts, viewCount, hasHadJobs };
}

export type JobsData = ReturnType<typeof createJobsData>;
