// What a selection's jobs add up to (FEATURES §5 "Two or more jobs selected").

import type { JobView } from "../engine/rpc.gen";

export type SizedJob = Pick<JobView, "totalBytes" | "completedBytes">;

export interface SelectionTotals {
  completedBytes: number;
  totalBytes: number;
}

/** A job of unknown size adds its bytes done to neither total, so the done total never passes the total. */
export function selectionTotals(jobs: Iterable<SizedJob>): SelectionTotals {
  const totals: SelectionTotals = { completedBytes: 0, totalBytes: 0 };
  for (const { totalBytes, completedBytes } of jobs) {
    if (totalBytes !== undefined) {
      totals.totalBytes += totalBytes;
      totals.completedBytes += completedBytes;
    }
  }
  return totals;
}
