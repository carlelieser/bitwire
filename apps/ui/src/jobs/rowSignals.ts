// What a job list slot reads from the table on each refresh.

import { type Accessor, createMemo } from "solid-js";

import type { JobTable, Row } from "./table";

/**
 * A job's row, and whether it has left the view while kept on screen. Each
 * refresh looks both up again, but they notify only when this job's row or
 * membership changed, so a refresh redraws the rows that progressed and no
 * others (10,000 jobs, 100 of them reporting, NFR-P7).
 */
export function createRowSignals(table: Pick<JobTable, "row" | "isMember">, revision: Accessor<number>, id: Accessor<string>) {
  const row = createMemo((): Row | undefined => (revision(), table.row(id())));
  const isOutside = createMemo(() => (revision(), !table.isMember(id())));
  return { row, isOutside };
}
