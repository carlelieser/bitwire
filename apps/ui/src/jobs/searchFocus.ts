// Where focus goes between the search field and the list.

import { EMPTY, move } from "./selection";
import type { SelectedJobs } from "./selected";
import type { JobTable } from "./table";

export function createSearchFocus(table: JobTable, chosen: SelectedJobs) {
  let field: HTMLInputElement | undefined;
  let grid: HTMLDivElement | undefined;
  return {
    attachField: (element: HTMLInputElement) => (field = element),
    attachGrid: (element: HTMLDivElement) => (grid = element),
    focusField: () => field?.focus(),
    /** On into the results; with nothing selected the first row is, so the arrow keys have somewhere to start. */
    enterList: () => {
      if (grid === undefined || table.size === 0) {
        return;
      }
      grid.focus();
      if (chosen.selection().selected.size === 0) {
        chosen.setSelection(move(EMPTY, 1, false, table.ids()));
      }
    },
  };
}
