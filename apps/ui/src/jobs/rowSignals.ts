import { type Accessor, createMemo } from "solid-js";

import type { JobTable, Row } from "./table";

// Notify only when this job's row or membership changed, so a refresh redraws
// only the rows that progressed.
export function createRowSignals(table: Pick<JobTable, "row" | "isMember">, revision: Accessor<number>, id: Accessor<string>) {
  const row = createMemo((): Row | undefined => (revision(), table.row(id())));
  const isOutside = createMemo(() => (revision(), !table.isMember(id())));
  return { row, isOutside };
}
