// Changes the model tests make to the fake engine's jobs, each anywhere in
// the list or in view: renames, removals, new jobs, pauses and resumes,
// moves in the engine's order, and ticks of its downloads, which change
// live values and finish jobs. Each counts whether it moved a job into,
// out of, or across the view.

import { nameOf, WORDS, MODEL_JOBS } from "./listModelJobs";
import { type ModelState, noteChanged, type Operation } from "./listModel";
import { paramsOf } from "./listRecord";
import { truthOf } from "./listTruth";

/** A name no job has, of a word and a rank the seed picks. */
export function freshName(model: ModelState): string {
  model.added += 1;
  return nameOf(model.random.pick(WORDS), model.random.below(MODEL_JOBS)).replace(/\.iso$/, `.${model.added}.iso`);
}

/** A job the engine holds: one in view, or any. */
async function pickJob(model: ModelState): Promise<string | undefined> {
  const all = (await model.list.engine.jobList({ fields: "ids", limit: 1_000_000 })).ids ?? [];
  const known = new Set(all);
  const { first, last } = model.window.view;
  const inView = model.window
    .ids()
    .slice(first, last + 1)
    .filter((id) => known.has(id));
  if (inView.length > 0 && model.random.next() < 0.5) {
    return model.random.pick(inView);
  }
  return all.length === 0 ? undefined : model.random.pick(all);
}

/** Where `id` stands against the view: above it, in it, below it, or not listed. */
async function sideOf(model: ModelState, id: string): Promise<"above" | "in" | "below" | "none"> {
  const at = (await truthOf(model.list.engine, paramsOf(model.record))).index.get(id);
  const { first, last } = model.window.view;
  return at === undefined ? "none" : at < first ? "above" : at <= last ? "in" : "below";
}

/** Runs `change` on a job, counting a move into, out of, or across the view. */
async function onJob(model: ModelState, change: (id: string) => Promise<unknown>): Promise<void> {
  const id = await pickJob(model);
  if (id === undefined) {
    return;
  }
  const before = await sideOf(model, id);
  noteChanged(model, id);
  await change(id);
  const after = await sideOf(model, id);
  model.coverage.movesAcrossView += before !== "none" && after !== "none" && before !== after ? 1 : 0;
}

const rename: Operation = (model) => onJob(model, (id) => model.list.engine.jobUpdate({ id, name: freshName(model) }));
/** A rename to the first or last place by name, keeping the word a search finds: a name sort moves the job across the view. */
const renameToEnd: Operation = (model) => onJob(model, (id) => model.list.engine.jobUpdate({ id, name: `${model.random.pick(["0", "~"])}${freshName(model)}` }));
const remove: Operation = (model) => onJob(model, (id) => model.list.engine.jobRemove({ ids: [id] }));
const add: Operation = async (model) => {
  const ids = async () => new Set((await model.list.engine.jobList({ fields: "ids", limit: 1_000_000 })).ids ?? []);
  const before = await ids();
  await model.list.engine.jobAdd({ inputs: [{ input: `https://example.com/${freshName(model)}` }] });
  (await ids()).forEach((id) => (before.has(id) ? undefined : noteChanged(model, id)));
};
const pauseOrResume: Operation = (model) => onJob(model, (id) => (model.random.next() < 0.5 ? model.list.engine.jobPause({ ids: [id] }) : model.list.engine.jobResume({ ids: [id] })));

/** Move to top, to bottom, or before another job: every job between takes a new place in the engine's order. */
const reorder: Operation = async (model) => {
  const before = await pickJob(model);
  const where = model.random.pick([{ to: "top" as const }, { to: "bottom" as const }, ...(before === undefined ? [] : [{ before }])]);
  model.coverage.reorders += 1;
  await onJob(model, (id) => model.list.engine.jobMove({ ids: [id], ...where }));
};

/** A change the order read in moves: a job to the other end of it, by its place, its name, or its state. */
const moveByOrder: Operation = (model) => {
  const engine = model.list.engine;
  const end = model.random.next() < 0.5;
  switch (model.record.reading.by) {
    case "position":
      return onJob(model, (id) => engine.jobMove({ ids: [id], to: end ? "top" : "bottom" }));
    case "state":
      return onJob(model, (id) => (end ? engine.jobPause({ ids: [id] }) : engine.jobResume({ ids: [id] })));
    default:
      return onJob(model, (id) => engine.jobUpdate({ id, name: `${end ? "0" : "~"}${freshName(model)}` }));
  }
};

/** Moves the job toward the end of the order the list is read in, where it can, so a selected one waits for its page. */
export async function sendPast(model: ModelState, id: string): Promise<void> {
  const engine = model.list.engine;
  const { by, direction } = model.record.reading;
  const isAscending = direction === "ascending";
  noteChanged(model, id);
  if (by === "position") {
    await engine.jobMove({ ids: [id], to: isAscending ? "bottom" : "top" });
  } else if (by === "name") {
    await engine.jobUpdate({ id, name: `${isAscending ? "~" : "0"}${freshName(model)}` });
  }
}

/** A second of the engine's downloads: progress, speeds, and finished jobs; it moves the jobs it finishes, and those whose size it makes known, in a sort by state or size. */
export const tick: Operation = async (model) => {
  const states = async () => new Map((await model.list.engine.jobList({ limit: 1_000_000 })).jobs.map((job) => [job.id, `${job.state} ${job.totalBytes}`]));
  const before = await states();
  model.now += 1;
  model.list.engine.tick(model.now);
  model.coverage.ticks += 1;
  (await states()).forEach((state, id) => (before.get(id) === state ? undefined : noteChanged(model, id)));
};

/** Every kind of change, the common ones more often. */
export const CHANGES: readonly Operation[] = [rename, renameToEnd, moveByOrder, moveByOrder, remove, add, pauseOrResume, reorder, tick, tick];
