// The selected jobs, shared by the list, its details, and the command palette.

import { type Accessor, createMemo, type Setter } from "solid-js";

import type { createRefresh } from "./hooks";
import type { Selection } from "./selection";
import type { Row } from "./table";

/**
 * The selection is the window's, so it outlives the list the engine's return
 * builds again. It holds ids; `rowOf` finds a selected job's row, from the
 * list's window first.
 */
export function createSelected(rowOf: (id: string) => Row | undefined, refresh: ReturnType<typeof createRefresh>, kept: { selection: Accessor<Selection>; setSelection: Setter<Selection> }) {
  const { selection, setSelection } = kept;
  const selected: Accessor<Row[]> = createMemo(() => (refresh.revision(), [...selection().selected].flatMap((id) => rowOf(id) ?? [])));
  return { selection, setSelection: (next: Selection) => void setSelection(next), selected };
}

export type SelectedJobs = ReturnType<typeof createSelected>;
