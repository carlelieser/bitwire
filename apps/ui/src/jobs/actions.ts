// What can be done to the selected jobs, as pure rules over their rows
// (FEATURES §5 "Job list").

import type { Command } from "./commands";
import type { Row } from "./table";

/** A job-list action: an engine command or one the window runs itself. */
export type JobAction = Command | "open" | "reveal" | "cancel" | "remove";

const isComplete = (row: Row) => row.job.state === "complete";

/** Ids of the finished jobs, whose files exist to open and reveal. */
export function finishedIds(rows: readonly Row[]): string[] {
  return rows.filter(isComplete).map((row) => row.job.id);
}

/** Enter and double-click open files when every selected job is finished; otherwise they go to the details. */
export function openOnEnter(rows: readonly Row[]): string[] {
  const finished = finishedIds(rows);
  return finished.length === rows.length ? finished : [];
}
