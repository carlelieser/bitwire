// What header clicks and Space do in the job list (FEATURES §5 "Job list").

import type { Row, Sort, SortKey } from "./table";

export type Command = "pause" | "resume";

const PAUSABLE = new Set(["queued", "waiting", "starting", "resolving", "active", "verifying", "post_processing"]);

/** Ascending, then descending, then back to the default order. */
export function nextSort(current: Sort | null, key: SortKey): Sort | null {
  if (current?.key !== key) {
    return { key, direction: "ascending" };
  }
  return current.direction === "ascending" ? { key, direction: "descending" } : null;
}

/** Space pauses what can be paused; when nothing can, it resumes. */
export function spaceCommand(rows: readonly Row[]): { command: Command; ids: string[] } | undefined {
  const pausable = rows.filter((row) => PAUSABLE.has(row.job.state));
  if (pausable.length > 0) {
    return { command: "pause", ids: pausable.map((row) => row.job.id) };
  }
  const resumable = rows.filter((row) => row.job.state === "paused" || row.job.state === "failed");
  return resumable.length > 0 ? { command: "resume", ids: resumable.map((row) => row.job.id) } : undefined;
}
