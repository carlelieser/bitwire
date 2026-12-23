// A model test of the list window kept current from events: seeded
// sequences of scrolls, sorts stored and live, filters, searches, jobs
// added, removed, renamed, and paused or resumed, in view and out of it,
// selections, `End` and select-all, failed reads, events lost and read
// again, and the engine going away and coming back, with the gated fake
// engine answering in an order the seed picks.
// Whenever nothing moves and the order is read to its end, it must be the
// engine's for the query, every job once, as many as the count, besides
// the selected rows marked as no longer matching (FEATURES §5 "Reading the
// list"). Changes made while events are lost are those a read again around
// the view is to recover: FEATURES keeps the ids between the first page and
// the view's page as read, so none goes there or leaves from there.

import { describe, it } from "vitest";

import { RETRY_LAST_MS } from "../detail/retry";
import { EngineError } from "../engine/errors";
import { drained, GatedList } from "../testing/gatedList";
import { QUEUE_DEFAULT } from "../preview/queues";
import { expectEngineOrder, FILTERS, FIRST_INPUT, LIVE, modelJobs, nameOf, readToEnd, scroll, SEARCHES, setInput, STORED, WORDS } from "../testing/listModel";
import { ManualScheduler } from "../testing/manualScheduler";
import { seeded } from "../testing/seeded";
import { type EventModel, freshName, lostChange } from "../testing/lostChange";
import { EVENT_MAX_WAIT_MS, EVENT_PAUSE_MS, ListEvents, MOST_CHECKED } from "./listEvents";
import { FIRST_ROWS, PAGE } from "./listRead";
import { ListWindow } from "./listWindow";

const SEEDS = Array.from({ length: 200 }, (_, index) => 5_000 + index * 11);
const STEPS = 60;
const JOBS = 2_600;
const SEQUENCE_MS = 60_000;
/** More rounds of retries than any failure here needs; past them something reads without end. */
const MOST_ROUNDS = 40;

const busy = () => new EngineError({ code: -32010, message: "busy", data: { kind: "busy" } });

/** Lets every call through and runs every retry and check due, until nothing is left to run. */
async function quiesce(model: EventModel): Promise<void> {
  model.list.isShut = false;
  model.list.failures.length = 0;
  model.list.answer();
  await model.drain();
  for (let round = 0; model.scheduler.pending > 0; round += 1) {
    if (round === MOST_ROUNDS) {
      throw new Error(`the list window still had work scheduled after ${MOST_ROUNDS} rounds of ${RETRY_LAST_MS} ms`);
    }
    model.scheduler.advance(RETRY_LAST_MS);
    await model.drain();
  }
}

async function verify(model: EventModel): Promise<void> {
  await quiesce(model);
  await readToEnd(model);
  await quiesce(model);
  await readToEnd(model);
  await expectEngineOrder(model);
}

const pickId = (model: EventModel, nearView: boolean): string | undefined => {
  const ids = model.window.ids();
  const { first, last } = model.window.view;
  return nearView ? ids[first + model.random.below(last - first + 1)] : ids[model.random.below(Math.max(1, ids.length))];
};

async function rename(model: EventModel, nearView: boolean): Promise<void> {
  const id = pickId(model, nearView);
  if (id !== undefined) {
    await model.list.engine.jobUpdate({ id, name: freshName(model, JOBS) });
  }
}

/** Where pages of ids begin after, above the page the view is in: the last row of the first page, then of each page of PAGE after it. */
function edgesAbove(first: number): number[] {
  const edges = [FIRST_ROWS - 1];
  for (let edge = FIRST_ROWS + PAGE - 1; edge + PAGE < first; edge += PAGE) {
    edges.push(edge);
  }
  return edges;
}

/** A job a page above the view begins after is renamed, to the top of a sort by name or anywhere, and the rename is checked: that page's checkpoint no longer holds. */
async function renameEdge(model: EventModel): Promise<void> {
  const id = model.window.ids()[model.random.pick(edgesAbove(model.window.view.first))];
  const sort = model.window.params?.sort;
  const isTop = sort?.by === "name";
  const top = sort?.direction === "descending" ? nameOf(WORDS[WORDS.length - 1] as string, JOBS) : nameOf(WORDS[0] as string, 0);
  if (id !== undefined) {
    await model.list.engine.jobUpdate({ id, name: isTop ? top.replace(/\.iso$/, `.${(model.added += 1)}.iso`) : freshName(model, JOBS) });
    await model.drain();
    model.scheduler.advance(EVENT_PAUSE_MS);
  }
}

/** At the end of the list, a job a page above the view begins after is renamed and checked, then events are lost twice, the list scrolled between, and the order is checked before anything reads it from the top. */
async function renameAtEnd(model: EventModel): Promise<void> {
  const count = model.window.ids().length;
  model.window.show(Math.max(0, count - 21), Math.max(0, count - 1));
  await model.drain();
  await renameEdge(model);
  await model.drain();
  await resyncTwice(model);
  await verify(model);
}

/** Events lost twice, the list scrolled between: each `events.resync` reads again around the view. */
async function resyncTwice(model: EventModel): Promise<void> {
  model.list.engine.bus.emit("events.resync", {});
  await model.drain();
  scroll(model);
  await model.drain();
  model.list.engine.bus.emit("events.resync", {});
}

async function remove(model: EventModel, nearView: boolean): Promise<void> {
  const id = pickId(model, nearView);
  if (id !== undefined) {
    await model.list.engine.jobRemove({ ids: [id] });
  }
}

async function add(model: EventModel): Promise<void> {
  await model.list.engine.jobAdd({ inputs: [{ input: `https://example.com/${freshName(model, JOBS)}` }] });
}

/** Pauses or resumes a run of the jobs read; a run longer than MOST_CHECKED reads the list again from the top. */
async function pauseRun(model: EventModel, length: number): Promise<void> {
  const ids = model.window.ids();
  const start = model.random.below(Math.max(1, ids.length));
  const run = ids.slice(start, start + length);
  await (model.random.next() < 0.5 ? model.list.engine.jobPause({ ids: run }) : model.list.engine.jobResume({ ids: run }));
}

/** Events lost: a few changes the window never hears of, then `events.resync`. */
async function loseEvents(model: EventModel): Promise<void> {
  await quiesce(model);
  model.hearing.isDeaf = true;
  for (let change = model.random.below(3); change >= 0; change -= 1) {
    await lostChange(model, JOBS);
  }
  model.hearing.isDeaf = false;
  model.list.engine.bus.emit("events.resync", {});
}

async function selectAll(model: EventModel): Promise<void> {
  model.window.reach(Number.MAX_SAFE_INTEGER);
  await model.drain();
  model.window.pin(new Set(model.window.ids()));
}

/** The model with the events that keep its window current, both replaced when the engine comes back. */
type AwayModel = EventModel & { events: ListEvents };

/** A window and its events on the model's engine, as the main window builds them. */
function connect(model: AwayModel): void {
  const api = model.list.api;
  model.window = new ListWindow({ api, scheduler: model.scheduler, onChange: () => undefined, onAnchor: () => undefined });
  model.events = new ListEvents({ api, scheduler: model.scheduler, window: model.window, onRows: () => undefined, onAnchor: () => undefined });
}

/** The engine goes away and comes back: changes meanwhile go unheard, and a new window, opened at the job in view, reads the list again. */
async function awayAndBack(model: AwayModel): Promise<void> {
  model.window.pause();
  model.events.pause();
  model.hearing.isDeaf = true;
  for (let change = model.random.below(3); change > 0; change -= 1) {
    await (model.random.next() < 0.5 ? rename(model, false) : remove(model, false));
  }
  model.hearing.isDeaf = false;
  const { first, last } = model.window.view;
  const id = model.window.ids()[first];
  connect(model);
  if (model.query !== null) {
    return id === undefined ? model.window.setQuery(model.query) : model.window.openAt(model.query, id);
  }
  model.window.show(first, last);
}

const OPERATIONS: ReadonlyArray<(model: AwayModel) => void | Promise<void>> = [
  scroll,
  scroll,
  (model) => setInput(model, { sort: model.random.pick(STORED) }),
  (model) => setInput(model, { sort: model.random.pick(LIVE) }),
  (model) => setInput(model, { filters: model.random.pick(FILTERS) }),
  (model) => setInput(model, { query: model.random.pick(SEARCHES) }),
  (model) => rename(model, true),
  (model) => rename(model, false),
  renameEdge,
  renameAtEnd,
  (model) => remove(model, true),
  (model) => remove(model, false),
  add,
  (model) => pauseRun(model, 1 + model.random.below(5)),
  (model) => pauseRun(model, MOST_CHECKED + 100),
  (model) => model.scheduler.advance(EVENT_PAUSE_MS),
  (model) => model.scheduler.advance(EVENT_MAX_WAIT_MS),
  loseEvents,
  (model) => model.list.engine.bus.emit("events.resync", {}),
  resyncTwice,
  (model) => model.window.reach(Number.MAX_SAFE_INTEGER),
  selectAll,
  (model) => model.window.pin(new Set(model.window.ids().filter(() => model.random.next() < 0.01))),
  (model) => model.window.pin(new Set()),
  (model) => void model.list.failures.push(busy()),
  (model) => void (model.list.isShut = true),
  (model) => model.list.answer(1 + model.random.below(3)),
  verify,
  awayAndBack,
];

describe("the list window under events, modelled", () => {
  it.each(SEEDS)(
    "holds the engine's order, every job once, through seeded sequence %i",
    async (seed) => {
      const list = new GatedList(modelJobs(JOBS).map((each) => ({ ...each, queue: QUEUE_DEFAULT })));
      const scheduler = new ManualScheduler();
      const model = { list, scheduler, drain: () => drained(list, scheduler), random: seeded(seed), input: FIRST_INPUT, query: null, hearing: { isDeaf: false }, added: 0 } as unknown as AwayModel;
      connect(model);
      list.engine.bus.listen((notification) => (model.hearing.isDeaf ? undefined : model.events.receive(notification)));
      setInput(model, {});
      model.window.show(0, 20);
      for (let step = 0; step < STEPS; step += 1) {
        await model.random.pick(OPERATIONS)(model);
        await model.drain();
      }

      await verify(model);
    },
    SEQUENCE_MS,
  );
});
