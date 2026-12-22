// Where focus goes between the search field and the list.

import { createEffect, createSignal, on } from "solid-js";

import type { SearchPhase } from "./searchQuery";
import { EMPTY, move } from "./selection";
import type { SelectedJobs } from "./selected";

/** What focus needs to know of the list: its query, whether the first rows are still to come, and the rows read. */
export interface SearchProgress {
  query: () => string;
  phase: () => SearchPhase;
  ids: () => readonly string[];
}

export function createSearchFocus(search: SearchProgress, chosen: SelectedJobs) {
  let field: HTMLInputElement | undefined;
  let grid: HTMLDivElement | undefined;
  const [isWaiting, setWaiting] = createSignal(false);
  /** On into the results; with nothing selected the first row is, so the arrow keys have somewhere to start. */
  const enter = () => {
    if (grid === undefined || search.ids().length === 0) {
      return;
    }
    grid.focus();
    if (chosen.selection().selected.size === 0) {
      chosen.setSelection(move(EMPTY, 1, false, search.ids()));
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
    enterList: () => (search.phase() === "pending" ? setWaiting(true) : enter()),
  };
}
