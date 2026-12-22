// Which jobs the fake engine's `job.list` keeps, as the engine reads its
// query and filters (FEATURES F-3.4).

import type { JobListParams, JobView } from "../engine/rpc.gen";

/** The runs of letters and digits, lower case, with a Latin letter's accents dropped. */
export function searchWords(text: string): string[] {
  const words = text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().split(/[^\p{L}\p{N}]+/u);
  return words.filter((word) => word !== "");
}

function hasWords(entry: JobView, query: string): boolean {
  const wanted = searchWords(query);
  const words = searchWords(`${entry.name} ${entry.input}`);
  return wanted.length > 0 && wanted.every((word) => words.some((candidate) => candidate.startsWith(word)));
}

function isInRange(value: number | undefined, from: number | undefined, to: number | undefined): boolean {
  if (value === undefined) {
    return from === undefined && to === undefined;
  }
  const isFromReached = from === undefined || value >= from;
  const isToKept = to === undefined || value <= to;
  return isFromReached && isToKept;
}

export function isListed(entry: JobView, params: JobListParams): boolean {
  const isInState = params.states === undefined || params.states.includes(entry.state);
  const isInQueue = params.queue === undefined || params.queue === entry.queue;
  const isAdded = isInRange(entry.createdAt, params.addedSince, params.addedBefore === undefined ? undefined : params.addedBefore - 1);
  const isSized = isInRange(entry.totalBytes, params.minSize, params.maxSize);
  const isFound = params.query === undefined || hasWords(entry, params.query);
  const isFiltered = isInState && isInQueue;
  const isInRanges = isAdded && isSized;
  return isFiltered && isInRanges && isFound;
}
