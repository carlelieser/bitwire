// Solid's side of the search: the text the window keeps, the model that reads
// the engine, and the table showing only what matched.

import { createComputed, createEffect, createSignal, on, onCleanup } from "solid-js";

import type { JobsData } from "./data";
import { JobSearch, NO_SEARCH, type SearchState } from "./search";
import { searchEventOf } from "./searchEvents";
import { refusalText, searchFailureText } from "./searchText";

/** What the field holds. The window keeps it, so it outlives the job list the engine's return builds again. */
export function createSearchText() {
  const [text, setText] = createSignal("");
  return { text, setText };
}

export type SearchText = ReturnType<typeof createSearchText>;

export interface SearchEnvironment {
  text: SearchText;
  /** The engine is away: nothing is read, and the list keeps what it shows. */
  isDimmed: () => boolean;
}

export function createJobSearch(data: JobsData, environment: SearchEnvironment) {
  const { text, setText } = environment.text;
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
  createEffect(on(environment.isDimmed, (isDimmed) => feed.setConnected(!isDimmed), { defer: true }));
  createComputed(() => {
    data.table.setMatches(state().result?.ids ?? null);
    data.refresh.now();
  });
  const change = (next: string) => {
    setText(next);
    feed.setText(next);
  };
  return {
    text,
    change,
    clear: () => change(""),
    /** The query the list shows results of; empty when it shows the whole list. */
    query: () => state().result?.query ?? "",
    isActive: () => state().result !== null,
    isPending: () => state().isPending,
    refusalText: () => {
      const limit = state().refusal;
      return limit === null ? undefined : refusalText(limit);
    },
    failureText: () => {
      const failure = state().failure;
      return failure === null ? undefined : searchFailureText(failure.error);
    },
  };
}

export type JobSearchView = ReturnType<typeof createJobSearch>;
