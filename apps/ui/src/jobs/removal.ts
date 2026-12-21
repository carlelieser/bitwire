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

const CANCEL_CHECK: ConfirmCheck = { id: DATA_CHECK, label: "Delete downloaded data", isOn: true };
const TRASH: ConfirmCheck = { id: TRASH_CHECK, label: "Move the file to the Trash", isOn: false };

export function planRemoval(rows: readonly Row[]): RemovalPlan {
  return {
    finished: rows.filter((row) => row.job.state === "complete"),
    unfinished: rows.filter((row) => row.job.state !== "complete"),
  };
}

function downloads(rows: readonly Row[]): string {
  return rows.length === 1 ? (rows[0] as Row).job.name : `${rows.length} downloads`;
}

/** Only unfinished jobs: Cancel. Only finished: Remove. Both: Remove, saying what is cancelled. */
export function removalDialog(plan: RemovalPlan, base: SizeBase): RemovalDialog {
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
      body: "The file stays on disk unless you choose otherwise.",
      keep: "Keep",
      confirm: "Remove",
      checks: [TRASH],
    };
  }
  return {
    title: `Remove ${finished.length + unfinished.length} downloads?`,
    body: `${unfinished.length} are still downloading and will be cancelled.`,
    keep: "Keep",
    confirm: "Remove",
    checks: [CANCEL_CHECK, TRASH],
  };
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

/** What shows after finished jobs left the list; cancelling shows nothing. */
export function removalToast(count: number, isTrashed: boolean): string | undefined {
  if (count === 0) {
    return undefined;
  }
  if (isTrashed) {
    return count === 1 ? "Moved 1 file to the Trash." : `Moved ${count} files to the Trash.`;
  }
  return count === 1 ? "Removed 1 download." : `Removed ${count} downloads.`;
}
