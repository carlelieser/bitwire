// The selected jobs, shared by the list, its details, and the command palette.

import { type Accessor, createMemo, createSignal, type Signal } from "solid-js";

import type { createRefresh } from "./hooks";
import { EMPTY, type Selection } from "./selection";
import type { JobTable, Row } from "./table";

/** `held` is a selection the window keeps for the list, so one built again starts from it. */
export function createSelected(table: JobTable, refresh: ReturnType<typeof createRefresh>, held?: Signal<Selection>) {
  const [selection, setSelection] = held ?? createSignal<Selection>(EMPTY);
  const selected: Accessor<Row[]> = createMemo(() => (refresh.revision(), [...selection().selected].flatMap((id) => table.row(id) ?? [])));
  return { selection, setSelection, selected };
}

export type SelectedJobs = ReturnType<typeof createSelected>;
