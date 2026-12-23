// The model tests of the job list's window: seeded sequences of steps, each
// one to three operations with the fake engine's answers let through in an
// order the seed picks, any waiting one next, then everything answered and
// every pause and retry run, and the window held to the engine
// (listOracle.ts) after every step.

import { EngineError } from "../engine/errors";
import type { ErrorField, JobView } from "../engine/rpc.gen";
import { viewState } from "../jobs/format";
import { listQuery, type ListQuery } from "../jobs/listQuery";
import type { ListWindow } from "../jobs/listWindow";
import type { Sort } from "../jobs/tableOrder";
import { type Coverage, noCoverage } from "./listCoverage";
import { drained, type GatedList, idle } from "./gatedList";
import { type LiveValues, liveSorted } from "./listLiveModel";
import { MODEL_SIZES, VIEW_ROWS } from "./listModelJobs";
import { expectIdle, expectInFlight } from "./listOracle";
import { FILTERS, FIRST_RECORD, isLive, LIVE, nextRecord, paramsOf, type QueryRecord, SEARCHES, STORED, VIEWS } from "./listRecord";
import { ReadLog } from "./listReads";
import { truthOf } from "./listTruth";
import type { ManualScheduler } from "./manualScheduler";
import type { Seeded } from "./seeded";

export interface ModelState {
  window: ListWindow;
  list: GatedList;
  scheduler: ManualScheduler;
  random: Seeded;
  /** The model's own record of what the person set. */
  record: QueryRecord;
  /** What the list hands the window for it, as the app works it out. */
  query: ListQuery | null;
  selected: Set<string>;
  /** Under a live sort, the order it must show, `null` once a read from the top was made, as it lists in the order read, and no row moves from it; and the rows in it whose place said nothing of how far the list is read when it was taken: marked, changed or selected; as no row moves, it still says nothing. */
  live: { sort: Sort; order: string[] | null; loose: Set<string> } | null;
  /** Jobs changed since the read the live order came from was made, in a way that can move them in the order read, so their place there says nothing of how far it is read. */
  shifted: Set<string>;
  /** Jobs changed since the last read from the top was sent: the ones still unplaced once its answer is taken. */
  sinceTop: Set<string>;
  /** What the engine answered, as the gate saw it: which list's rows may show, and whether one was read from the top. */
  reads: ReadLog;
  /** The live values of each job's last progress the window heard; none in a model without events. */
  heard: Map<string, LiveValues>;
  /** Jobs changed since the last step ended. */
  since: Set<string>;
  /** As the last step ended: the order listed, the selected jobs in it that waited for their page, and the jobs the list matched; `null` after a new list or a read from the top. */
  last: { order: readonly string[]; awaited: ReadonlySet<string>; matching: ReadonlySet<string> } | null;
  /** Runs before a live sort is clicked: a model with events has the engine send progress then, so the rows held show the values the model heard. */
  beforeLive?: Operation;
  /** A new search text whose first page has not come. */
  isSearchPending: boolean;
  /** Whether every selected job the list no longer matches must show, marked, as FEATURES has it once the list places them. */
  isEveryOutsideShown: boolean;
  /** `isArmed`: the engine was made to refuse a read this step; `isStuck`: a refusal stopped the list, and only a change of its params reads again. */
  refusals: { isArmed: boolean; isStuck: boolean };
  coverage: Coverage;
  /** Counts the names made, so each is new. */
  added: number;
  /** The engine's clock, in Unix seconds, for its ticks. */
  now: number;
}

export type Operation = (model: ModelState) => void | Promise<void>;

/** A model of `window` on `list` as the person first finds it, hearing what the gate lets through. */
export function newModel(parts: Pick<ModelState, "window" | "list" | "scheduler" | "random" | "now">): ModelState {
  const model: ModelState = { ...parts, record: FIRST_RECORD, query: null, selected: new Set(), live: null, shifted: new Set(), sinceTop: new Set(), since: new Set(), last: null, reads: new ReadLog(), heard: new Map(), isSearchPending: false, isEveryOutsideShown: false, refusals: { isArmed: false, isStuck: false }, coverage: noCoverage(), added: 0 };
  /** Jobs changed before a read from the top is sent are where that read puts them, once its answer is taken; a refused or superseded one places none. */
  parts.list.onCall = (event) => (model.reads.hear(event) ? (model.sinceTop = new Set()) : undefined);
  return model;
}

/** What the person sets, handed to the window as the list hands it. */
export function setInput(model: ModelState, change: Partial<Omit<QueryRecord, "reading">>): void {
  const record = nextRecord(model.record, change);
  const isSameParams = JSON.stringify(paramsOf(record)) === JSON.stringify(paramsOf(model.record));
  const isSameSort = JSON.stringify(record.sort) === JSON.stringify(model.record.sort);
  model.isSearchPending ||= record.search !== model.record.search;
  model.record = record;
  const isLiveRead = !isSameParams && isLive(record.sort);
  model.live = isSameParams && isSameSort ? model.live : isLiveRead ? { sort: record.sort as Sort, order: null, loose: new Set() } : null;
  model.shifted = isSameParams && isSameSort ? model.shifted : new Set();
  model.last = isSameParams ? model.last : null;
  model.reads.ask(paramsOf(record));
  model.query = listQuery(model.query, { view: record.view, filters: record.filters, query: record.search, sort: record.sort });
  model.window.setQuery(model.query);
}

/** A live sort clicked once nothing is under way: the rows held are ordered by the values they show. */
export async function clickLive(model: ModelState): Promise<void> {
  const sort = model.random.pick(LIVE.filter((each) => JSON.stringify(each) !== JSON.stringify(model.record.sort)));
  const before = JSON.stringify(paramsOf(model.record));
  const next = nextRecord(model.record, { sort });
  if (paramsOf(model.record) === null || JSON.stringify(paramsOf(next)) !== before) {
    return setInput(model, { sort });
  }
  await model.beforeLive?.(model);
  const { window } = model;
  const truth = await truthOf(model.list.engine, paramsOf(next));
  /** Marked rows are sorted with the rest, and keep that place when their jobs match again. */
  const listed = window.ids();
  const held = listed.filter((id) => window.row(id) !== undefined);
  const job = (id: string) => truth.jobs.get(id) as JobView;
  const sorted = liveSorted(held, sort, { job, live: (id) => liveOf(model, job(id)) });
  const rest = listed.filter((id) => window.row(id) === undefined);
  /** Rows events moved stay where they were, so the rows held need not be the start of the engine's order: those rows stay unplaced. */
  const shifted = model.shifted;
  setInput(model, { sort });
  model.live = { sort, order: [...sorted, ...rest], loose: new Set(listed.filter((id) => window.rows.isOutside(id) || shifted.has(id) || model.selected.has(id))) };
  model.shifted = shifted;
  model.coverage.liveSorts += 1;
}

const NO_LIVE: LiveValues = { speed: 0, connections: 0 };

/** The live values a row of `job` shows, by the model's own record of the progress the window heard: none for a job not downloading. */
export function liveOf(model: ModelState, job: JobView): LiveValues {
  return viewState(job.state) === "downloading" ? (model.heard.get(job.id) ?? NO_LIVE) : NO_LIVE;
}

/** How many rows the list has, read or not. */
export function extentOf(model: ModelState): number {
  const { window } = model;
  return Math.max(window.ids().length, (window.total ?? 0) + window.ids().filter((id) => window.rows.isOutside(id)).length, 1);
}

/** Half the scrolls land where a page of ids began, so the rows held span its first id. */
export function scroll(model: ModelState): void {
  const extent = extentOf(model);
  const { page, firstRows } = MODEL_SIZES;
  const pages = Math.max(1, Math.ceil((extent - firstRows) / page));
  const edge = firstRows + model.random.below(pages) * page - VIEW_ROWS + model.random.below(2 * VIEW_ROWS);
  const first = Math.min(extent - 1, Math.max(0, model.random.next() < 0.5 ? edge : model.random.below(extent)));
  model.window.show(first, first + VIEW_ROWS - 1);
}

export function select(model: ModelState, ids: Iterable<string>): void {
  const before = model.selected;
  model.selected = new Set(ids);
  const { live, last } = model;
  model.coverage.deselectedWaiting += [...(last?.awaited ?? [])].filter((id) => before.has(id) && !model.selected.has(id)).length;
  if (live !== null && live.order !== null && last !== null) {
    /** A marked row leaves once deselected: should its job match again, it comes as any job that comes to match. */
    live.order = live.order.filter((id) => model.selected.has(id) || last.matching.has(id));
  }
  model.window.pin(model.selected);
}

/** The engine changed the job: it may sort anywhere now. */
export function noteChanged(model: ModelState, id: string): void {
  model.shifted.add(id);
  model.sinceTop.add(id);
  model.since.add(id);
}

/** Toggles a few rows in view. */
function toggle(model: ModelState): void {
  const { first, last } = model.window.view;
  const next = new Set(model.selected);
  model.window
    .ids()
    .slice(first, last + 1)
    .filter(() => model.random.next() < 0.4)
    .forEach((id) => (next.has(id) ? next.delete(id) : next.add(id)));
  select(model, next);
}

/** Shift+click far down: the order is read through the far end, then the range is selected. */
async function range(model: ModelState): Promise<void> {
  const from = model.window.view.first;
  const to = Math.min(extentOf(model) - 1, from + model.random.below(6 * MODEL_SIZES.page));
  model.window.reach(to);
  await settle(model);
  select(model, model.window.ids().slice(from, to + 1));
  model.coverage.ranges += 1;
}

/** ⌘A: the order is read to its end, then every row is selected. */
async function selectAll(model: ModelState): Promise<void> {
  model.window.reach(Number.MAX_SAFE_INTEGER);
  await settle(model);
  select(model, model.window.ids());
}

const refusal = (field?: ErrorField) => new EngineError({ code: -32602, message: "refused", data: { kind: "invalid_params", ...(field === undefined ? {} : { field }) } });
const busy = () => new EngineError({ code: -32010, message: "busy", data: { kind: "busy" } });

/** The next read the engine answers is refused for what it asks; the list stops until its query changes. */
function refuse(model: ModelState): void {
  model.list.failures.push(refusal());
  model.refusals.isArmed = true;
}

export const QUERY_CHANGES: readonly Operation[] = [
  (model) => setInput(model, { sort: model.random.pick(STORED) }),
  (model) => setInput(model, { filters: model.random.pick(FILTERS) }),
  (model) => setInput(model, { search: model.random.pick(SEARCHES) }),
  (model) => setInput(model, { view: model.random.pick(VIEWS) }),
];

/** The engine refusing reads: a refusal, a cursor it no longer knows, and a busy answer. */
export const REFUSALS: readonly Operation[] = [
  refuse,
  (model) => (model.list.failures.push(refusal("cursor")), (model.coverage.cursorRefusals += 1)),
  (model) => (model.list.failures.push(busy()), (model.coverage.busy += 1)),
];

/** What the person and the engine do besides changing jobs. */
export const COMMON: readonly Operation[] = [
  scroll,
  scroll,
  scroll,
  ...QUERY_CHANGES,
  (model) => (model.live === null ? undefined : setInput(model, { sort: model.random.pick(STORED) })),
  (model) => model.window.reach(Number.MAX_SAFE_INTEGER),
  toggle,
  range,
  selectAll,
  (model) => select(model, []),
  ...REFUSALS,
];

/** Lets one waiting call through, any of them; returns whether one was. */
async function answerOne(model: ModelState): Promise<boolean> {
  const { list } = model;
  if (list.held === 0) {
    return false;
  }
  const at = model.random.below(list.held);
  model.coverage.outOfOrder += at > 0 ? 1 : 0;
  list.answerAt(at);
  await drained(list, model.scheduler);
  model.reads.settled();
  return true;
}

/** Every call answered, in an order the seed picks, then every pause and retry run, until nothing is left. */
export async function settle(model: ModelState): Promise<void> {
  model.list.isShut = false;
  while (await answerOne(model)) {
    // each answer may start more reads, which now go straight through
  }
  model.list.failures.length = 0;
  await idle(model.list, model.scheduler);
  model.reads.settled();
}

/** After a refusal, a change of the params, which reads the list again. */
async function unstick(model: ModelState): Promise<void> {
  const before = JSON.stringify(paramsOf(model.record));
  for (let tries = 0; tries < 20 && JSON.stringify(paramsOf(model.record)) === before; tries += 1) {
    await model.random.pick(QUERY_CHANGES)(model);
  }
  model.refusals.isStuck = JSON.stringify(paramsOf(model.record)) === before;
}

/** One step: one to three operations with some answers let through between, then settled and held to the engine. */
export async function runStep(model: ModelState, operations: readonly Operation[]): Promise<void> {
  model.refusals.isArmed = false;
  model.list.isShut = model.random.next() < 0.6;
  if (model.refusals.isStuck) {
    await unstick(model);
  } else if (model.random.next() < 0.15) {
    await clickLive(model);
  }
  for (let count = 1 + model.random.below(3); count > 0; count -= 1) {
    await model.random.pick(operations)(model);
    for (let answers = model.random.below(3); answers > 0 && (await answerOne(model)); answers -= 1) {
      expectInFlight(model);
    }
    expectInFlight(model);
  }
  await settle(model);
  model.isSearchPending = false;
  model.coverage.refusals += model.window.phase === "refused" ? 1 : 0;
  model.coverage.deepViews += model.window.view.first >= MODEL_SIZES.firstRows + 3 * MODEL_SIZES.page ? 1 : 0;
  await expectIdle(model);
}
