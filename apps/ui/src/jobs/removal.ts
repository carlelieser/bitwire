// Cancelling and removing jobs: the question to ask and what to send
// (FEATURES §5.1 "Confirmation dialogs").

import type { ConfirmCheck } from "../components";
import { message } from "../i18n";
import type { JobRemoveParams } from "../engine/rpc.gen";
import { formatSize, type SizeBase } from "./format";
import type { Row } from "./table";

export interface RemovalPlan {
  /** Complete: their files stay or go to the Trash. */
  finished: readonly Row[];
  /** Everything else: cancelled, with partial data kept or deleted. */
  unfinished: readonly Row[];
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

function cancelCheck(): ConfirmCheck {
  return { id: DATA_CHECK, label: message("jobs-removal-cancel-check"), isOn: true };
}

/** Whether the job's file is its own to trash: another download replaced the file of a replaced job, and the engine leaves it alone. */
export function isTrashable(row: Row): boolean {
  return row.job.fileReplaced !== true;
}

function trashChecks(finished: readonly Row[]): ConfirmCheck[] {
  const files = finished.filter(isTrashable).length;
  if (files === 0) {
    return [];
  }
  const label = files === finished.length ? message("jobs-removal-move-file") : message("jobs-removal-move-files", { files, total: finished.length });
  return [{ id: TRASH_CHECK, label, isOn: false }];
}

function replacedNote(finished: readonly Row[]): string {
  const replaced = finished.length - finished.filter(isTrashable).length;
  if (replaced === 0) {
    return "";
  }
  if (replaced === finished.length) {
    return finished.length === 1 ? message("jobs-removal-replaced-one") : message("jobs-removal-replaced-many");
  }
  return message("jobs-removal-replaced-some", { count: replaced });
}

export function planRemoval(rows: readonly Row[]): RemovalPlan {
  return {
    finished: rows.filter((row) => row.job.state === "complete"),
    unfinished: rows.filter((row) => row.job.state !== "complete"),
  };
}

function downloads(rows: readonly Row[]): string {
  return rows.length === 1 ? (rows[0] as Row).job.name : `${rows.length} downloads`;
}

export function removalDialog(plan: RemovalPlan, base: SizeBase): RemovalDialog {
  const { finished, unfinished } = plan;
  if (finished.length === 0) {
    const received = unfinished.reduce((sum, row) => sum + row.job.completedBytes, 0);
    return {
      title: message("jobs-removal-cancel-title", { what: downloads(unfinished) }),
      body: message("jobs-removal-cancel-body", { size: formatSize(received, base) }),
      keep: message("jobs-removal-keep-downloading"),
      confirm: message("jobs-removal-cancel-confirm"),
      checks: [cancelCheck()],
    };
  }
  if (unfinished.length === 0) {
    const note = replacedNote(finished);
    return {
      title: message("jobs-removal-title", { what: downloads(finished) }),
      body: note === "" ? message("jobs-removal-body-no-note") : message("jobs-removal-body", { replacedNote: note }),
      keep: message("jobs-removal-keep"),
      confirm: message("jobs-removal-confirm"),
      checks: trashChecks(finished),
    };
  }
  return {
    title: message("jobs-removal-title-count", { count: finished.length + unfinished.length }),
    body: message("jobs-removal-body-mixed", { count: unfinished.length }),
    keep: message("jobs-removal-keep"),
    confirm: message("jobs-removal-confirm"),
    checks: [cancelCheck(), ...trashChecks(finished)],
  };
}

export interface RemovalRequest {
  isFinished: boolean;
  params: JobRemoveParams;
}

/** One call per kind: the engine takes one delete choice per call, and `expect` keeps a job that changed group since the dialog. */
export function removalRequests(plan: RemovalPlan, checked: ReadonlySet<string>): RemovalRequest[] {
  const request = (rows: readonly Row[], isFinished: boolean): RemovalRequest => ({
    isFinished,
    params: { ids: rows.map((row) => row.job.id), deleteData: checked.has(isFinished ? TRASH_CHECK : DATA_CHECK), expect: isFinished ? "finished" : "unfinished" },
  });
  return [request(plan.unfinished, false), request(plan.finished, true)].filter((one) => (one.params.ids ?? []).length > 0);
}

export function removalToast(count: number, trashed: number): string | undefined {
  if (count === 0) {
    return undefined;
  }
  const removed = count === 1 ? message("jobs-removed-one") : message("jobs-removed-many", { count });
  const moved = trashed === 1 ? message("jobs-moved-one") : message("jobs-moved-many", { count: trashed });
  if (trashed === 0) {
    return removed;
  }
  return trashed === count ? moved : `${removed} ${moved}`;
}

/** The toast after a Cancel: none unless the disk kept some partial data, which Undo can bring back with its job (FEATURES §5.1). */
export function cancelToast(count: number, kept: number): string | undefined {
  if (kept === 0) {
    return undefined;
  }
  const canceled = count === 1 ? message("jobs-canceled-one") : message("jobs-canceled-many", { count });
  const stayed = kept === 1 ? message("jobs-stayed-one") : message("jobs-stayed-many", { count: kept });
  return `${canceled} ${stayed}`;
}

export function keptNote(kept: number): string {
  if (kept === 0) {
    return "";
  }
  return kept === 1 ? message("jobs-kept-one") : message("jobs-kept-many", { count: kept });
}
