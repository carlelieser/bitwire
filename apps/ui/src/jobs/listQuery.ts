// What the job list asks `job.list` for (FEATURES §5 "Job list"): the
// sidebar's view narrowed by the filters and the search, in the order the
// person chose. The engine sorts by what it stores; a sort by a live value
// orders the rows already read and leaves the reading order as it was.

import type { JobListParams, ListSort, SortField } from "../engine/rpc.gen";
import type { View } from "../sidebar/views";
import { engineStates, type FilterParams } from "./filters";
import { LIVE_KEYS, type Sort, type SortKey } from "./tableOrder";

/** What every page of the list is read with. */
export type ListParams = Omit<JobListParams, "cursor" | "limit" | "fields" | "ids"> & { sort: ListSort };

export interface ListQuery {
  /** `null` when the view and the filters cannot both hold, such as a queue filter in another queue's view: nothing is listed and nothing read. */
  params: ListParams | null;
  /** A sort by Progress, Speed, ETA, or Connections, which only the window can apply, to the rows it has read. */
  live: Sort | null;
}

export interface QueryInput {
  view: View;
  filters: FilterParams;
  /** The search, trimmed; empty for none. */
  query: string;
  /** The column sort the person chose; `null` for the view's default order. */
  sort: Sort | null;
}

const STORED: Readonly<Partial<Record<SortKey, SortField>>> = { added: "added", name: "name", size: "size", state: "state", checksum: "checksum" };

/** Queue position in a queue view, newest first in every other (FEATURES §5 "Sorting and order"). */
export function defaultSort(view: View): ListSort {
  return view.kind === "queue" ? { by: "position", direction: "ascending" } : { by: "added", direction: "descending" };
}

function viewParams(view: View): FilterParams {
  switch (view.kind) {
    case "all":
      return {};
    case "state":
      return { states: engineStates([view.state]) };
    case "queue":
      return { queue: view.id };
    case "category":
      return { category: view.id };
  }
}

/** The view's condition and the filters' together; `null` when one names another queue or category than the view. */
function narrowed(view: View, filters: FilterParams): FilterParams | null {
  const own = viewParams(view);
  const isOtherQueue = own.queue !== undefined && filters.queue !== undefined && own.queue !== filters.queue;
  const isOtherCategory = own.category !== undefined && filters.category !== undefined && own.category !== filters.category;
  if (isOtherQueue || isOtherCategory) {
    return null;
  }
  return { ...filters, ...own };
}

function storedSort(sort: Sort | null, view: View): ListSort | undefined {
  if (sort === null) {
    return defaultSort(view);
  }
  const by = STORED[sort.key];
  return by === undefined ? undefined : { by, direction: sort.direction };
}

/**
 * The query for `input`. A live sort keeps the order `previous` was read in,
 * so rows read later come as they did; with nothing before, that is the
 * view's default order.
 */
export function listQuery(previous: ListQuery | null, input: QueryInput): ListQuery {
  const filters = narrowed(input.view, input.filters);
  const isLive = input.sort !== null && LIVE_KEYS.has(input.sort.key);
  const sort = storedSort(input.sort, input.view) ?? previous?.params?.sort ?? defaultSort(input.view);
  const search = input.query === "" ? {} : { query: input.query };
  return {
    params: filters === null ? null : { ...filters, ...search, sort },
    live: isLive ? input.sort : null,
  };
}

/** Whether two queries read the same pages, whatever their live sorts. */
export function isSameReading(left: ListQuery, right: ListQuery): boolean {
  return JSON.stringify(left.params) === JSON.stringify(right.params);
}
