// What the Progress column and the detail pane say about how far a job is
// (FEATURES §5 "Job list"): while verifying, the bar tracks the hashing.

import { formatSize, percent, type SizeBase } from "./format";
import { message } from "../i18n";
import type { Row } from "./table";

export interface ShownProgress {
  /** Whole percent for the bar; none draws it indeterminate. */
  value: number | undefined;
  label: string;
}

/** Whole percent of the downloaded bytes hashed so far; none until the engine says. */
export function verifiedPercent(row: Pick<Row, "job" | "verifiedBytes">): number | undefined {
  const { completedBytes } = row.job;
  if (row.verifiedBytes === undefined || completedBytes <= 0) {
    return undefined;
  }
  return Math.min(100, Math.floor((row.verifiedBytes / completedBytes) * 100));
}

export function shownProgress(row: Pick<Row, "job" | "verifiedBytes">, base: SizeBase): ShownProgress {
  if (row.job.state === "verifying") {
    const value = verifiedPercent(row);
    return { value, label: value === undefined ? message("jobs-format-verifying") : message("jobs-format-verifying-percent", { percent: value }) };
  }
  const value = percent(row.job);
  return { value, label: value === undefined ? formatSize(row.job.completedBytes, base) : `${value}%` };
}
