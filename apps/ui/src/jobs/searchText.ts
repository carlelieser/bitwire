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

/** What a search that found nothing says; with filters on, it says so, and with no query it is the filters alone. */
export function noResultsText(query: string, isFiltered: boolean): string {
  if (query === "") {
    return "No results with these filters";
  }
  return isFiltered ? `No results for "${query}" with these filters` : `No results for "${query}"`;
}

/** What the banner says of a read that failed, and what the list shows meanwhile. */
export function searchFailureText(error: unknown, isShowingResults: boolean): string {
  const failed = `Bitwire couldn't search your downloads: ${endSentence(reasonOf(error))}`;
  return isShowingResults ? `${failed} The list shows the results from before.` : failed;
}

/** Said where the list would be while the first page of a search has not come. */
export const PENDING_TEXT = "Searching…";

/** Said where the list would be when a search failed before it had results. */
export const FAILED_TEXT = "Nothing is listed because the search did not finish. It is tried again on its own.";

/** The count beside the title while a search still reads its answer. */
export function readingCount(text: string | undefined): string | undefined {
  return text === undefined ? undefined : `${text}, still reading`;
}

/** What a screen reader hears once a search is read: how many it found. */
export function resultsAnnouncement(matches: number): string {
  if (matches === 0) {
    return "No results";
  }
  return matches === 1 ? "1 result" : `${count.format(matches)} results`;
}

/** The shortcut that focuses the field, as the button hints show shortcuts. */
export function searchKey(isMac: boolean): string {
  return isMac ? "⌘F" : "Ctrl+F";
}

/** The count beside the view's name: "1,284", or while a search shows its results "12 of 1,284". */
export function titleCount(matches: number | undefined, total: number | undefined): string | undefined {
  if (total === undefined) {
    return matches === undefined ? undefined : count.format(matches);
  }
  return matches === undefined ? count.format(total) : `${count.format(matches)} of ${count.format(total)}`;
}
