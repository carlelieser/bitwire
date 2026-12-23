// Cancelling and removing jobs: the question to ask and what to send
// (FEATURES §5.1 "Confirmation dialogs").

import type { ConfirmCheck } from "../components";
import type { JobRemoveParams } from "../engine/rpc.gen";
import { formatSize, type SizeBase } from "./format";
import type { Row } from "./table";

/** The jobs to remove, by whether they are done. */
export interface RemovalPlan {
  /** Complete: their files stay or go to the Trash. */
  finished: readonly Row[];
  /** Everything else: cancelled, with partial data kept or deleted. */
  unfinished: readonly Row[];
  /** How many of them are selected jobs the list no longer matches, shown marked. */
  outside: number;
}

export interface RemovalDialog {
  title: string;
  body: string;
  keep: string;
  confirm: string;
  checks: ConfirmCheck[];
}

export const DATA_CHECK = "data";
export const TRASH_CHECK = "trash";

/** Counts in the dialog's words, grouped as the system writes numbers: "1,500 downloads". */
const counted = new Intl.NumberFormat();
const n = (count: number) => counted.format(count);

const CANCEL_CHECK: ConfirmCheck = { id: DATA_CHECK, label: "Delete downloaded data", isOn: true };

/** Whether the job's file is its own to trash: another download replaced the file of a replaced job, and the engine leaves it alone. */
export function isTrashable(row: Row): boolean {
  return row.job.fileReplaced !== true;
}

/** The Trash check for `finished` jobs, none when no file of theirs can go; with some replaced, it says how many it applies to. */
function trashChecks(finished: readonly Row[]): ConfirmCheck[] {
  const files = finished.filter(isTrashable).length;
  if (files === 0) {
    return [];
  }
  const label = files === finished.length ? "Move the file to the Trash" : `Move ${n(files)} of ${n(finished.length)} files to the Trash`;
  return [{ id: TRASH_CHECK, label, isOn: false }];
}

/** What the dialog says of finished jobs whose files another download replaced, which stay as they are. */
function replacedNote(finished: readonly Row[]): string {
  const replaced = finished.length - finished.filter(isTrashable).length;
  if (replaced === 0) {
    return "";
  }
  if (replaced === finished.length) {
    return finished.length === 1 ? " Another download replaced this file, so it is left alone." : " Other downloads replaced these files, so they are left alone.";
  }
  return ` ${n(replaced)} of them were replaced by other downloads and are left alone.`;
}

export function planRemoval(rows: readonly Row[], isOutside: (id: string) => boolean = () => false): RemovalPlan {
  return {
    finished: rows.filter((row) => row.job.state === "complete"),
    unfinished: rows.filter((row) => row.job.state !== "complete"),
    outside: rows.filter((row) => isOutside(row.job.id)).length,
  };
}

/** What the dialog says of jobs it acts on that the list no longer matches, so none is removed unseen. */
function outsideNote(plan: RemovalPlan): string {
  const all = plan.finished.length + plan.unfinished.length;
  if (plan.outside === 0) {
    return "";
  }
  if (plan.outside === all) {
    return all === 1 ? " It no longer matches this list." : " None of them matches this list any more.";
  }
  const matching = all - plan.outside;
  return ` ${n(matching)} ${matching === 1 ? "matches" : "match"} this list and ${n(plan.outside)} ${plan.outside === 1 ? "does" : "do"} not.`;
}

function downloads(rows: readonly Row[]): string {
  return rows.length === 1 ? (rows[0] as Row).job.name : `${n(rows.length)} downloads`;
}

/** Only unfinished jobs: Cancel. Only finished: Remove. Both: Remove, saying what is cancelled. Any the list no longer matches are counted. */
export function removalDialog(plan: RemovalPlan, base: SizeBase): RemovalDialog {
  const dialog = plainDialog(plan, base);
  return { ...dialog, body: `${dialog.body}${outsideNote(plan)}` };
}

function plainDialog(plan: RemovalPlan, base: SizeBase): RemovalDialog {
  const { finished, unfinished } = plan;
  if (finished.length === 0) {
    const received = unfinished.reduce((sum, row) => sum + row.job.completedBytes, 0);
    return {
      title: `Cancel ${downloads(unfinished)}?`,
      body: `${formatSize(received, base)} downloaded so far.`,
      keep: "Keep downloading",
      confirm: "Cancel download",
      checks: [CANCEL_CHECK],
    };
  }
  if (unfinished.length === 0) {
    return {
      title: `Remove ${downloads(finished)} from the list?`,
      body: `The file stays on disk unless you choose otherwise.${replacedNote(finished)}`,
      keep: "Keep",
      confirm: "Remove",
      checks: trashChecks(finished),
    };
  }
  return {
    title: `Remove ${n(finished.length + unfinished.length)} downloads?`,
    body: unfinishedNote(unfinished.length),
    keep: "Keep",
    confirm: "Remove",
    checks: [CANCEL_CHECK, ...trashChecks(finished)],
  };
}

/** Every job not complete is cancelled, paused, queued, or failed as much as downloading, so the dialog says "not finished" of them all. */
function unfinishedNote(count: number): string {
  return count === 1 ? "1 isn't finished and will be cancelled." : `${n(count)} aren't finished and will be cancelled.`;
}

/** One engine call. */
export interface RemovalRequest {
  isFinished: boolean;
  params: JobRemoveParams;
}

/** One call for each kind, since the engine takes one choice per call. */
export function removalRequests(plan: RemovalPlan, checked: ReadonlySet<string>): RemovalRequest[] {
  const request = (rows: readonly Row[], isFinished: boolean): RemovalRequest => ({
    isFinished,
    params: { ids: rows.map((row) => row.job.id), deleteData: checked.has(isFinished ? TRASH_CHECK : DATA_CHECK) },
  });
  return [request(plan.unfinished, false), request(plan.finished, true)].filter((one) => (one.params.ids ?? []).length > 0);
}

/** What shows after finished jobs left the list, `trashed` of whose files went to the Trash; cancelling shows nothing. */
export function removalToast(count: number, trashed: number): string | undefined {
  if (count === 0) {
    return undefined;
  }
  const removed = count === 1 ? "Removed 1 download." : `Removed ${count} downloads.`;
  const moved = trashed === 1 ? "Moved 1 file to the Trash." : `Moved ${trashed} files to the Trash.`;
  if (trashed === 0) {
    return removed;
  }
  return trashed === count ? moved : `${removed} ${moved}`;
}
