// Calls the window makes beyond engine commands; a failure shows as a toast
// (FEATURES §5 "Messages").

import { toasts, type ToastQueue } from "../components/toasts";
import { message } from "../i18n";
import type { EngineApi, JobMoveParams, JobsResult } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import { reasonOf } from "../engine/errors";
import { allGoneText, isWithinCap, readFailedText, showOverCap } from "./byId";
import type { JobReader } from "./reader";
import { cancelToast, keptNote, type RemovalPlan, removalRequests, removalToast } from "./removal";
import { chunks, removeChunked, type Sent, sendRuns } from "./chunked";
import { showSkipped } from "./skipped";
import { removedToast } from "./undo";
import { failedActionToast, lostRunToast, type NameOf, showIfAny } from "./unknownOutcome";

export type FileAction = "open" | "reveal";

export function fileRunner(shell: Shell, queue: ToastQueue = toasts) {
  return async (action: FileAction, ids: readonly string[]) => {
    const call = action === "open" ? shell.openJobFile : shell.revealJobFile;
    const results = await Promise.allSettled(ids.map((id) => call(id)));
    const failures = results.filter((result): result is PromiseRejectedResult => result.status === "rejected");
    const first = failures[0];
    if (first === undefined) {
      return;
    }
    const what = ids.length === 1 ? message("jobs-file-one") : message("jobs-file-count", { failures: failures.length, total: ids.length });
    queue.show({ message: message("jobs-file-action-failed", { action, what, reason: reasonOf(first.reason) }) });
  };
}

export function fileReader(reader: Pick<JobReader, "existing">, shell: Shell, queue: ToastQueue = toasts) {
  const file = fileRunner(shell, queue);
  return async (action: FileAction, ids: readonly string[]) => {
    if (!isWithinCap(ids.length)) {
      showOverCap(queue);
      return;
    }
    try {
      const existing = await reader.existing(ids);
      if (existing.length === 0) {
        queue.show({ message: allGoneText(action) });
        return;
      }
      await file(action, existing);
    } catch (error) {
      queue.show({ message: readFailedText(action, ids.length, error) });
    }
  };
}

/** Resolves to the first refusal, for the dialog to show; an unknown outcome is a toast, not a refusal. */
export function removalRunner(api: EngineApi, queue: ToastQueue = toasts) {
  return async (plan: RemovalPlan, checked: ReadonlySet<string>): Promise<string | undefined> => {
    let refusal: string | undefined;
    for (const { isFinished, params } of removalRequests(plan, checked)) {
      try {
        const result = await removeChunked(api, params);
        const count = result.removedCount ?? 0;
        const kept = result.dataKeptCount ?? result.dataKept?.length ?? 0;
        const removed = removalToast(count, result.trashedCount ?? 0);
        const note = keptNote(kept);
        const message = isFinished ? removed && (note === "" ? removed : `${removed} ${note}`) : cancelToast(count, kept);
        if (message !== undefined) {
          queue.show(removedToast(api, message, result.undo, queue));
        }
        showSkipped(queue, isFinished ? "remove" : "cancel", result, params.ids?.length ?? 0);
        showIfAny(queue, lostRunToast(result.lost, { done: "removed", nameOf: namesIn(plan) }));
      } catch (error) {
        const count = params.ids?.length ?? 0;
        const unknown = failedActionToast(error, { done: "removed", ids: params.ids ?? [], nameOf: namesIn(plan) });
        if (unknown === undefined) {
          refusal ??= message("jobs-removal-failed", { verb: isFinished ? "remove" : "cancel", count, reason: reasonOf(error) });
        } else {
          queue.show(unknown);
        }
      }
    }
    return refusal;
  };
}

function namesIn(plan: RemovalPlan): NameOf {
  const names = new Map([...plan.finished, ...plan.unfinished].map((row) => [row.job.id, row.job.name]));
  return (id) => names.get(id);
}

export type MoveAction = "moveTop" | "moveBottom" | "moveToQueue";

export function moveParams(action: MoveAction, ids: string[], queue?: string): JobMoveParams {
  switch (action) {
    case "moveTop":
      return { ids, to: "top" };
    case "moveBottom":
      return { ids, to: "bottom" };
    case "moveToQueue":
      return { ids, ...(queue === undefined ? {} : { queue }) };
  }
}

export interface MoveReport {
  queue?: ToastQueue;
  nameOf?: NameOf | undefined;
}

/** Split into runs when one call takes too few ids; to the top, the last run goes first so the runs keep their order. */
export async function sendMove(api: EngineApi, params: JobMoveParams, report: MoveReport = {}): Promise<void> {
  const queue = report.queue ?? toasts;
  try {
    const ids = params.ids ?? [];
    const runs = params.ids === undefined ? [] : chunks(ids);
    const ordered = params.to === "top" ? runs.reverse() : runs;
    const moved: Sent<JobsResult> = runs.length === 0 ? await api.jobMove(params) : await sendRuns(ordered, (run) => api.jobMove({ ...params, ids: run }));
    showSkipped(queue, "move", moved, ids.length);
    showIfAny(queue, lostRunToast(moved.lost, { done: "moved", nameOf: report.nameOf }));
  } catch (error) {
    const count = params.ids?.length ?? 0;
    const unknown = failedActionToast(error, { done: "moved", ids: params.ids ?? [], nameOf: report.nameOf });
    queue.show(unknown ?? { message: message("jobs-move-failed", { count, reason: reasonOf(error) }) });
  }
}

export function moveRunner(api: EngineApi, report: MoveReport = {}) {
  return (action: MoveAction, ids: string[], target?: string) => sendMove(api, moveParams(action, ids, target), report);
}
