// A change to the engine's jobs while the list window hears no events, for
// the model test of the window under events: one that a read again around
// the view after `events.resync` is to recover. That read takes the first
// page and the pages from the view's on afresh and keeps the ids between as
// read (FEATURES §5 "Reading the list"), so a change is made only when the
// job neither leaves nor lands between them; any other is undone.

import { FIRST_ROWS } from "../jobs/listRead";
import { engineIds, type ModelState, nameOf, WORDS } from "./listModel";
import type { ManualScheduler } from "./manualScheduler";

export interface EventModel extends ModelState {
  scheduler: ManualScheduler;
  hearing: { isDeaf: boolean };
  /** Counts the names made, so each is new. */
  added: number;
}

/** A name no job has, of a word and a rank the seed picks, so the engine never refuses it as taken; it counts in `added`. */
export function freshName(model: EventModel, ranks: number): string {
  model.added += 1;
  return nameOf(model.random.pick(WORDS), model.random.below(ranks)).replace(/\.iso$/, `.${model.added}.iso`);
}

/** Rows kept clear on each side of where the two read parts end, as a few lost changes shift every row below them. */
const MARGIN = 4;

type Region = "none" | "top" | "between" | "read";

function regionOf(order: readonly string[], id: string, first: number): Region {
  const at = order.indexOf(id);
  if (at < 0) {
    return "none";
  }
  if (at < FIRST_ROWS - MARGIN) {
    return "top";
  }
  return at >= first + MARGIN ? "read" : "between";
}

function isRecovered(before: Region, after: Region): boolean {
  const isFresh = (region: Region) => region === "none" || region === "read";
  return after === "top" || (isFresh(before) && isFresh(after));
}

/** Whether every change is recovered, as when the read again starts from the top. */
function isRebuilt(model: EventModel): boolean {
  return model.window.sort !== null || model.window.view.first < FIRST_ROWS;
}

/** Where the job stands in the engine's order for the window's query. */
async function regionNow(model: EventModel, id: string): Promise<Region> {
  return regionOf(await engineIds(model.list, model.window.params ?? {}), id, model.window.view.first);
}

async function lostRename(model: EventModel, id: string, ranks: number): Promise<void> {
  const engine = model.list.engine;
  const name = (await engine.jobList({ ids: [id], limit: 1 })).jobs[0]?.name ?? "";
  const before = await regionNow(model, id);
  await engine.jobUpdate({ id, name: freshName(model, ranks) });
  if (!isRebuilt(model) && !isRecovered(before, await regionNow(model, id))) {
    await engine.jobUpdate({ id, name });
  }
}

async function lostRemoval(model: EventModel, id: string): Promise<void> {
  if (isRebuilt(model) || isRecovered(await regionNow(model, id), "none")) {
    await model.list.engine.jobRemove({ ids: [id] });
  }
}

async function lostAdd(model: EventModel, ranks: number): Promise<void> {
  const input = `https://example.com/${freshName(model, ranks)}`;
  const made = (await model.list.engine.jobAdd({ inputs: [{ input }] })).jobs[0]?.id ?? "";
  if (!isRebuilt(model) && !isRecovered("none", await regionNow(model, made))) {
    await model.list.engine.jobRemove({ ids: [made] });
  }
}

/** One lost change, chosen by the seed: a rename, a removal, or a new job, each anywhere in the order. */
export async function lostChange(model: EventModel, ranks: number): Promise<void> {
  const kind = model.random.below(3);
  if (kind === 2) {
    return lostAdd(model, ranks);
  }
  const ids = await engineIds(model.list, {});
  const id = ids[model.random.below(ids.length)] as string;
  return kind === 0 ? lostRename(model, id, ranks) : lostRemoval(model, id);
}
