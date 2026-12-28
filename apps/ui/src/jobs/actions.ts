import { isWithinCap, overCapText } from "./byId";
import { message } from "../i18n";
import { applicable, type Command } from "./commands";
import type { Row } from "./table";

export type JobAction = Command | "open" | "reveal" | "copy" | "edit" | "addChecksum" | "moveTop" | "moveBottom" | "moveToQueue" | "cancel" | "remove";

const LOCAL_ACTIONS: ReadonlySet<JobAction> = new Set(["open", "reveal", "copy"]);

export function isEngineAction(action: JobAction): boolean {
  return !LOCAL_ACTIONS.has(action);
}

export function isAvailable(action: JobAction, isDimmed: boolean): boolean {
  return !isDimmed || !isEngineAction(action);
}

/** The actions that read each selected job from the engine, so a selection too large is not offered them (FEATURES "Selection and keyboard"). */
const READING_ACTIONS: ReadonlySet<JobAction> = new Set(["copy", "open", "reveal", "edit", "restart"]);

export function sizeLimit(action: JobAction, count: number): { isDisabled: boolean; hint?: string } {
  const isOver = READING_ACTIONS.has(action) && !isWithinCap(count);
  return isOver ? { isDisabled: true, hint: overCapText() } : { isDisabled: false };
}

const isComplete = (row: Row) => row.job.state === "complete";

export function finishedIds(rows: readonly Row[]): string[] {
  return rows.filter(isComplete).map((row) => row.job.id);
}

/** Ids of the finished jobs that still own their file: one replaced by another download's is left alone. */
export function openableIds(rows: readonly Row[]): string[] {
  return rows.filter((row) => isComplete(row) && row.job.fileReplaced !== true).map((row) => row.job.id);
}

/** Enter and double-click open files when every selected job's file can be opened; otherwise they go to the details. */
export function openOnEnter(rows: readonly Row[]): string[] {
  const openable = openableIds(rows);
  return openable.length === rows.length ? openable : [];
}

const ACTION_LABEL_IDS: Record<JobAction, string> = {
  pause: "jobs-action-pause",
  resume: "jobs-action-resume",
  retry: "jobs-action-retry",
  restart: "jobs-action-redownload",
  open: "jobs-action-open",
  reveal: "jobs-action-reveal",
  copy: "jobs-action-copy",
  edit: "jobs-action-edit",
  addChecksum: "jobs-action-add-checksum",
  moveTop: "jobs-action-move-top",
  moveBottom: "jobs-action-move-bottom",
  moveToQueue: "jobs-action-move-to-queue",
  cancel: "jobs-action-cancel",
  remove: "jobs-action-remove",
};

export function actionLabel(action: JobAction): string {
  return message(ACTION_LABEL_IDS[action]);
}

export interface QueueTarget {
  id: string;
  name: string;
  ids: string[];
}

export interface MenuEntry {
  action: JobAction;
  ids: string[];
  targets?: QueueTarget[];
  /** Listed but not chosen, for the reason in `hint`. */
  isDisabled?: boolean;
  hint?: string;
}

export interface QueueChoice {
  id: string;
  name: string;
}

export function queueChoices(names: ReadonlyMap<string, string>): QueueChoice[] {
  return [...names].map(([id, name]) => ({ id, name }));
}

export function unfinishedIds(rows: readonly Row[]): string[] {
  return rows.filter((row) => !isComplete(row)).map((row) => row.job.id);
}

/** The jobs **Edit…** opens: the unfinished ones, else a lone finished job, whose category alone can change. */
export function editableIds(rows: readonly Row[]): string[] {
  const unfinished = unfinishedIds(rows);
  return unfinished.length === 0 && rows.length === 1 ? rows.map((row) => row.job.id) : unfinished;
}

export function queueTargets(rows: readonly Row[], queues: readonly QueueChoice[]): QueueTarget[] {
  const movable = rows.filter((row) => !isComplete(row));
  const targets = queues.map((queue) => ({ ...queue, ids: movable.filter((row) => row.job.queue !== queue.id).map((row) => row.job.id) }));
  return targets.filter((target) => target.ids.length > 0);
}

/** An action that applies to no selected job is left out, not disabled (FEATURES §5 "Context menu"). */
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
