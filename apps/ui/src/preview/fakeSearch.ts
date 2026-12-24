// Which jobs the fake engine's `job.list` keeps, and the params it refuses,
// as the engine reads its query and filters (FEATURES F-3.4).

import type { JobListParams, JobView } from "../engine/rpc.gen";
import { isJobId } from "./jobIds";
import { refused } from "./refusals";
import { PAGE_READ_MS, SLOW_SEARCH_MS } from "./searchJobs";
import { jobWords, MAX_QUERY_BYTES, MAX_QUERY_WORDS, searchWords } from "./searchWords";

function hasWords(entry: JobView, wanted: string[]): boolean {
  const words = jobWords(entry.name, entry.input);
  return wanted.length > 0 && wanted.every((word) => words.some((candidate) => candidate.startsWith(word)));
}

/** The most jobs `ids` names, as the engine's `MAX_IDS`. */
export const MAX_IDS = 1_000;

/** `ids` naming none or too many jobs, or holding one that is not a job id, is refused, as the engine refuses it. */
function checkIds(ids: readonly string[] | undefined): void {
  if (ids === undefined) {
    return;
  }
  if (ids.length < 1 || ids.length > MAX_IDS) {
    throw refused({ kind: "invalid_params", field: "ids" }, `ids must name 1 to ${MAX_IDS} jobs`);
  }
  const malformed = ids.find((id) => !isJobId(id));
  if (malformed !== undefined) {
    throw refused({ kind: "invalid_params", field: "ids" }, `${JSON.stringify(malformed)} is not a job id`);
  }
}

/** The shortest and longest `idPrefix`, as the engine's. */
const ID_PREFIX = /^[0-9A-HJKMNP-TV-Z]{4,26}$/i;

/** An `idPrefix` that is not 4 to 26 characters of a job id is refused, as the engine refuses it. */
function checkIdPrefix(prefix: string | undefined): void {
  if (prefix !== undefined && !ID_PREFIX.test(prefix)) {
    throw refused({ kind: "invalid_params", field: "idPrefix" }, "idPrefix must be 4 to 26 characters of 0-9 and A-Z without I, L, O, and U");
  }
}

/** The query's words; a query past a limit, `states` naming none, or a malformed `ids`, is refused. */
export function queryWords(params: JobListParams): string[] | undefined {
  if (params.states?.length === 0) {
    throw refused({ kind: "invalid_params" }, "states must name at least one state");
  }
  checkIds(params.ids);
  checkIdPrefix(params.idPrefix);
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
  const isInCategory = params.category === undefined || params.category === entry.category;
  const isAdded = isInRange(entry.createdAt, params.addedSince, params.addedBefore === undefined ? undefined : params.addedBefore - 1);
  const isSized = isInRange(entry.totalBytes, params.minSize, params.maxSize);
  const hasEveryWord = wanted === undefined || hasWords(entry, wanted);
  const isNamed = params.ids === undefined || params.ids.includes(entry.id);
  const hasPrefix = params.idPrefix === undefined || entry.id.toUpperCase().startsWith(params.idPrefix.toUpperCase());
  const isFiltered = isInState && isInQueue && isInCategory && isNamed && hasPrefix;
  const isInRanges = isAdded && isSized;
  return isFiltered && isInRanges && hasEveryWord;
}

/** Queries that take a while to answer, as a long history does: one word makes the whole read slow, another makes each page slow. */
export class SlowSearch {
  private readonly slowWord: string | undefined;
  private readonly pagedWord: string | undefined;

  constructor(slowWord?: string, pagedWord?: string) {
    this.slowWord = slowWord;
    this.pagedWord = pagedWord;
  }

  /** Answers when the query can be: `SLOW_SEARCH_MS` for one with the slow word, `PAGE_READ_MS` for one with the paged word, on each read. */
  async ready(query: string | undefined): Promise<void> {
    const words = query === undefined ? [] : searchWords(query);
    if (this.slowWord !== undefined && words.includes(this.slowWord)) {
      await wait(SLOW_SEARCH_MS);
    }
    if (this.pagedWord !== undefined && words.includes(this.pagedWord)) {
      await wait(PAGE_READ_MS);
    }
  }
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
