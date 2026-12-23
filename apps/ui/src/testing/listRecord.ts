// The model's own record of the job list's query, and the `job.list` params
// it stands for by FEATURES §5 ("Sorting and order", "Filter"), worked out
// here rather than by the code under test, so the list the window must show
// does not come from the window's own idea of its query.

import type { JobListParams, ListSort, SortField } from "../engine/rpc.gen";
import type { FilterParams } from "../jobs/filters";
import type { Sort, SortKey } from "../jobs/tableOrder";
import type { View } from "../sidebar/views";
import { ALL } from "../sidebar/views";
import { CATEGORIES, QUEUES } from "./listModelJobs";

export interface QueryRecord {
  view: View;
  filters: FilterParams;
  search: string;
  /** The column sort the person chose; `null` for the view's default. */
  sort: Sort | null;
  /** The order the list is read in: under a live sort, the one before it. */
  reading: ListSort;
}

const STORED_KEYS: Readonly<Partial<Record<SortKey, SortField>>> = { added: "added", name: "name", size: "size", state: "state" };

export const FIRST_RECORD: QueryRecord = { view: ALL, filters: {}, search: "", sort: null, reading: { by: "added", direction: "descending" } };

export const VIEWS: readonly View[] = [ALL, ALL, { kind: "state", state: "paused" }, { kind: "state", state: "completed" }, { kind: "queue", id: QUEUES[0] as string }, { kind: "queue", id: QUEUES[1] as string }, { kind: "category", id: CATEGORIES[1] as string }];
export const STORED: readonly (Sort | null)[] = [null, { key: "name", direction: "ascending" }, { key: "name", direction: "descending" }, { key: "name", direction: "ascending" }, { key: "size", direction: "descending" }, { key: "size", direction: "ascending" }, { key: "added", direction: "ascending" }, { key: "state", direction: "ascending" }];
export const LIVE: readonly Sort[] = [
  { key: "progress", direction: "descending" },
  { key: "progress", direction: "ascending" },
  { key: "speed", direction: "descending" },
  { key: "eta", direction: "ascending" },
  { key: "connections", direction: "descending" },
];
export const FILTERS: readonly FilterParams[] = [{}, {}, { minSize: 20_000_000 }, { maxSize: 30_000_000 }, { states: ["paused"] }, { queue: QUEUES[0] as string }, { category: CATEGORIES[0] as string }];
export const SEARCHES = ["", "", "alpha", "beta", "gamma"];

/** Each view's own condition, as FEATURES' sidebar gives it. */
function viewCondition(view: View): FilterParams {
  switch (view.kind) {
    case "all":
      return {};
    case "state":
      return { states: view.state === "paused" ? ["paused"] : ["complete"] };
    case "queue":
      return { queue: view.id };
    case "category":
      return { category: view.id };
  }
}

/** Queue position in a queue view, newest first in any other. */
export function viewDefault(view: View): ListSort {
  return view.kind === "queue" ? { by: "position", direction: "ascending" } : { by: "added", direction: "descending" };
}

export function isLive(sort: Sort | null): boolean {
  return sort !== null && STORED_KEYS[sort.key] === undefined;
}

/** The record after the person changes it: a live sort keeps the order the list was read in, or the view's default when nothing was listed. */
export function nextRecord(record: QueryRecord, change: Partial<Omit<QueryRecord, "reading">>): QueryRecord {
  const next = { ...record, ...change };
  const sort = next.sort;
  const by = sort === null ? undefined : STORED_KEYS[sort.key];
  const before = paramsOf(record) === null ? viewDefault(next.view) : record.reading;
  const reading = sort === null ? viewDefault(next.view) : by !== undefined ? { by, direction: sort.direction } : before;
  return { ...next, reading };
}

/** What `job.list` is asked for the record; `null` when its filters name another queue or category than its view, and nothing is listed. */
export function paramsOf(record: QueryRecord): JobListParams | null {
  const own = viewCondition(record.view);
  const isOtherQueue = own.queue !== undefined && record.filters.queue !== undefined && own.queue !== record.filters.queue;
  const isOtherCategory = own.category !== undefined && record.filters.category !== undefined && own.category !== record.filters.category;
  if (isOtherQueue || isOtherCategory) {
    return null;
  }
  const search = record.search === "" ? {} : { query: record.search };
  return { ...record.filters, ...own, ...search, sort: record.reading };
}
