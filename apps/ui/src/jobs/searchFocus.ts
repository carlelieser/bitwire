// Where focus goes between the search field and the list.

import { createEffect, createSignal, on } from "solid-js";

import type { SearchPhase } from "./search";
import { EMPTY, move } from "./selection";
import type { SelectedJobs } from "./selected";
import type { JobTable } from "./table";

/** What focus needs to know of the search: its query, and whether the first rows are still to come. */
export interface SearchProgress {
  query: () => string;
  phase: () => SearchPhase;
}

export function createSearchFocus(table: JobTable, chosen: SelectedJobs, search: SearchProgress) {
  let field: HTMLInputElement | undefined;
  let grid: HTMLDivElement | undefined;
  const [isWaiting, setWaiting] = createSignal(false);
  /** On into the results; with nothing selected the first row is, so the arrow keys have somewhere to start. */
  const enter = () => {
    if (grid === undefined || table.size === 0) {
      return;
    }
    grid.focus();
    if (chosen.selection().selected.size === 0) {
      chosen.setSelection(move(EMPTY, 1, false, table.ids()));
    }
  };
  /** A request to enter the list made before the first rows came waits for them, and ends when the text changes or focus leaves the field. */
  createEffect(() => {
    const isAnswered = search.phase() !== "pending";
    if (isWaiting() && isAnswered) {
      setWaiting(false);
      enter();
    }
  });
  createEffect(on(search.query, () => setWaiting(false), { defer: true }));
  return {
    attachField: (element: HTMLInputElement) => ((field = element), element.addEventListener("blur", () => setWaiting(false))),
    attachGrid: (element: HTMLDivElement) => (grid = element),
    focusField: () => field?.focus(),
    /** The grid holds the focus for its focused row, so this is the row, or the list when it has none. */
    focusGrid: () => grid?.focus(),
    enterList: () => (search.phase() === "pending" ? setWaiting(true) : enter()),
  };
}
