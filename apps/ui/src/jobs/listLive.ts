// Solid's side of the job list: what the field, the Filter popover, and the
// column headers hold, turned into the window's query, and what the window
// read, as signals the list and its title redraw from.

import { type Accessor, createComputed, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import { BROWSER_SCHEDULER, type Scheduler } from "../engine/scheduler";
import type { View } from "../sidebar/views";
import type { JobsData } from "./data";
import { filterResolver, filtersForView, type JobFilters, NO_FILTERS, type ResolvedFilters } from "./filters";
import { sizeBase } from "./format";
import { ListEvents } from "./listEvents";
import { listQuery, type ListQuery } from "./listQuery";
import { listPhase, listProblem } from "./listText";
import { createViewTotal } from "./listViewTotal";
import { ListWindow } from "./listWindow";
import { createQueryText, queryOf } from "./searchQuery";
import { EMPTY, type Selection } from "./selection";
import type { Sort } from "./tableOrder";

/** What the person set on the list: kept by the window, so it outlives the list the engine's return builds again. */
export function createListInput() {
  const [text, setText] = createSignal("");
  const [filters, setFilters] = createSignal<JobFilters>(NO_FILTERS);
  const [sort, setSort] = createSignal<Sort | null>(null);
  const [selection, setSelection] = createSignal<Selection>(EMPTY);
  /** The job at the top of the list's view, so a list built again opens where the last one was. */
  const anchor = { id: null as string | null };
  return { text, setText, filters, setFilters, sort, setSort, selection, setSelection, anchor };
}

export type ListInput = ReturnType<typeof createListInput>;

export interface ListEnvironment {
  input: ListInput;
  /** The engine is away: nothing is read, and the list keeps what it shows. */
  isDimmed: () => boolean;
  view: () => View;
  scheduler?: Scheduler;
}

/** A queue or category that is gone filters nothing: the engine would refuse it as unknown. */
function dropGone(data: JobsData, input: ListInput) {
  createEffect(() => {
    const { queue } = input.filters();
    const queues = data.queueNames();
    if (queue !== "" && queues.size > 0 && !queues.has(queue)) {
      input.setFilters({ ...input.filters(), queue: "" });
    }
  });
  createEffect(() => {
    const { category } = input.filters();
    const isGone = data.isCategoriesLoaded() && !data.categoryLabels().has(category);
    if (category !== "" && isGone) {
      input.setFilters({ ...input.filters(), category: "" });
    }
  });
}

/** The window and what keeps it current: events, and the view, filters, search, and sort the person sets. */
function createWindow(data: JobsData, environment: ListEnvironment, told: { onAnchor: (index: number) => void; onLetGo: () => void }) {
  const scheduler = environment.scheduler ?? BROWSER_SCHEDULER;
  const { onAnchor, onLetGo } = told;
  const window = new ListWindow({ api: data.api, scheduler, onChange: data.refresh.now, onAnchor, onLetGo });
  const events = new ListEvents({ api: data.api, scheduler, window, onRows: data.refresh.markDirty, onAnchor });
  const stopListening = data.listen((notification) => events.receive(notification));
  onCleanup(() => (stopListening(), events.stop(), window.stop()));
  /** Nothing is read once the engine is away; its return gives a new session, and the window builds a new list on it. */
  createEffect(on(environment.isDimmed, (isDimmed) => (isDimmed ? (window.pause(), events.pause()) : undefined), { defer: true }));
  return window;
}

/** Reads the window's query again as the view, filters, search, or sort change; the first opens at the job the last list was on. */
function followQuery(window: ListWindow, environment: ListEnvironment, read: { resolved: Accessor<ResolvedFilters>; query: Accessor<string> }) {
  const { input } = environment;
  let current: ListQuery | null = null;
  createComputed(() => {
    const isFirst = current === null;
    current = listQuery(current, { view: environment.view(), filters: read.resolved().params, query: read.query(), sort: input.sort() });
    const anchor = isFirst ? input.anchor.id : null;
    return anchor === null ? window.setQuery(current) : window.openAt(current, anchor);
  });
}

/** Where the list's reads stand, for the title, the field, the grid, and the banners. */
function createReadState(data: JobsData, window: ListWindow, read: { environment: ListEnvironment; resolved: Accessor<ResolvedFilters>; query: Accessor<string> }) {
  const { environment, query } = read;
  const revision = data.refresh.revision;
  const [isWaiting, setWaiting] = createSignal(false);
  const isFiltered = createMemo(() => read.resolved().count > 0);
  const isActive = createMemo(() => query() !== "" || isFiltered());
  const total = () => (revision(), window.total);
  const reads = createMemo(() => (revision(), window.countReads));
  const viewTotal = createViewTotal(data.api, { view: environment.view, isActive, matches: () => window.total, reads, isDimmed: environment.isDimmed });
  const isPending = () => queryOf(environment.input.text()) !== query() || (revision(), window.total === undefined);
  const phase = createMemo(() => (revision(), listPhase(window, { query: query(), isFiltered: isFiltered(), isPending: isPending() })));
  return {
    total,
    /** How many rows the list has, read or not, marked ones included: what the grid sizes itself by and the keys go to the end of. */
    extent: () => (revision(), window.extent),
    /** Whether the whole order is read. */
    isComplete: () => (revision(), window.isComplete),
    /** The query whose answer is read, its first page in; `null` while one is read. */
    answered: () => (revision(), window.phase === "ready" && window.total !== undefined ? JSON.stringify(window.params) : null),
    /** How many jobs the view holds while a search or filters narrow it, from the engine as the matches are. */
    viewTotal,
    isFiltered,
    isActive,
    phase,
    /** A search's first page, a key's ids, or the check of the selected jobs a new query lacks, are still to come: the field's icon pulses and the grid is busy. */
    isReading: () => phase() === "pending" || isWaiting() || (revision(), window.isPlacing),
    setWaiting,
    problem: () => (revision(), listProblem(window, environment.input.sort())),
  };
}

export function createJobList(data: JobsData, environment: ListEnvironment) {
  const { input } = environment;
  const resolve = filterResolver(sizeBase(navigator.platform));
  /** Read again at each refresh, so a change of time zone moves the days a date filter means. */
  const resolved = createMemo(() => (data.refresh.revision(), resolve(input.filters())));
  const query = createQueryText(input.text, environment.scheduler ?? BROWSER_SCHEDULER);
  const [anchorIndex, setAnchorIndex] = createSignal<number | null>(null);
  /** An action that waited was let go: the list says so until the next action is given. */
  const [isLetGo, setLetGo] = createSignal(false);
  const window = createWindow(data, environment, { onAnchor: setAnchorIndex, onLetGo: () => setLetGo(true) });
  createComputed(on(environment.view, (view) => input.setFilters(filtersForView(input.filters(), view))));
  dropGone(data, input);
  followQuery(window, environment, { resolved, query });
  /** The rows in view; the job at the top is kept, so a list built again opens there. */
  const show = (first: number, last: number) => {
    window.show(first, last);
    input.anchor.id = first === 0 ? null : (window.ids()[first] ?? input.anchor.id);
  };
  const revision = data.refresh.revision;
  return {
    ...createReadState(data, window, { environment, resolved, query }),
    window,
    show,
    /** Nothing while the field's text is not yet the query read: the rows shown would not be its answer. */
    ids: createMemo(() => (revision(), queryOf(input.text()) === query() ? window.ids() : []), undefined, { equals: false }) as Accessor<readonly string[]>,
    text: input.text,
    change: input.setText,
    clear: () => input.setText(""),
    query,
    filters: input.filters,
    setFilters: input.setFilters,
    resolved,
    clearFilters: () => input.setFilters(NO_FILTERS),
    sort: input.sort,
    setSort: input.setSort,
    anchorIndex,
    clearAnchor: () => setAnchorIndex(null),
    held: { isHolding: () => (revision(), window.isHolding), letGo: () => window.letGo() },
    isLetGo,
    clearLetGo: () => setLetGo(false),
  };
}

export type JobListView = ReturnType<typeof createJobList>;
