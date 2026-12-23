// The order the model tests hold the job list's window to once nothing is
// left to read (FEATURES §5 "Sorting and order", "Reading the list"): under
// a stored sort the order read is the start of the engine's, but for
// selected jobs that wait where they were for their page; under a live sort
// no row moves from the order the sort left, by the model's own record of
// it. The record is taken again at the end of every step.

import { expect } from "vitest";

import { expectLiveOrder } from "./listLiveModel";
import type { ModelState } from "./listModel";
import type { Truth } from "./listTruth";

/** The first index where `placed` parts from the engine's order; -1 for none. */
function mismatchOf(placed: readonly string[], truth: Truth): number {
  return placed.findIndex((id, at) => truth.ids[at] !== id);
}

/**
 * Under a stored sort, the ids read are the start of the engine's order,
 * besides selected jobs that sort past the rows read: FEATURES keeps each
 * where it was until its page comes. Each such job is found where the order
 * read first parts from the engine's; returns them.
 */
function expectStoredOrder(model: ModelState, listed: readonly string[], truth: Truth): Set<string> {
  const awaited = new Set<string>();
  let placed = [...listed];
  for (let at = mismatchOf(placed, truth); at >= 0 && model.selected.has(placed[at] as string); at = mismatchOf(placed, truth)) {
    awaited.add(placed[at] as string);
    placed = placed.filter((id) => !awaited.has(id));
  }
  expect(placed, "the order read is the start of the engine's").toEqual(truth.ids.slice(0, placed.length));
  const early = [...awaited].filter((id) => (truth.index.get(id) ?? Number.POSITIVE_INFINITY) < placed.length);
  expect(early, "a selected job waits where it was only while it sorts past the rows read").toEqual([]);
  return awaited;
}

/**
 * A selected job waiting for its page stays where it was: against the jobs
 * listed at the last step's end that did not change since, and the others
 * waiting still, it keeps its place. A job whose page came, or that changed,
 * may have moved.
 */
function expectAwaitedInPlace(model: ModelState, listed: readonly string[], awaited: ReadonlySet<string>): void {
  const { last } = model;
  if (last === null || awaited.size === 0) {
    return;
  }
  const now = new Set(listed);
  const was = new Set(last.order);
  const isStill = (id: string) => awaited.has(id) || (!model.since.has(id) && !last.awaited.has(id));
  const keep = (id: string) => now.has(id) && was.has(id) && isStill(id);
  expect(listed.filter(keep), "a selected job waiting for its page stays where it was").toEqual(last.order.filter(keep));
}

/** The order listed, marked rows left out, against the engine's or the live sort's; then the record of it for the next step. */
export function expectListed(model: ModelState, ids: readonly string[], truth: Truth): void {
  const { window } = model;
  const isFromTop = model.reads.takeFromTop();
  model.shifted = isFromTop ? new Set(model.sinceTop) : model.shifted;
  if (isFromTop && model.live !== null) {
    model.live = { sort: model.live.sort, order: null, loose: new Set() };
  }
  const listed = ids.filter((id) => !window.rows.isOutside(id));
  let awaited: ReadonlySet<string> = new Set();
  if (model.live === null) {
    awaited = expectStoredOrder(model, listed, truth);
    expectAwaitedInPlace(model, isFromTop ? [] : listed, awaited);
  } else {
    const unplaced = new Set([...model.shifted, ...model.selected, ...model.live.loose]);
    expectLiveOrder(listed, truth, { before: model.live.order ?? [], unplaced, changed: model.since });
    /** A marked row keeps its place, and keeps it when its job matches again; every row of the order left was held to it above. */
    model.live.order = [...ids];
    ids.filter((id) => window.rows.isOutside(id) || unplaced.has(id)).forEach((id) => model.live?.loose.add(id));
  }
  model.last = { order: listed, awaited, matching: new Set(truth.ids) };
  model.coverage.awaitedSteps += awaited.size > 0 ? 1 : 0;
  model.since = new Set();
}
