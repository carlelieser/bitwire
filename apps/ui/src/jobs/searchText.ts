// What the job list says about a search (FEATURES §5 "Job list" and
// "Empty states"). A refused query is worded from the engine's code and data,
// never from its message.

import { reasonOf } from "../engine/errors";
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

export function noResultsText(query: string): string {
  return `No results for "${query}"`;
}

export function searchFailureText(error: unknown): string {
  return `Bitwire couldn't search your downloads: ${reasonOf(error)}`;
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
