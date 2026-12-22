// What the job list says about its reads (FEATURES §5 "Job list"): where a
// search stands, and the banner for a read that failed or was refused.

import { endSentence, engineData, reasonOf } from "../engine/errors";
import { columnLabel } from "./columns";
import type { ListWindow } from "./listWindow";
import type { SearchPhase } from "./searchQuery";
import { refusalText, searchFailureText } from "./searchText";
import type { Sort } from "./tableOrder";

export interface PhaseInput {
  query: string;
  isFiltered: boolean;
  /** The field's text is not yet the query read, or its first page has not come. */
  isPending: boolean;
}

export function listPhase(window: Pick<ListWindow, "lastFailure" | "total">, input: PhaseInput): SearchPhase {
  const failure = window.lastFailure;
  if (failure?.kind === "query") {
    return "refused";
  }
  if (input.query === "") {
    return input.isFiltered ? "results" : "idle";
  }
  if (input.isPending) {
    return failure === null ? "pending" : "failed";
  }
  return "results";
}

export interface ListProblem {
  /** The banner's text, for a read that failed or was refused. */
  banner?: string;
  /** Where the list would be, for a query the engine would not run. */
  refusal?: string;
}

/** What a refusal says, by the field the engine names: the sort, a filter, the queue, or the list as a whole. */
function refusedText(error: unknown, sort: Sort | null): string {
  const reason = endSentence(reasonOf(error));
  switch (engineData(error)?.field) {
    case "sort":
      return sort === null ? `Bitwire couldn't sort your downloads: ${reason}` : `Bitwire couldn't sort your downloads by ${columnLabel(sort.key)}: ${reason}`;
    case "states":
    case "category":
      return `Bitwire couldn't filter your downloads: ${reason}`;
    case "queue":
      return `Bitwire couldn't list this queue's downloads: ${reason}`;
    default:
      return `Bitwire couldn't list your downloads: ${reason}`;
  }
}

/** The banner of a read that failed or that the engine refused, and the words of a refused query. */
export function listProblem(window: Pick<ListWindow, "lastFailure" | "params" | "total">, sort: Sort | null): ListProblem {
  const failure = window.lastFailure;
  switch (failure?.kind) {
    case undefined:
    case "cursor":
      return {};
    case "query":
      return { refusal: refusalText(failure.limit) };
    case "refused":
      return { banner: refusedText(failure.error, sort) };
    case "failed": {
      const isSearch = window.params?.query !== undefined;
      const reason = endSentence(reasonOf(failure.error));
      return { banner: isSearch ? searchFailureText(failure.error, window.total !== undefined) : `Bitwire couldn't load your downloads: ${reason}` };
    }
  }
}
