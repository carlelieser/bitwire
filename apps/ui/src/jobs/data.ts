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
import { endSentence, reasonOf } from "../engine/errors";
import { createRefresh } from "./hooks";
import { createHistory } from "./history";
import { JobSync } from "./sync";
import { type Change, JobTable } from "./table";

export type AppliedListener = (notification: EngineNotification, change: Change) => void;

export function createJobsData(transport: EngineTransport, sidebar: SidebarState, link: CountsLink) {
  const api = new EngineApi(transport);
  const table = new JobTable();
  const refresh = createRefresh();
  const [failure, setFailure] = createSignal<string | null>(null);
  const [loadFailure, setLoadFailure] = createSignal<string | null>(null);
  const [countsFailure, setCountsFailure] = createSignal<string | null>(null);
  const [isLoaded, setLoaded] = createSignal(false);
  const listeners = new Set<AppliedListener>();
  const sync = new JobSync(api, table, {
    changed: (change, notification) => {
      refresh.markDirty();
      if (notification !== null) {
        listeners.forEach((listener) => listener(notification, change));
      }
    },
    failed: (error) => setLoadFailure(error === null ? null : `Bitwire couldn't load your downloads: ${reasonOf(error)}`),
  });
  /** Hears each event after the table has applied it, with what it did; returns how to stop. */
  const onApplied = (listener: AppliedListener) => (listeners.add(listener), () => void listeners.delete(listener));
  onCleanup(() => sync.stop());
  void sync.start(transport).then(() => setLoaded(true));
  const queues = createQueues(api, transport, (error) => setFailure(`Bitwire couldn't load your queues: ${reasonOf(error)}`));
  const queueNames = createMemo(() => new Map((queues() ?? []).map((queue) => [queue.id, queue.name])));
  const liveCategories = createLiveCategories(api, transport, (error) => setFailure(`Bitwire couldn't load your categories: ${reasonOf(error)}`));
  const categoryLabels = createMemo(() => categoryNames(liveCategories().items));
  const counts = createLiveCounts(api, transport, link, {
    failed: (error) => setCountsFailure(`Bitwire couldn't load your download counts: ${endSentence(reasonOf(error))}`),
    recovered: () => setCountsFailure(null),
  });
  const viewCount = () => {
    const current = counts();
    return current === null ? undefined : countOf(current, sidebar.view());
  };
  const hasHadJobs = createHistory(api, () => (counts()?.all ?? 0) > 0, (error) => setFailure(`Bitwire couldn't load your download history: ${reasonOf(error)}`));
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
  return { api, table, refresh, isLoaded, onApplied, failure: () => loadFailure() ?? failure() ?? countsFailure(), queueNames, liveCategories, categories: () => liveCategories().items, categoryLabels, isCategoriesLoaded: () => liveCategories().isLoaded, counts, viewCount, hasHadJobs };
}

export type JobsData = ReturnType<typeof createJobsData>;
