// What the job list says about a search (FEATURES §5 "Job list" and
// "Empty states"). A refused query is worded from the engine's code and data,
// never from its message.

import { endSentence, reasonOf } from "../engine/errors";
import type { QueryLimit } from "../engine/rpc.gen";

const count = new Intl.NumberFormat();

export function refusalText(limit: QueryLimit): string {
  switch (limit.name) {
    case "tooLong":
      return `That search is too long. A search holds at most ${count.format(limit.maxBytes)} bytes of text.`;
    case "tooManyWords":
      return `That search has too many words. A search uses at most ${count.format(limit.max)} words.`;
  }
}

export function noResultsText(query: string, isFiltered: boolean): string {
  if (query === "") {
    return "No results with these filters";
  }
  return isFiltered ? `No results for "${query}" with these filters` : `No results for "${query}"`;
}

export function searchFailureText(error: unknown, isShowingResults: boolean): string {
  const failed = `Bitwire couldn't search your downloads: ${endSentence(reasonOf(error))}`;
  return isShowingResults ? `${failed} The list shows the results from before.` : failed;
}

export const PENDING_TEXT = "Searching…";

export const FAILED_TEXT = "Nothing is listed because the search did not finish. It is tried again on its own.";

export function readingCount(text: string | undefined): string | undefined {
  return text === undefined ? undefined : `${text}, still reading`;
}

export function resultsAnnouncement(matches: number): string {
  if (matches === 0) {
    return "No results";
  }
  return matches === 1 ? "1 result" : `${count.format(matches)} results`;
}

export function searchKey(isMac: boolean): string {
  return isMac ? "⌘F" : "Ctrl+F";
}

export function titleCount(matches: number | undefined, total: number | undefined): string | undefined {
  if (total === undefined) {
    return matches === undefined ? undefined : count.format(matches);
  }
  return matches === undefined ? count.format(total) : `${count.format(matches)} of ${count.format(total)}`;
}
