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
import { CHANGES } from "../testing/listChanges";
import { COMMON, type ModelState, noteShown, type Operation, runStep, setInput, settle } from "../testing/listModel";
import { isLive, paramsOf } from "../testing/listRecord";
import { MODEL_JOBS, MODEL_SIZES, modelJobs, modelSizing, VIEW_ROWS } from "../testing/listModelJobs";
import { expectIdle } from "../testing/listOracle";
import { FIRST_RECORD } from "../testing/listRecord";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { seeded } from "../testing/seeded";
import { EVENT_PAUSE_MS, ListEvents } from "./listEvents";
import { ListWindow } from "./listWindow";

const SEEDS = Array.from({ length: 120 }, (_, index) => 5_000 + index * 11);
const STEPS = 40;
const NOW = 1_800_000_000;
/** Fewer touched jobs than the app's 500 read the list again, so the model's 240 jobs reach it. */
const MOST_CHECKED = 30;

/** Whether the window hears the engine's events now, and the events that keep the window current. */
const hearing = new WeakMap<ModelState, { isDeaf: boolean; events: ListEvents }>();
/** How many steps held every selected job that no longer matches to show, marked, with at least one marked. */
let exactOutside = 0;

/** A window and its events on the model's engine, as the jobs page builds them, and again on the engine's return. */
function connect(model: ModelState): void {
  const { list, scheduler } = model;
  const onAnchor = (index: number) => queueMicrotask(() => model.window.show(index, index + VIEW_ROWS - 1));
  model.window = new ListWindow({ api: list.api, scheduler, onChange: () => noteShown(model), onAnchor, onLetGo: () => noteLetGo(model), sizes: MODEL_SIZES });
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
  connect(model);
  model.window.pin(new Set(model.selected));
  model.live = model.live === null || !isLive(model.record.sort) ? null : { sort: model.live.sort, order: [], epoch: -1 };
  model.shifted = new Set();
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
  model.list.engine.bus.emit("events.resync", {});
  model.coverage.resyncs += 1;
};

/** More jobs paused or resumed at once than a check takes. */
const manyTouched: Operation = async (model) => {
  await drained(model.list, model.scheduler);
  const all = (await model.list.engine.jobList({ fields: "ids", limit: MODEL_JOBS * 2 })).ids ?? [];
  const start = model.random.below(Math.max(1, all.length - MOST_CHECKED));
  const run = all.slice(start, start + MOST_CHECKED + 10);
  run.forEach((id) => model.shifted.add(id));
  await (model.random.next() < 0.5 ? model.list.engine.jobPause({ ids: run }) : model.list.engine.jobResume({ ids: run }));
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

const OPERATIONS: readonly Operation[] = [...common, ...[heardChanges, heardChanges, heardChanges, heardChanges, lostChanges, lostChanges, manyTouched, bulkAction, bulkAction].map(unsure), pause, pause, awayAndBack];

const total = noCoverage();

describe("the list window under events, modelled", () => {
  it.each(SEEDS)("shows the engine's list after every step of seeded sequence %i", async (seed) => {
    const jobs = modelJobs(MODEL_JOBS);
    const list = new GatedList(jobs, modelSizing(jobs));
    const scheduler = new ManualScheduler();
    const model = { list, scheduler, random: seeded(seed), record: FIRST_RECORD, query: null, selected: new Set(), live: null, shifted: new Set(), isSearchPending: false, isEveryOutsideShown: false, refusals: { isArmed: false, isStuck: false }, coverage: noCoverage(), added: 0, now: NOW } as unknown as ModelState;
    connect(model);
    list.engine.bus.listen((notification) => {
      const ears = hearing.get(model) as { isDeaf: boolean; events: ListEvents };
      return ears.isDeaf ? undefined : ears.events.receive(notification);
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
    expectCoverage(total, { bulkActions: 300, deepViews: 500, resyncs: 400, movesAcrossView: 100, outOfOrder: 300, refusals: 100, cursorRefusals: 300, busy: 300, liveSorts: 400, ticks: 800, ranges: 300, reorders: 300 });
  });
});
