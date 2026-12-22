// What a search shows of itself: its state, the phase the list reads from it,
// and the words a query is made of (FEATURES §5 "Job list").

import { engineData } from "../engine/errors";
import type { QueryLimit } from "../engine/rpc.gen";
import type { FilterParams } from "./filters";

/** What a read asks the engine: the query's words, and the filters that narrow them. */
export interface SearchScope {
  /** Trimmed; empty when only filters are on. */
  query: string;
  filters: FilterParams;
}

export interface SearchResult {
  /** The query these ids answer. */
  query: string;
  ids: ReadonlySet<string>;
}

export interface SearchState {
  /** What the field holds, trimmed; empty when there is no search. */
  query: string;
  /** Filters are on. */
  isFiltered: boolean;
  /** The answer to `query` and the filters, whole or as far as it is read; `null` while there is no query, and until the first page comes. An answer to an earlier query is never held. */
  result: SearchResult | null;
  /** A read is waiting for its pause or on its way: the query changed, or an event asked for the answer again. */
  isReading: boolean;
  /** The limit the engine refused the query for; `result` then holds no jobs. */
  refusal: QueryLimit | null;
  /** The last read failed for a reason that is no limit; the earlier answer stays. */
  failure: { error: unknown } | null;
}

export const NO_SEARCH: SearchState = { query: "", result: null, isReading: false, refusal: null, failure: null, isFiltered: false };

/** Only spaces and characters that draw nothing, such as a zero-width space. */
const INVISIBLE_ONLY = /^[\p{White_Space}\p{Default_Ignorable_Code_Point}]*$/u;

/** The query a field's text is: trimmed, and none at all when it holds nothing a person can see. */
export function queryOf(text: string): string {
  return INVISIBLE_ONLY.test(text) ? "" : text.trim();
}

/** Where a search stands, as the list shows it. */
export type SearchPhase = "idle" | "pending" | "results" | "refused" | "failed";

export function phaseOf(state: SearchState): SearchPhase {
  if (state.query === "" && !state.isFiltered) {
    return "idle";
  }
  if (state.refusal !== null) {
    return "refused";
  }
  if (state.result !== null) {
    return "results";
  }
  return state.failure === null ? "pending" : "failed";
}

/** The limit in a refusal of the query, from the error's data alone. */
export function queryLimitOf(error: unknown): QueryLimit | undefined {
  const data = engineData(error);
  const limit = data?.queryLimit;
  const isKnown = limit?.name === "tooLong" || limit?.name === "tooManyWords";
  return data?.field === "query" && isKnown ? limit : undefined;
}
