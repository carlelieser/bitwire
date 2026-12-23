// The job list's reads of `job.list` (ARCHITECTURE §9.2): the start of the
// order with its rows, the rest a page of ids at a time, the rows of named
// jobs, and what a refusal means.

import { engineData } from "../engine/errors";
import type { EngineApi, JobView, QueryLimit } from "../engine/rpc.gen";
import type { ListParams } from "./listQuery";
import { LIST_SIZES, type ListSizes } from "./listSizes";
import { queryLimitOf } from "./searchQuery";

/** The most ids one call pages or names (`job.list` `limit` and `ids`). */
export const PAGE = LIST_SIZES.page;

/** What the list reads through: `job.list` alone. */
export type ListApi = Pick<EngineApi, "jobList">;

/** What the list reads through, and how much at a time. */
export interface ListSource {
  api: ListApi;
  sizes: ListSizes;
}

/** The engine went away while a run of reads was under way; nothing more was asked of it. */
export class EngineAway extends Error {
  constructor() {
    super("The engine went away.");
  }
}

/** The api, refusing each read once `isAway` says the engine is gone, so a run of reads under way stops at the next one. */
export function whileHere(api: ListApi, isAway: () => boolean): ListApi {
  return { jobList: (params) => (isAway() ? Promise.reject(new EngineAway()) : api.jobList(params)) };
}

export interface IdsPage {
  ids: string[];
  /** Where the next page starts; absent on the last. */
  next: string | undefined;
  /** On the first page only. */
  total: number | undefined;
}

/** Why a read did not answer: a cursor the engine no longer takes, a query too long, a refusal, or a failure worth trying again. */
export type ReadFailure = { kind: "cursor" } | { kind: "query"; limit: QueryLimit } | { kind: "refused"; error: unknown } | { kind: "failed"; error: unknown };

/** Refusals that would come again for the same params, as against the engine being busy or away. */
const REFUSALS: ReadonlySet<string> = new Set(["invalid_params", "invalid_input", "not_found"]);

/** Rows the first read brings with the order's start: a screen and its margin, so the list shows after one answer. */
export const FIRST_ROWS = LIST_SIZES.firstRows;

export interface FirstPage extends IdsPage {
  jobs: JobView[];
}

/** The start of the order with its rows, and how many jobs match. */
export async function readFirst(source: ListSource, params: ListParams): Promise<FirstPage> {
  const page = await source.api.jobList({ ...params, limit: source.sizes.firstRows });
  return { ids: page.jobs.map((job) => job.id), jobs: page.jobs, next: page.nextCursor, total: page.total };
}

export async function readIds(source: ListSource, params: ListParams, cursor: string | undefined): Promise<IdsPage> {
  const page = await source.api.jobList({ ...params, fields: "ids", limit: source.sizes.page, ...(cursor === undefined ? {} : { cursor }) });
  return { ids: page.ids ?? [], next: page.nextCursor, total: page.total };
}

/** The first id after `cursor` in the list's order, where the next page of ids begins; `undefined` when none is left. */
export async function readNextId(api: ListApi, params: ListParams, cursor: string): Promise<string | undefined> {
  const page = await api.jobList({ ...params, fields: "ids", limit: 1, cursor });
  return page.ids?.[0];
}

/** How many jobs the params match now. */
export async function readTotal(api: ListApi, params: ListParams): Promise<number> {
  const page = await api.jobList({ ...params, fields: "ids", limit: 1 });
  return page.total ?? 0;
}

/** The named jobs that the params still match, in the list's order; a job that left is not among them. */
export async function readRows(source: ListSource, params: ListParams, ids: readonly string[]): Promise<JobView[]> {
  const rows: JobView[] = [];
  for (let start = 0; start < ids.length; start += source.sizes.page) {
    const named = ids.slice(start, start + source.sizes.page);
    const page = await source.api.jobList({ ...params, ids: named, limit: named.length });
    rows.push(...page.jobs);
  }
  return rows;
}

/** Which of the named jobs the params match now, in the list's order; at most a page of ids. */
export async function readOrder(api: ListApi, params: ListParams, ids: readonly string[]): Promise<string[]> {
  const page = await api.jobList({ ...params, ids: [...ids], fields: "ids", limit: ids.length });
  return page.ids ?? [];
}

export function failureOf(error: unknown): ReadFailure {
  const limit = queryLimitOf(error);
  if (limit !== undefined) {
    return { kind: "query", limit };
  }
  const data = engineData(error);
  if (data?.field === "cursor") {
    return { kind: "cursor" };
  }
  return data !== undefined && REFUSALS.has(data.kind) ? { kind: "refused", error } : { kind: "failed", error };
}
