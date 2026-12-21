// What can be done to the selected jobs, as pure rules over their rows
// (FEATURES §5 "Job list").

import { applicable, type Command } from "./commands";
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

export const ACTION_LABELS: Record<JobAction, string> = {
  pause: "Pause",
  resume: "Resume",
  retry: "Retry",
  restart: "Re-download",
  open: "Open",
  reveal: "Reveal",
  cancel: "Cancel…",
  remove: "Remove…",
};

/** A menu item and the jobs it acts on. */
export interface MenuEntry {
  action: JobAction;
  ids: string[];
}

/**
 * The context menu's groups in the spec's order (FEATURES §5 "Context menu").
 * An action is listed when it applies to at least one selected job; the
 * others are left out, not disabled.
 */
export function menuGroups(rows: readonly Row[]): MenuEntry[][] {
  const finished = finishedIds(rows);
  const unfinished = rows.filter((row) => !isComplete(row)).map((row) => row.job.id);
  const groups: MenuEntry[][] = [
    applicable(rows).map(({ command, ids }) => ({ action: command, ids })),
    [
      { action: "open", ids: finished },
      { action: "reveal", ids: finished },
    ],
    [
      { action: "cancel", ids: unfinished },
      { action: "remove", ids: finished },
    ],
  ];
  return groups.map((group) => group.filter((entry) => entry.ids.length > 0)).filter((group) => group.length > 0);
}
