// What the model tests of the job list's window share: the jobs, the
// queries they choose among, where they scroll, the engine's own order to
// hold the window against, and the check made once nothing moves.

import { expect } from "vitest";

import type { JobListParams, JobView } from "../engine/rpc.gen";
import type { FilterParams } from "../jobs/filters";
import { listQuery, type ListQuery, type QueryInput } from "../jobs/listQuery";
import { FIRST_ROWS, PAGE } from "../jobs/listRead";
import type { ListWindow } from "../jobs/listWindow";
import type { Sort } from "../jobs/tableOrder";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import type { GatedList } from "./gatedList";
import type { Seeded } from "./seeded";

export const WORDS = ["alpha", "beta", "gamma"];
const STATES = ["active", "queued", "paused", "complete"] as const;

/** A name of `word` that sorts by `rank`. */
export const nameOf = (word: string, rank: number) => `${word}-${String(rank).padStart(5, "0")}.iso`;

/** Names, sizes, states, and progress spread through the list, so every sort and filter orders it differently. */
export function modelJobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => {
    const spread = (index * 7_919) % count;
    const fields = { name: nameOf(WORDS[index % 3] as string, spread), createdAt: index + 1, state: STATES[index % 4], totalBytes: 1_000 + (spread % 50) * 1_000, completedBytes: (index * 31) % 1_000 };
    return job(`j${index + 1}`, fields);
  });
}

export const STORED: readonly (Sort | null)[] = [null, { key: "name", direction: "ascending" }, { key: "name", direction: "descending" }, { key: "size", direction: "descending" }, { key: "added", direction: "ascending" }, { key: "state", direction: "ascending" }];
export const LIVE: readonly Sort[] = [{ key: "progress", direction: "descending" }, { key: "progress", direction: "ascending" }];
export const FILTERS: readonly FilterParams[] = [{}, { minSize: 20_000 }, { maxSize: 30_000 }];
export const SEARCHES = ["", "alpha", "beta"];

/** What a model test holds: the window, the gated engine, the seed's choices, and the query in force. */
export interface ModelState {
  window: ListWindow;
  list: GatedList;
  drain: () => Promise<void>;
  random: Seeded;
  input: QueryInput;
  query: ListQuery | null;
}

export const FIRST_INPUT: QueryInput = { view: ALL, filters: {}, query: "", sort: null };

export function setInput(model: ModelState, change: Partial<QueryInput>): void {
  model.input = { ...model.input, ...change };
  model.query = listQuery(model.query, model.input);
  model.window.setQuery(model.query);
}

/** Half the scrolls land where a page of ids began, so the rows held span its first id. */
export function scroll(model: ModelState): void {
  const extent = Math.max(model.window.total ?? 0, model.window.ids().length, 1);
  const pages = Math.max(1, Math.ceil((extent - FIRST_ROWS) / PAGE));
  const edge = FIRST_ROWS + model.random.below(pages) * PAGE - 40 + model.random.below(80);
  const first = Math.max(0, model.random.next() < 0.5 ? edge : model.random.below(extent));
  model.window.show(first, first + 20);
}

/** Every id the engine lists for `params`, page by page. */
export async function engineIds(list: GatedList, params: JobListParams): Promise<string[]> {
  const ids: string[] = [];
  let cursor: string | undefined;
  do {
    const page = await list.engine.jobList({ ...params, fields: "ids", limit: PAGE, ...(cursor === undefined ? {} : { cursor }) });
    ids.push(...(page.ids ?? []));
    cursor = page.nextCursor;
  } while (cursor !== undefined);
  return ids;
}

/** More reaches than any sequence needs; past them the order is not being read. */
const MOST_REACHES = 10;

/** Reads the order to its end: a read from the top ends a reach under way, as it ends a key's wait, so it reaches again. */
export async function readToEnd(model: ModelState): Promise<void> {
  for (let round = 0; !model.window.isComplete; round += 1) {
    if (round === MOST_REACHES) {
      throw new Error(`the order was still not read to its end after ${MOST_REACHES} reaches (phase ${model.window.phase})`);
    }
    model.window.reach(Number.MAX_SAFE_INTEGER);
    await model.drain();
  }
}

/**
 * The order read to its end against the engine's for the query: the same
 * ids in the same order (under a live sort, the same ids), every one once,
 * and as many as the count, besides the rows marked as no longer matching.
 */
export async function expectEngineOrder(model: ModelState): Promise<void> {
  const { window, list } = model;
  const expected = await engineIds(list, window.params ?? {});
  const ids = window.ids();
  const listed = ids.filter((id) => !window.rows.isOutside(id));
  const isLive = window.sort !== null;
  expect(isLive ? [...listed].sort() : listed).toEqual(isLive ? [...expected].sort() : expected);
  expect(new Set(ids).size).toBe(ids.length);
  expect(window.total).toBe(expected.length);
  expect(window.isComplete).toBe(true);
}
