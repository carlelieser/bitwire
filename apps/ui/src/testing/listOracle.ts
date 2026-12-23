// What the model tests hold the job list's window to after every step
// (FEATURES §5 "Reading the list", "Sorting and order"): once nothing is
// left to read, the order read is the engine's for the model's own record
// of the query, every row in view is read and shows its job as the engine
// has it, as does every row held, the count is the engine's, and the rows
// marked as no longer matching are selected jobs that still exist and that
// the list does not match; and each row's live values are those of its
// job's last progress the window heard, or none. While reads are under way,
// no job shows twice, no row of a list older than the one shown shows (the
// engine's answers, as the gate saw them, say which list each row is of),
// and a new search text shows nothing until its first page.

import { expect } from "vitest";

import { expectLiveOrder } from "./listLiveModel";
import { liveOf, type ModelState } from "./listModel";
import { paramsOf } from "./listRecord";
import { shown, type Truth, truthOf } from "./listTruth";

/**
 * Under a stored sort, the ids read are the start of the engine's order,
 * besides selected jobs that sort past the rows read: FEATURES keeps each
 * where it was until its page comes. Each such job is found where the order
 * read first parts from the engine's.
 */
function expectStoredOrder(model: ModelState, listed: readonly string[], truth: Truth): void {
  const awaited = new Set<string>();
  let placed = [...listed];
  for (let at = mismatchOf(placed, truth); at >= 0 && model.selected.has(placed[at] as string); at = mismatchOf(placed, truth)) {
    awaited.add(placed[at] as string);
    placed = placed.filter((id) => !awaited.has(id));
  }
  expect(placed, "the order read is the start of the engine's").toEqual(truth.ids.slice(0, placed.length));
  const early = [...awaited].filter((id) => (truth.index.get(id) ?? Number.POSITIVE_INFINITY) < placed.length);
  expect(early, "a selected job waits where it was only while it sorts past the rows read").toEqual([]);
}

/** The first index where `placed` parts from the engine's order; -1 for none. */
function mismatchOf(placed: readonly string[], truth: Truth): number {
  return placed.findIndex((id, at) => truth.ids[at] !== id);
}

/** Rows marked as no longer matching are selected jobs that still exist and that the list does not match; with `isEveryOneShown`, every such job. */
function expectOutside(model: ModelState, outside: readonly string[], truth: Truth): void {
  const wrong = outside.filter((id) => !model.selected.has(id) || !truth.jobs.has(id) || truth.index.has(id));
  expect(wrong, "only selected jobs that exist and no longer match are marked").toEqual([]);
  if (model.isEveryOutsideShown) {
    const expected = [...model.selected].filter((id) => truth.jobs.has(id) && !truth.index.has(id));
    expect(new Set(outside), "every selected job that no longer matches is shown, marked").toEqual(new Set(expected));
  }
}

/** Every row in view is read, as many as the list has there, and each shows its job as the engine has it; so does every other row held. */
function expectRows(model: ModelState, truth: Truth, outside: number): void {
  const { window } = model;
  const ids = window.ids();
  const { first, last } = window.view;
  const extent = truth.ids.length + outside;
  const inView = ids.slice(first, last + 1);
  expect(inView.length, "every row in view is read").toBe(Math.max(0, Math.min(last, extent - 1) - first + 1));
  expect(inView.filter((id) => window.row(id) === undefined), "every row in view has its row").toEqual([]);
  const held = ids.filter((id) => window.row(id) !== undefined);
  const rows = held.map((id) => shown((window.row(id) as NonNullable<ReturnType<typeof window.row>>).job));
  const jobs = held.map((id) => (truth.jobs.has(id) ? shown(truth.jobs.get(id) as never) : { id, gone: true }));
  expect(rows, "every row held shows its job as the engine has it").toEqual(jobs);
  expectLive(model, held, truth);
}

/** Every row held shows the live values of the last progress the window heard of its job, or none: a job not downloading shows none. */
function expectLive(model: ModelState, held: readonly string[], truth: Truth): void {
  const { window } = model;
  const wrong = held.filter((id) => {
    const row = window.row(id) as NonNullable<ReturnType<typeof window.row>>;
    const job = truth.jobs.get(id);
    const expected = job === undefined ? { speed: 0, connections: 0 } : liveOf(model, job);
    const isNone = row.speed === 0 && row.connections === 0;
    return !isNone && (row.speed !== expected.speed || row.connections !== expected.connections);
  });
  expect(wrong, "every row held shows the live values heard of its job, and none once it stops downloading").toEqual([]);
}

/** Once nothing is left to read: the window against the engine for the model's record of the query. */
export async function expectIdle(model: ModelState): Promise<void> {
  const { window } = model;
  const params = paramsOf(model.record);
  const truth = await truthOf(model.list.engine, params);
  const ids = window.ids();
  expect(new Set(ids).size, "no job shows twice").toBe(ids.length);
  const outside = ids.filter((id) => window.rows.isOutside(id));
  if (window.phase === "refused" && window.isAwaitingPage) {
    /** A read from the top was refused before it passed the view: the list shown, marks and all, is still the one before it, lost changes included. */
    expect(outside.filter((id) => !model.selected.has(id)), "only selected jobs are marked").toEqual([]);
  } else {
    expectOutside(model, outside, truth);
  }
  if (window.phase === "refused") {
    expect(model.refusals.isArmed || model.refusals.isStuck, "a read refused only when the engine was made to refuse it").toBe(true);
    model.refusals.isStuck = true;
    return;
  }
  model.refusals.isStuck = false;
  if (model.reads.takeFromTop() && model.live !== null) {
    model.live = { sort: model.live.sort, order: null };
  }
  expect(window.phase).toBe("ready");
  const listed = ids.filter((id) => !window.rows.isOutside(id));
  if (model.live === null) {
    expectStoredOrder(model, listed, truth);
  } else {
    expectLiveOrder(listed, model.live.order ?? [], truth, new Set([...model.shifted, ...model.selected]));
    /** A marked row keeps its place, and keeps it when its job matches again. */
    model.live.order = [...ids];
  }
  expect(window.total, "the count is the engine's").toBe(truth.ids.length);
  expectRows(model, truth, outside.length);
}

/** While reads are under way. */
export function expectInFlight(model: ModelState): void {
  const { window } = model;
  const ids = window.ids();
  expect(new Set(ids).size, "no job shows twice, even while reads are under way").toBe(ids.length);
  expect(ids.filter((id) => window.row(id) !== undefined && window.row(id)?.job.id !== id)).toEqual([]);
  if (model.isSearchPending && window.total === undefined) {
    expect(ids, "a new search text shows nothing until its first page").toEqual([]);
  }
  const older = ids.filter((id) => !window.rows.isOutside(id) && !model.reads.isOfShown(id));
  expect(older, "no row of a list older than the one shown shows").toEqual([]);
}
