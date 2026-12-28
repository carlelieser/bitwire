// What the job list says about a search (FEATURES §5 "Job list" and
// "Empty states"). A refused query is worded from the engine's code and data,
// never from its message.

import { endSentence, reasonOf } from "../engine/errors";
import { message } from "../i18n";
import type { QueryLimit } from "../engine/rpc.gen";

const count = new Intl.NumberFormat();

export function refusalText(limit: QueryLimit): string {
  switch (limit.name) {
    case "tooLong":
      return message("jobs-search-too-long", { max: count.format(limit.maxBytes) });
    case "tooManyWords":
      return message("jobs-search-too-many-words", { max: count.format(limit.max) });
  }
}

export function noResultsText(query: string, isFiltered: boolean): string {
  if (query === "") {
    return message("jobs-search-no-results-filtered");
  }
  return isFiltered ? message("jobs-search-no-results-filtered-query", { query }) : message("jobs-search-no-results", { query });
}

export function searchFailureText(error: unknown, isShowingResults: boolean): string {
  const failed = message("jobs-search-failed", { reason: endSentence(reasonOf(error)) });
  return isShowingResults ? message("jobs-search-failed-showing", { failed }) : failed;
}

export function pendingText(): string {
  return message("jobs-search-pending");
}

export function failedText(): string {
  return message("jobs-search-failed-text");
}

export function readingCount(text: string | undefined): string | undefined {
  return text === undefined ? undefined : message("jobs-search-still-reading", { text });
}

export function resultsAnnouncement(matches: number): string {
  if (matches === 0) {
    return message("jobs-search-no-results-simple");
  }
  return matches === 1 ? message("jobs-search-one-result") : message("jobs-search-many-results", { count: count.format(matches) });
}

export function searchKey(isMac: boolean): string {
  return message(isMac ? "jobs-search-key" : "jobs-search-key-alt");
}

export function titleCount(matches: number | undefined, total: number | undefined): string | undefined {
  if (total === undefined) {
    return matches === undefined ? undefined : count.format(matches);
  }
  return matches === undefined ? count.format(total) : message("jobs-search-count", { matches: count.format(matches), total: count.format(total) });
}
