// What can be done to the selected jobs, as pure rules over their rows
// (FEATURES §5 "Job list").

import { isWithinCap, OVER_CAP_TEXT } from "./byId";
import { applicable, type Command } from "./commands";
import type { Row } from "./table";

/** A job-list action: an engine command or one the window runs itself. */
export type JobAction = Command | "open" | "reveal" | "copy" | "edit" | "addChecksum" | "moveTop" | "moveBottom" | "moveToQueue" | "cancel" | "remove";

/** What the window does without the engine: files, and the clipboard. */
const LOCAL_ACTIONS: ReadonlySet<JobAction> = new Set(["open", "reveal", "copy"]);

export function isEngineAction(action: JobAction): boolean {
  return !LOCAL_ACTIONS.has(action);
}

/** While the list is dimmed, only the actions that need no engine remain. */
export function isAvailable(action: JobAction, isDimmed: boolean): boolean {
  return !isDimmed || !isEngineAction(action);
}

/** The actions that read each selected job from the engine, so a selection too large is not offered them (FEATURES F-5.1 "Selection and keyboard"). */
const READING_ACTIONS: ReadonlySet<JobAction> = new Set(["copy", "open", "reveal", "edit", "restart"]);

/** Whether `action` is offered for a selection of `count` jobs; `hint` says why not. */
export function sizeLimit(action: JobAction, count: number): { isDisabled: boolean; hint?: string } {
  const isOver = READING_ACTIONS.has(action) && !isWithinCap(count);
  return isOver ? { isDisabled: true, hint: OVER_CAP_TEXT } : { isDisabled: false };
}

const isComplete = (row: Row) => row.job.state === "complete";

/** Ids of the finished jobs, whose files exist to open and reveal. */
export function finishedIds(rows: readonly Row[]): string[] {
  return rows.filter(isComplete).map((row) => row.job.id);
}

/** Ids of the finished jobs that still own their file: one replaced by another download's is left alone (FEATURES F-4.2). */
export function openableIds(rows: readonly Row[]): string[] {
  return rows.filter((row) => isComplete(row) && row.job.fileReplaced !== true).map((row) => row.job.id);
}

/** Enter and double-click open files when every selected job's file can be opened; otherwise they go to the details. */
export function openOnEnter(rows: readonly Row[]): string[] {
  if (!isWithinCap(rows.length)) {
    return [];
  }
  const openable = openableIds(rows);
  return openable.length === rows.length ? openable : [];
}

export const ACTION_LABELS: Record<JobAction, string> = {
  pause: "Pause",
  resume: "Resume",
  retry: "Retry",
  restart: "Re-download",
  open: "Open",
  reveal: "Reveal",
  copy: "Copy URL",
  edit: "Edit…",
  addChecksum: "Add checksum…",
  moveTop: "Move to top",
  moveBottom: "Move to bottom",
  moveToQueue: "Move to queue",
  cancel: "Cancel…",
  remove: "Remove…",
};

/** A queue the jobs can move to, and those of them not in it already. */
export interface QueueTarget {
  id: string;
  name: string;
  ids: string[];
}

/** A menu item and the jobs it acts on; Move to queue also lists where they can go. */
export interface MenuEntry {
  action: JobAction;
  ids: string[];
  targets?: QueueTarget[];
  /** Listed but not chosen, for the reason in `hint`. */
  isDisabled?: boolean;
  hint?: string;
}

/** A queue the engine has. */
export interface QueueChoice {
  id: string;
  name: string;
}

/** The queues by id and name, as the menu lists them. */
export function queueChoices(names: ReadonlyMap<string, string>): QueueChoice[] {
  return [...names].map(([id, name]) => ({ id, name }));
}

/** Jobs that are not finished, which can be moved and edited. */
export function unfinishedIds(rows: readonly Row[]): string[] {
  return rows.filter((row) => !isComplete(row)).map((row) => row.job.id);
}

/** The jobs **Edit…** opens: the unfinished ones, else a lone finished job, whose category alone can change. */
export function editableIds(rows: readonly Row[]): string[] {
  const unfinished = unfinishedIds(rows);
  return unfinished.length === 0 && rows.length === 1 ? rows.map((row) => row.job.id) : unfinished;
}

/** Every queue, with the jobs not in it; a queue that holds them all is left out. */
export function queueTargets(rows: readonly Row[], queues: readonly QueueChoice[]): QueueTarget[] {
  const movable = rows.filter((row) => !isComplete(row));
  const targets = queues.map((queue) => ({ ...queue, ids: movable.filter((row) => row.job.queue !== queue.id).map((row) => row.job.id) }));
  return targets.filter((target) => target.ids.length > 0);
}

/**
 * The context menu's groups in the spec's order (FEATURES §5 "Context menu").
 * An action is listed when it applies to at least one selected job; the
 * others are left out, not disabled. While dimmed, engine actions are left out too.
 */
export function menuGroups(rows: readonly Row[], isDimmed = false, queues: readonly QueueChoice[] = []): MenuEntry[][] {
  const finished = finishedIds(rows);
  const openable = openableIds(rows);
  const unfinished = unfinishedIds(rows);
  const targets = queueTargets(rows, queues);
  const groups: MenuEntry[][] = [
    applicable(rows).map(({ command, ids }) => ({ action: command, ids })),
    [
      { action: "open", ids: openable },
      { action: "reveal", ids: openable },
      { action: "copy", ids: rows.map((row) => row.job.id) },
    ],
    [
      { action: "moveToQueue", ids: targets.length > 0 ? unfinished : [], targets },
      { action: "moveTop", ids: unfinished },
      { action: "moveBottom", ids: unfinished },
    ],
    [{ action: "edit", ids: editableIds(rows) }],
    [
      { action: "cancel", ids: unfinished },
      { action: "remove", ids: finished },
    ],
  ];
  const isListed = (entry: MenuEntry) => entry.ids.length > 0 && isAvailable(entry.action, isDimmed);
  const limited = (entry: MenuEntry): MenuEntry => {
    const { isDisabled, hint } = sizeLimit(entry.action, rows.length);
    return isDisabled ? { ...entry, isDisabled, hint: hint ?? "" } : entry;
  };
  return groups.map((group) => group.filter(isListed).map(limited)).filter((group) => group.length > 0);
}
