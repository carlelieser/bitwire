// Which jobs the fake engine's `job.list` keeps, and the params it refuses,
// as the engine reads its query and filters (FEATURES F-3.4).

import type { JobListParams, JobView } from "../engine/rpc.gen";
import { refused } from "./refusals";
import { SLOW_SEARCH_MS } from "./searchJobs";
import { jobWords, MAX_QUERY_BYTES, MAX_QUERY_WORDS, searchWords } from "./searchWords";

function hasWords(entry: JobView, wanted: string[]): boolean {
  const words = jobWords(entry.name, entry.input);
  return wanted.length > 0 && wanted.every((word) => words.some((candidate) => candidate.startsWith(word)));
}

/** The query's words; a query past a limit, or `states` naming none, is refused. */
export function queryWords(params: JobListParams): string[] | undefined {
  if (params.states?.length === 0) {
    throw refused({ kind: "invalid_params" }, "states must name at least one state");
  }
  if (params.query === undefined) {
    return undefined;
  }
  if (new TextEncoder().encode(params.query).length > MAX_QUERY_BYTES) {
    const queryLimit = { name: "tooLong", maxBytes: MAX_QUERY_BYTES } as const;
    throw refused({ kind: "invalid_params", field: "query", queryLimit }, `query is longer than ${MAX_QUERY_BYTES} bytes`);
  }
  const words = searchWords(params.query);
  if (words.length > MAX_QUERY_WORDS) {
    const queryLimit = { name: "tooManyWords", max: MAX_QUERY_WORDS } as const;
    throw refused({ kind: "invalid_params", field: "query", queryLimit }, `query has more than ${MAX_QUERY_WORDS} words`);
  }
  return words;
}

function isInRange(value: number | undefined, from: number | undefined, to: number | undefined): boolean {
  if (value === undefined) {
    return from === undefined && to === undefined;
  }
  const isFromReached = from === undefined || value >= from;
  const isToKept = to === undefined || value <= to;
  return isFromReached && isToKept;
}

export function isListed(entry: JobView, params: JobListParams, wanted: string[] | undefined): boolean {
  const isInState = params.states === undefined || params.states.includes(entry.state);
  const isInQueue = params.queue === undefined || params.queue === entry.queue;
  const isAdded = isInRange(entry.createdAt, params.addedSince, params.addedBefore === undefined ? undefined : params.addedBefore - 1);
  const isSized = isInRange(entry.totalBytes, params.minSize, params.maxSize);
  const isFound = wanted === undefined || hasWords(entry, wanted);
  const isFiltered = isInState && isInQueue;
  const isInRanges = isAdded && isSized;
  return isFiltered && isInRanges && isFound;
}

/** A search for one word that takes a while to answer, as a long history does. */
export class SlowSearch {
  private readonly word: string | undefined;

  constructor(word?: string) {
    this.word = word;
  }

  /** Answers when the query can be: `SLOW_SEARCH_MS` for one with the slow word, on each read. */
  async ready(query: string | undefined): Promise<void> {
    if (this.word !== undefined && query !== undefined && searchWords(query).includes(this.word)) {
      await new Promise((resolve) => setTimeout(resolve, SLOW_SEARCH_MS));
    }
  }
}
