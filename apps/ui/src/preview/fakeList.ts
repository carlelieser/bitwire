// The fake engine's `job.list` pages: the jobs its query and filters keep,
// in its order, from its cursor on, with their total on the first page of
// a list without ids; with `fields: "ids"`, their ids alone.

import type { JobListParams, JobView, ListResult } from "../engine/rpc.gen";
import { isListed, queryWords } from "./fakeSearch";
import { afterCursor, cursorOf, sortJobs } from "./fakeSort";

const PAGE = 1000;

/** Whether two lists hold the same job objects in the same places; a changed job is a new object. */
function isSameJobs(left: readonly JobView[], right: readonly JobView[]): boolean {
  return left.length === right.length && left.every((entry, index) => entry === right[index]);
}

/**
 * Pages of one list sorted once: the last list asked for is kept while the
 * same jobs are asked for the same way, so paging through a long list does
 * not filter and sort every job again for each page.
 */
class ListMemo {
  private last: { jobs: readonly JobView[]; key: string; sorted: JobView[] } | undefined;
  private index: { jobs: readonly JobView[]; byId: Map<string, JobView> } | undefined;

  page(all: readonly JobView[], params: JobListParams): ListResult {
    const matching = params.ids === undefined ? this.sorted(all, params) : this.named(all, params);
    const rest = params.cursor === undefined ? matching : afterCursor(matching, params.cursor, params.sort);
    const page = rest.slice(0, params.limit ?? PAGE);
    const last = page.at(-1);
    const hasTotal = params.cursor === undefined && params.ids === undefined;
    const total = hasTotal ? { total: matching.length } : {};
    const next = last !== undefined && page.length < rest.length ? { nextCursor: cursorOf(last, params.sort) } : {};
    const shown = params.fields === "ids" ? { jobs: [], ids: page.map((entry) => entry.id) } : { jobs: page };
    return { ...shown, ...next, ...total };
  }

  private sorted(all: readonly JobView[], params: JobListParams): JobView[] {
    const key = JSON.stringify({ ...params, cursor: undefined, limit: undefined, fields: undefined });
    if (this.last?.key === key && isSameJobs(this.last.jobs, all)) {
      return this.last.sorted;
    }
    const wanted = queryWords(params);
    const sorted = sortJobs(all.filter((entry) => isListed(entry, params, wanted)), params.sort);
    this.last = { jobs: all, key, sorted };
    return sorted;
  }

  /** The named jobs that match, in the order; only they are looked up and tested. */
  private named(all: readonly JobView[], params: JobListParams): JobView[] {
    if (this.index === undefined || !isSameJobs(this.index.jobs, all)) {
      this.index = { jobs: all, byId: new Map(all.map((entry) => [entry.id, entry])) };
    }
    const byId = this.index.byId;
    const wanted = queryWords(params);
    const found = [...new Set(params.ids)].flatMap((id) => byId.get(id) ?? []);
    return sortJobs(found.filter((entry) => isListed(entry, params, wanted)), params.sort);
  }
}

/** Kept across engines: it gives back a sorted list only for the very same job objects, so no engine sees another's. */
const SHARED = new ListMemo();

export function listPage(all: readonly JobView[], params: JobListParams): ListResult {
  return SHARED.page(all, params);
}
