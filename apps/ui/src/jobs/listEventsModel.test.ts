// A model test of the list window kept current from events: the steps of
// listModel.test.ts, with the window hearing the fake engine's events, as
// ListEvents takes them. Jobs change heard, in view and out of it: renames,
// removals, new jobs, pauses and resumes, moves in the engine's order, and
// ticks that bring `job.progress`, a size becoming known among them. Events
// are lost, every loss followed by `events.resync`; runs of jobs larger than
// a check takes are touched at once; checks are let run while other reads
// wait; the engine goes away and comes back, and a new window opens at the
// row in view. After every step, once nothing is left to read and every
// pause and retry has run, the window is held to the engine with no
// exception (testing/listOracle.ts). After a new query, or the engine's
// return, every selected job that exists and no longer matches shows,
// marked, until a change or a failed read makes that unsure. Bulk actions
// on the selection send exactly the commands for the selected jobs, once
// the list has placed them, or nothing once it lets them go
// (testing/listBulk.ts).

import { afterAll, describe, expect, it } from "vitest";

import { bulkAction, expectGiven, noteLetGo, waited } from "../testing/listBulk";
import { addCoverage, expectCoverage, noCoverage } from "../testing/listCoverage";
import { CHANGES, sendPast, tick } from "../testing/listChanges";
import { COMMON, type ModelState, newModel, noteChanged, type Operation, REFUSALS, runStep, select, setInput, settle } from "../testing/listModel";
import { isLive, paramsOf } from "../testing/listRecord";
import { MODEL_JOBS, MODEL_SIZES, modelJobs, modelSizing, VIEW_ROWS } from "../testing/listModelJobs";
import { expectIdle } from "../testing/listOracle";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import type { EngineNotification } from "../engine/transport";
import type { JobProgress, JobView } from "../engine/rpc.gen";
import { viewState } from "./format";
import { seeded } from "../testing/seeded";
import { EVENT_PAUSE_MS, ListEvents } from "./listEvents";
import { ListWindow } from "./listWindow";

const SEEDS = Array.from({ length: 120 }, (_, index) => 5_000 + index * 11);
const STEPS = 50;
const NOW = 1_800_000_000;
/** Fewer touched jobs than the app's 500 read the list again, so the model's 240 jobs reach it. */
const MOST_CHECKED = 30;

/** Whether the window hears the engine's events now, and the events that keep the window current. */
const hearing = new WeakMap<ModelState, { isDeaf: boolean; events: ListEvents }>();
/** How many steps held every selected job that no longer matches to show, marked, with at least one marked. */
let exactOutside = 0;

/** A window on the model's engine, as the jobs page builds it; `model` gives the model it is for once there is one. */
function openWindow(list: GatedList, scheduler: ManualScheduler, model: () => ModelState): ListWindow {
  const onAnchor = (index: number) => queueMicrotask(() => model().window.show(index, index + VIEW_ROWS - 1));
  return new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor, onLetGo: () => noteLetGo(model()), sizes: MODEL_SIZES });
}

/** The events that keep the model's window current, as the jobs page builds them, and again on the engine's return. */
function connect(model: ModelState): void {
  const { list, scheduler } = model;
  const onAnchor = (index: number) => queueMicrotask(() => model.window.show(index, index + VIEW_ROWS - 1));
  const events = new ListEvents({ api: list.api, scheduler, window: model.window, onRows: () => undefined, onAnchor, mostChecked: MOST_CHECKED });
  const ears = hearing.get(model);
  hearing.set(model, { isDeaf: ears?.isDeaf ?? false, events });
}

/** After a new query or the engine's return, unless a read is to fail before its selected jobs are placed. */
function placesSelected(model: ModelState): void {
  model.isEveryOutsideShown = paramsOf(model.record) !== null && model.list.failures.length === 0;
}

/** Anything that may leave a selected job unmarked: a change of a job, or a read made to fail. */
function unsure(op: Operation): Operation {
  return (model) => ((model.isEveryOutsideShown = false), op(model));
}

/** The engine goes away and comes back: changes meanwhile go unheard; a new window, opened at the row in view, reads the list again and keeps the selection. */
const awayAndBack: Operation = async (model) => {
  const ears = hearing.get(model) as { isDeaf: boolean; events: ListEvents };
  model.window.pause();
  ears.events.pause();
  ears.isDeaf = true;
  await heardChanges(model);
  ears.isDeaf = false;
  const { first } = model.window.view;
  const id = model.window.ids()[first];
  const { last } = model.window.view;
  model.window = openWindow(model.list, model.scheduler, () => model);
  connect(model);
  model.window.pin(new Set(model.selected));
  model.live = model.live === null || !isLive(model.record.sort) ? null : { sort: model.live.sort, order: null, loose: new Set() };
  model.shifted = new Set();
  model.last = null;
  if (model.query !== null) {
    (id === undefined ? model.window.setQuery(model.query) : model.window.openAt(model.query, id));
  }
  model.window.show(first, last);
  placesSelected(model);
  model.coverage.resyncs += 1;
};

/**
 * Changes the window hears of. Answers already worked out are taken first,
 * as the engine's one connection brings an answer before the events of
 * changes made after it was sent.
 */
const heardChanges: Operation = async (model) => {
  for (let count = 1 + model.random.below(3); count > 0; count -= 1) {
    await drained(model.list, model.scheduler);
    await model.random.pick(CHANGES)(model);
  }
};

/** Changes made while events are lost, then `events.resync`. */
const lostChanges: Operation = async (model) => {
  const ears = hearing.get(model) as { isDeaf: boolean };
  ears.isDeaf = true;
  await heardChanges(model);
  ears.isDeaf = false;
  model.coverage.resyncsMarked += model.window.ids().some((id) => model.window.rows.isOutside(id)) ? 1 : 0;
  model.list.engine.bus.emit("events.resync", {});
  model.coverage.resyncs += 1;
};

/** The model's own record of the live values the window heard: each job's last progress, none once it stops downloading. */
function hear(model: ModelState, notification: EngineNotification): void {
  if (notification.method === "job.progress") {
    (notification.params as { jobs: JobProgress[] }).jobs.forEach((each) => model.heard.set(each.id, { speed: each.bytesPerSecond, connections: each.connections }));
  }
  const job = (notification.params as { job?: JobView }).job;
  if (notification.method === "job.state" && job !== undefined && viewState(job.state) !== "downloading") {
    model.heard.delete(job.id);
  }
}

/** More jobs paused or resumed at once than a check takes. */
const manyTouched: Operation = async (model) => {
  await drained(model.list, model.scheduler);
  const all = (await model.list.engine.jobList({ fields: "ids", limit: MODEL_JOBS * 2 })).ids ?? [];
  const start = model.random.below(Math.max(1, all.length - MOST_CHECKED));
  const run = all.slice(start, start + MOST_CHECKED + 10);
  run.forEach((id) => noteChanged(model, id));
  await (model.random.next() < 0.5 ? model.list.engine.jobPause({ ids: run }) : model.list.engine.jobResume({ ids: run }));
};

/** Rows in view, unmarked, of jobs the engine still has, a few of them. */
async function pickInView(model: ModelState): Promise<string[]> {
  await drained(model.list, model.scheduler);
  const known = new Set((await model.list.engine.jobList({ fields: "ids", limit: 1_000_000 })).ids ?? []);
  const { first, last } = model.window.view;
  return model.window
    .ids()
    .slice(first, last + 1)
    .filter((id) => known.has(id) && !model.window.rows.isOutside(id) && model.random.next() < 0.3);
}

/** A few rows in view selected, then moved toward the end of the order read, by name unless the list is read by name or place, where the list may not have read: they wait for their page. */
const waitSelected: Operation = async (model) => {
  if (model.record.reading.by !== "name" && model.record.reading.by !== "position") {
    setInput(model, { sort: { key: "name", direction: model.random.pick(["ascending", "descending"] as const) } });
  }
  const picked = await pickInView(model);
  select(model, [...model.selected, ...picked]);
  for (const id of picked) {
    await sendPast(model, id);
  }
};

/** Rows in view selected and made to stop matching, heard, where the list's search or state lets one: they stay, marked, until deselected. */
const leaveSelected: Operation = async (model) => {
  const picked = await pickInView(model);
  select(model, [...model.selected, ...picked]);
  const engine = model.list.engine;
  for (const id of picked) {
    noteChanged(model, id);
    if (model.record.search !== "") {
      await engine.jobUpdate({ id, name: `omega-${model.random.below(1_000_000)}.iso` });
    } else {
      await (model.random.next() < 0.5 ? engine.jobPause({ ids: [id] }) : engine.jobResume({ ids: [id] }));
    }
  }
};

/** Some of the selected jobs waiting for their page deselected. */
const deselectWaiting: Operation = (model) => {
  const waiting = [...(model.last?.awaited ?? [])].filter((id) => model.selected.has(id));
  const dropped = new Set(waiting.filter(() => model.random.next() < 0.6));
  select(model, [...model.selected].filter((id) => !dropped.has(id)));
};

/** The pause after events passes while other reads wait, so a check runs among them. */
const pause: Operation = (model) => model.scheduler.advance(EVENT_PAUSE_MS);

/** COMMON's query changes (3 to 7) place the selected jobs; its failures (13 to 15) make that unsure. */
const common = COMMON.map((op, index): Operation => {
  if (index >= 13) {
    return unsure(op);
  }
  return index < 3 || index > 7 ? op : async (model) => {
    const before = JSON.stringify(paramsOf(model.record));
    await op(model);
    if (JSON.stringify(paramsOf(model.record)) !== before) {
      placesSelected(model);
    }
  };
});

const CHANGING = [heardChanges, heardChanges, heardChanges, heardChanges, lostChanges, lostChanges, lostChanges, manyTouched, bulkAction, bulkAction, waitSelected, waitSelected, waitSelected, leaveSelected];
const OPERATIONS: readonly Operation[] = [...common, ...[...CHANGING, ...REFUSALS].map(unsure), deselectWaiting, deselectWaiting, pause, pause, awayAndBack];

const total = noCoverage();

describe("the list window under events, modelled", () => {
  it.each(SEEDS)("shows the engine's list after every step of seeded sequence %i", async (seed) => {
    const jobs = modelJobs(MODEL_JOBS);
    const list = new GatedList(jobs, modelSizing(jobs));
    const scheduler = new ManualScheduler();
    const model: ModelState = newModel({ window: openWindow(list, scheduler, () => model), list, scheduler, random: seeded(seed), now: NOW });
    /** The rows held show the values of the progress the engine sends just before a live sort is clicked. */
    model.beforeLive = tick;
    connect(model);
    list.engine.bus.listen((notification) => {
      const ears = hearing.get(model) as { isDeaf: boolean; events: ListEvents };
      return ears.isDeaf ? undefined : (hear(model, notification), ears.events.receive(notification));
    });
    setInput(model, {});
    model.window.show(0, VIEW_ROWS - 1);
    await settle(model);
    await expectIdle(model);
    for (let step = 0; step < STEPS; step += 1) {
      await runStep(model, OPERATIONS);
      await expectGiven(model);
      exactOutside += model.isEveryOutsideShown && model.window.rows.outsideCount > 0 ? 1 : 0;
    }
    addCoverage(total, model.coverage);
  });

  afterAll(() => {
    expect(exactOutside, "steps that held every selected job that no longer matches to show, marked").toBeGreaterThanOrEqual(400);
    expect(waited.ran, "bulk actions given while the list placed the selection, run once it had").toBeGreaterThanOrEqual(30);
    expectCoverage(total, { bulkActions: 300, deepViews: 500, resyncs: 400, movesAcrossView: 100, outOfOrder: 300, refusals: 100, cursorRefusals: 300, busy: 300, liveSorts: 400, ticks: 800, ranges: 300, reorders: 300, awaitedSteps: 100, deselectedWaiting: 30, resyncsMarked: 50 });
  });
});
