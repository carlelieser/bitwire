// A model test of the list window's order and its page checkpoints: seeded
// sequences of scrolls, sorts stored and live, filters, searches, reads
// again around the view, selections, and `End`, with the gated fake engine
// answering in an order the seed picks. Whenever nothing moves and the order
// is read to its end, it must be the engine's for the query (under a live
// sort, the same jobs), every job once, as many as the count. The engine's
// jobs do not change here; the model with events is listEventsModel.test.ts.

import { describe, it } from "vitest";

import { drained, GatedList } from "../testing/gatedList";
import { expectEngineOrder, FILTERS, FIRST_INPUT, LIVE, modelJobs, type ModelState, readToEnd, scroll, SEARCHES, setInput, STORED } from "../testing/listModel";
import { ManualScheduler } from "../testing/manualScheduler";
import { seeded } from "../testing/seeded";
import { ListWindow } from "./listWindow";

const SEEDS = Array.from({ length: 200 }, (_, index) => 1_000 + index * 7);
const STEPS = 60;
const JOBS = 3_200;
/** The bound on one sequence, so broken code fails rather than hangs. */
const SEQUENCE_MS = 30_000;

/** Opens the gate, reads the order to its end, and holds it against the engine's. */
async function verify(model: ModelState): Promise<void> {
  model.list.isShut = false;
  model.list.answer();
  await model.drain();
  await readToEnd(model);
  await expectEngineOrder(model);
}

/** One operation each, chosen by the seed; `verify` among them, so a loss shows before a later read from the top makes it good. */
const OPERATIONS: ReadonlyArray<(model: ModelState) => void | Promise<void>> = [
  scroll,
  scroll,
  (model) => setInput(model, { sort: model.random.pick(STORED) }),
  (model) => setInput(model, { sort: model.random.pick(LIVE) }),
  (model) => setInput(model, { filters: model.random.pick(FILTERS) }),
  (model) => setInput(model, { query: model.random.pick(SEARCHES) }),
  (model) => model.window.reload(),
  (model) => model.window.reload(),
  (model) => model.window.reach(Number.MAX_SAFE_INTEGER),
  (model) => model.window.pin(new Set(model.window.ids())),
  (model) => model.window.pin(new Set(model.window.ids().filter(() => model.random.next() < 0.01))),
  (model) => model.window.pin(new Set()),
  (model) => void (model.list.isShut = true),
  (model) => model.list.answer(1 + model.random.below(3)),
  verify,
];

describe("the list window's order, modelled", () => {
  it.each(SEEDS)(
    "is the engine's, every job once, through seeded sequence %i",
    async (seed) => {
      const list = new GatedList(modelJobs(JOBS));
      const scheduler = new ManualScheduler();
      const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined });
      const model: ModelState = { window, list, drain: () => drained(list, scheduler), random: seeded(seed), input: FIRST_INPUT, query: null };
      setInput(model, {});
      window.show(0, 20);
      for (let step = 0; step < STEPS; step += 1) {
        await model.random.pick(OPERATIONS)(model);
        await model.drain();
      }

      await verify(model);
    },
    SEQUENCE_MS,
  );
});
