// Solid's side of the search: the text and filters the window keeps, the model
// that reads the engine, and the table showing only what matched.

import { createComputed, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import type { JobsData } from "./data";
import { type JobFilters, NO_FILTERS, resolveFilters } from "./filters";
import { sizeBase } from "./format";
import { JobSearch } from "./search";
import { NO_SEARCH, phaseOf, type SearchState } from "./searchState";
import { searchEventsOf } from "./searchEvents";
import { refusalText, searchFailureText } from "./searchText";

/** What the field and the Filter popover hold. The window keeps them, so they outlive the job list the engine's return builds again. */
export function createSearchText() {
  const [text, setText] = createSignal("");
  const [filters, setFilters] = createSignal<JobFilters>(NO_FILTERS);
  return { text, setText, filters, setFilters };
}

export type SearchText = ReturnType<typeof createSearchText>;

/** Lists no job: what a search that has no results yet shows. */
const NO_MATCHES: ReadonlySet<string> = new Set();

export interface SearchEnvironment {
  text: SearchText;
  /** The engine is away: nothing is read, and the list keeps what it shows. */
  isDimmed: () => boolean;
}

/** A queue that is gone filters nothing: the engine would refuse it as unknown. */
function dropGoneQueue(filters: () => JobFilters, set: (filters: JobFilters) => void, queues: ReadonlyMap<string, string>): void {
  const { queue } = filters();
  if (queue !== "" && queues.size > 0 && !queues.has(queue)) {
    set({ ...filters(), queue: "" });
  }
}

export function createJobSearch(data: JobsData, environment: SearchEnvironment) {
  const { text, setText, filters, setFilters } = environment.text;
  const resolved = createMemo(() => resolveFilters(filters(), sizeBase(navigator.platform)));
  const [state, setState] = createSignal<SearchState>(NO_SEARCH);
  const feed = new JobSearch(data.api, setState);
  const stopListening = data.onApplied((notification, touches) => {
    searchEventsOf(notification, touches).forEach((event) => feed.receive(event));
  });
  onCleanup(() => (stopListening(), feed.stop()));
  feed.setText(text());
  createComputed(() => feed.setFilters(resolved().params));
  createEffect(() => dropGoneQueue(filters, setFilters, data.queueNames()));
  createEffect(on(environment.isDimmed, (isDimmed) => feed.setConnected(!isDimmed), { defer: true }));
  const query = createMemo(() => state().query);
  const isActive = createMemo(() => state().query !== "" || state().isFiltered);
  const phase = createMemo(() => phaseOf(state()));
  const matches = createMemo(() => (isActive() ? (state().result?.ids ?? NO_MATCHES) : null));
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
    isFiltered: () => state().isFiltered,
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
