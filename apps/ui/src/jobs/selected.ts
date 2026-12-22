// The selected jobs, shared by the list, its details, and the command palette.

import { type Accessor, createMemo, type Setter } from "solid-js";

import type { createRefresh } from "./hooks";
import type { Selection } from "./selection";
import type { JobTable, Row } from "./table";

/** The selection is the window's, so it outlives the list the engine's return builds again. */
export function createSelected(table: JobTable, refresh: ReturnType<typeof createRefresh>, kept: { selection: Accessor<Selection>; setSelection: Setter<Selection> }) {
  const { selection, setSelection } = kept;
  const selected: Accessor<Row[]> = createMemo(() => (refresh.revision(), [...selection().selected].flatMap((id) => table.row(id) ?? [])));
  return { selection, setSelection: (next: Selection) => void setSelection(next), selected };
}

export type SelectedJobs = ReturnType<typeof createSelected>;
