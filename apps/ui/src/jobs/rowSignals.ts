// What a job list slot reads from the list on each refresh.

import { type Accessor, createMemo } from "solid-js";

import type { Row } from "./table";

/** Where a slot reads its job: the row held, and whether the job left the list while kept on screen. */
export interface RowSource {
  row: (id: string) => Row | undefined;
  isOutside: (id: string) => boolean;
}

/**
 * A job's row, and whether it has left the list while kept on screen. Each
 * refresh looks both up again, but they notify only when this job's row or
 * membership changed, so a refresh redraws the rows that progressed and no
 * others (10,000 jobs, 100 of them reporting, NFR-P7).
 */
export function createRowSignals(source: RowSource, revision: Accessor<number>, id: Accessor<string>) {
  const row = createMemo((): Row | undefined => (revision(), source.row(id())));
  const isOutside = createMemo(() => (revision(), source.isOutside(id())));
  return { row, isOutside };
}
