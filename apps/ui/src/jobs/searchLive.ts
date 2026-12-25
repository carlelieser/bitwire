// Solid's side of the search: the text and filters the window keeps, the model
// that reads the engine, and the table showing only what matched.

import { createComputed, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import type { View } from "../sidebar/views";
import type { JobsData } from "./data";
import { filterSource, filtersForView, type JobFilters, NO_FILTERS, resolveFilters } from "./filters";
import { sizeBase } from "./format";
import { JobSearch, NO_SEARCH, phaseOf, type SearchState } from "./search";
import { searchEventOf } from "./searchEvents";
import { refusalText, searchFailureText } from "./searchText";

/** What the field and the Filter popover hold. The window keeps them, so they outlive the job list, as the flow run again rebuilds it. */
export function createSearchInput() {
  const [text, setText] = createSignal("");
  const [filters, setFilters] = createSignal<JobFilters>(NO_FILTERS);
  return { text, setText, filters, setFilters };
}

export type SearchInput = ReturnType<typeof createSearchInput>;

/** Lists no job: what a search that has no results yet shows. */
const NO_MATCHES: ReadonlySet<string> = new Set();

export interface SearchEnvironment {
  input: SearchInput;
  /** The engine is away: nothing is read, and the list keeps what it shows. */
  isDimmed: () => boolean;
  /** The sidebar's view, which a state or category filter set before it was chosen does not outlive. */
  view: () => View;
}

/** A queue that is gone filters nothing: the engine would refuse it as unknown. */
function dropGoneQueue(filters: () => JobFilters, set: (filters: JobFilters) => void, queues: ReadonlyMap<string, string>): void {
  const { queue } = filters();
  if (queue !== "" && queues.size > 0 && !queues.has(queue)) {
    set({ ...filters(), queue: "" });
  }
}

/** A category that is gone filters nothing: the engine would refuse it as unknown. */
function dropGoneCategory(filters: () => JobFilters, set: (filters: JobFilters) => void, known: ReadonlySet<string> | null): void {
  const { category } = filters();
  if (category !== "" && known !== null && !known.has(category)) {
    set({ ...filters(), category: "" });
  }
}

export function createJobSearch(data: JobsData, environment: SearchEnvironment) {
  const { text, setText, filters, setFilters } = environment.input;
  const resolved = createMemo(() => resolveFilters(filters(), sizeBase(navigator.platform)));
  const [state, setState] = createSignal<SearchState>(NO_SEARCH);
  const feed = new JobSearch(data.api, setState);
  const stopListening = data.onApplied((notification, change) => {
    const event = searchEventOf(notification, change);
    if (event !== undefined) {
      feed.receive(event);
    }
  });
  onCleanup(() => (stopListening(), feed.stop()));
  feed.setText(text());
  createComputed(on(environment.view, (view) => setFilters(filtersForView(filters(), view))));
  createEffect(() => dropGoneQueue(filters, setFilters, data.queueNames()));
  createEffect(() => dropGoneCategory(filters, setFilters, data.isCategoriesLoaded() ? new Set(data.categoryLabels().keys()) : null));
  createEffect(on(environment.isDimmed, (isDimmed) => feed.setConnected(!isDimmed), { defer: true }));
  const query = createMemo(() => state().query);
  const isFiltered = createMemo(() => resolved().count > 0);
  const isActive = createMemo(() => query() !== "" || isFiltered());
  const phase = createMemo(() => (query() === "" ? (isFiltered() ? "results" : "idle") : phaseOf(state())));
  const matches = createMemo(() => (query() === "" ? null : (state().result?.ids ?? NO_MATCHES)));
  const filterNow = filterSource(filters, sizeBase(navigator.platform));
  createComputed(
    on(filters, () => {
      data.table.setFilter(filterNow);
      data.refresh.now();
    }),
  );
  createComputed(
    on(matches, (ids) => {
      data.table.setMatches(ids);
      data.refresh.now();
    }),
  );
  const change = (next: string) => {
    setText(next);
    feed.setText(next);
  };
  return {
    text,
    change,
    clear: () => change(""),
    /** What the field holds, trimmed: the query whose results the list shows, empty for the whole list. */
    query,
    isActive,
    /** Filters are on. */
    isFiltered,
    filters,
    setFilters,
    resolved,
    clearFilters: () => setFilters(NO_FILTERS),
    phase,
    isReading: () => state().isReading,
    refusalText: () => {
      const limit = state().refusal;
      return limit === null ? undefined : refusalText(limit);
    },
    failureText: () => {
      const failure = state().failure;
      return failure === null ? undefined : searchFailureText(failure.error, state().result !== null);
    },
  };
}

export type JobSearchView = ReturnType<typeof createJobSearch>;
