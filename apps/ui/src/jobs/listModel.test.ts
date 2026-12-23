// A model test of the list window: seeded sequences of scrolls deep into the
// list, sorts stored and live, filters, searches, views, selections of a
// row, a range, or every row, `End`, refusals, a refused cursor, and a busy
// engine, with the gated fake engine answering in an order the seed picks.
// The window hears no events here, so each change to the engine's jobs is
// made unheard and followed by the read again that lost events bring. After
// every step, once nothing is left to read, the window is held to the
// engine for the model's own record of the query (testing/listOracle.ts).

import { afterAll, describe, it } from "vitest";

import { addCoverage, expectCoverage, noCoverage } from "../testing/listCoverage";
import { CHANGES } from "../testing/listChanges";
import { COMMON, type ModelState, type Operation, runStep, setInput, settle } from "../testing/listModel";
import { MODEL_JOBS, MODEL_SIZES, modelJobs, VIEW_ROWS } from "../testing/listModelJobs";
import { expectIdle } from "../testing/listOracle";
import { FIRST_RECORD } from "../testing/listRecord";
import { GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { seeded } from "../testing/seeded";
import { ListWindow } from "./listWindow";

const SEEDS = Array.from({ length: 150 }, (_, index) => 1_000 + index * 7);
const STEPS = 40;
const NOW = 1_800_000_000;

/** Changes the window does not hear of, then the read again that lost events bring. */
const lostChanges: Operation = async (model) => {
  for (let count = 1 + model.random.below(3); count > 0; count -= 1) {
    await model.random.pick(CHANGES)(model);
  }
  model.window.rebuild();
  model.coverage.resyncs += 1;
};

const OPERATIONS: readonly Operation[] = [...COMMON, lostChanges, lostChanges, lostChanges];

const total = noCoverage();

describe("the list window, modelled", () => {
  it.each(SEEDS)("shows the engine's list after every step of seeded sequence %i", async (seed) => {
    const list = new GatedList(modelJobs(MODEL_JOBS));
    const scheduler = new ManualScheduler();
    /** The list scrolls to the row a read from the top went back to, as the grid does once it hears. */
    const onAnchor = (index: number) => queueMicrotask(() => model.window.show(index, index + VIEW_ROWS - 1));
    const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor, sizes: MODEL_SIZES });
    const model: ModelState = { window, list, scheduler, random: seeded(seed), record: FIRST_RECORD, query: null, selected: new Set(), live: null, shifted: new Set(), isSearchPending: false, isEveryOutsideShown: false, refusals: { isArmed: false, isStuck: false }, coverage: noCoverage(), added: 0, now: NOW };
    setInput(model, {});
    window.show(0, VIEW_ROWS - 1);
    await settle(model);
    await expectIdle(model);
    for (let step = 0; step < STEPS; step += 1) {
      await runStep(model, OPERATIONS);
    }
    addCoverage(total, model.coverage);
  });

  afterAll(() => {
    expectCoverage(total, { deepViews: 1_000, resyncs: 1_300, movesAcrossView: 100, outOfOrder: 450, refusals: 150, cursorRefusals: 450, busy: 400, liveSorts: 550, ticks: 650, ranges: 400, reorders: 330 });
  });
});
