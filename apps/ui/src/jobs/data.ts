// What the jobs view reads: the table kept current from the engine, the
// queues, and the live counts shared with the sidebar.

import { createComputed, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import { createQueues } from "../detail/live";
import { EngineApi } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { categoryNames } from "../sidebar/categories";
import { createUserCategories } from "../sidebar/liveCategories";
import { countJobs, countOf, sameCounts } from "../sidebar/counts";
import type { SidebarState } from "../sidebar/state";
import { reasonOf } from "../engine/errors";
import { createRefresh } from "./hooks";
import { createHistory } from "./history";
import { JobSync } from "./sync";
import { type Change, JobTable } from "./table";

export type AppliedListener = (notification: EngineNotification, change: Change) => void;

export function createJobsData(transport: EngineTransport, sidebar: SidebarState) {
  const api = new EngineApi(transport);
  const table = new JobTable();
  const refresh = createRefresh();
  const [failure, setFailure] = createSignal<string | null>(null);
  const [isLoaded, setLoaded] = createSignal(false);
  const listeners = new Set<AppliedListener>();
  const sync = new JobSync(api, table, (change, notification) => {
    refresh.markDirty();
    if (notification !== null) {
      listeners.forEach((listener) => listener(notification, change));
    }
  });
  /** Hears each event after the table has applied it, with what it did; returns how to stop. */
  const onApplied = (listener: AppliedListener) => (listeners.add(listener), () => void listeners.delete(listener));
  onCleanup(() => sync.stop());
  sync.start(transport).then(
    () => setLoaded(true),
    (error: unknown) => setFailure(`Bitwire couldn't load your downloads: ${reasonOf(error)}`),
  );
  const queues = createQueues(api, transport, (error) => setFailure(`Bitwire couldn't load your queues: ${reasonOf(error)}`));
  const queueNames = createMemo(() => new Map((queues() ?? []).map((queue) => [queue.id, queue.name])));
  const userCategories = createUserCategories(api, transport, (error) => setFailure(`Bitwire couldn't load your categories: ${reasonOf(error)}`));
  const categoryLabels = createMemo(() => categoryNames(sidebar.categories()));
  const counts = createMemo(() => (isLoaded() ? (refresh.revision(), countJobs(table.jobs())) : null), null, {
    equals: (left, right) => left === right || (left !== null && right !== null && sameCounts(left, right)),
  });
  const viewCount = () => {
    const current = counts();
    return current === null ? undefined : countOf(current, sidebar.view());
  };
  const hasHadJobs = createHistory(api, () => (counts()?.all ?? 0) > 0, (error) => setFailure(`Bitwire couldn't load your download history: ${reasonOf(error)}`));
  const pausedIds = () => [...table.jobs()].filter((job) => job.state === "paused").map((job) => job.id);
  createEffect(() => sidebar.setQueues(queues()));
  createEffect(() => sidebar.setUserCategories(userCategories()));
  createEffect(() => sidebar.setCounts(counts()));
  createComputed(
    on(sidebar.view, (view) => {
      table.setView(view);
      refresh.now();
    }),
  );
  return { api, table, refresh, onApplied, failure, queueNames, categories: sidebar.categories, categoryLabels, isCategoriesLoaded: () => userCategories() !== null, counts, viewCount, pausedIds, hasHadJobs };
}

export type JobsData = ReturnType<typeof createJobsData>;
