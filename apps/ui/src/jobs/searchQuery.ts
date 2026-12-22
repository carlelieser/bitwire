// The search field's text as the list's query (FEATURES §5 "Job list",
// F-3.4): trimmed, read once typing pauses, and refused by the engine's limits.

import { type Accessor, createComputed, createSignal, on, onCleanup } from "solid-js";

import { engineData } from "../engine/errors";
import type { QueryLimit } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";

/** The pause after the last keystroke before the query is read (FEATURES §5 "Job list"). */
export const SEARCH_DEBOUNCE_MS = 150;

/** The longest a query waits for that pause, from the first keystroke of a run. */
export const SEARCH_MAX_WAIT_MS = 1_000;

/** Where a search stands, as the list shows it. */
export type SearchPhase = "idle" | "pending" | "results" | "refused" | "failed";

/** Only spaces and characters that draw nothing, such as a zero-width space. */
const INVISIBLE_ONLY = /^[\p{White_Space}\p{Default_Ignorable_Code_Point}]*$/u;

/** The query a field's text is: trimmed, and none at all when it holds nothing a person can see. */
export function queryOf(text: string): string {
  return INVISIBLE_ONLY.test(text) ? "" : text.trim();
}

/** The limit in a refusal of the query, from the error's data alone. */
export function queryLimitOf(error: unknown): QueryLimit | undefined {
  const data = engineData(error);
  const limit = data?.queryLimit;
  const isKnown = limit?.name === "tooLong" || limit?.name === "tooManyWords";
  return data?.field === "query" && isKnown ? limit : undefined;
}

/** The query the list reads: the field's, once typing pauses or has run for SEARCH_MAX_WAIT_MS; no query at once. */
export function createQueryText(text: Accessor<string>, scheduler: Scheduler): Accessor<string> {
  const [query, setQuery] = createSignal(queryOf(text()));
  let cancelPause = () => undefined as void;
  let cancelWait: (() => void) | null = null;
  const apply = () => {
    cancelPause();
    cancelWait?.();
    cancelWait = null;
    setQuery(queryOf(text()));
  };
  const watch = (next: string) => {
    if (queryOf(next) === "" || queryOf(next) === query()) {
      return apply();
    }
    cancelPause();
    cancelPause = scheduler.after(SEARCH_DEBOUNCE_MS, apply);
    cancelWait ??= scheduler.after(SEARCH_MAX_WAIT_MS, apply);
  };
  createComputed(on(text, watch, { defer: true }));
  onCleanup(() => (cancelPause(), cancelWait?.()));
  return query;
}
