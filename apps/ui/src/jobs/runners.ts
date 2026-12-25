// Calls the window makes beyond engine commands; a failure shows as a toast
// (FEATURES §5 "Messages").

import { toasts, type ToastQueue } from "../components/toasts";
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

/** Opens or reveals each job's file; one toast tells what could not be done. */
export function fileRunner(shell: Shell, queue: ToastQueue = toasts) {
  return async (action: FileAction, ids: readonly string[]) => {
    const call = action === "open" ? shell.openJobFile : shell.revealJobFile;
    const results = await Promise.allSettled(ids.map((id) => call(id)));
    const failures = results.filter((result): result is PromiseRejectedResult => result.status === "rejected");
    const first = failures[0];
    if (first === undefined) {
      return;
    }
    const what = ids.length === 1 ? "the file" : `${failures.length} of ${ids.length} files`;
    queue.show({ message: `Bitwire couldn't ${action} ${what}: ${reasonOf(first.reason)}` });
  };
}

/** Opens or reveals the files of the jobs that still exist, asked of the reader; says so when none do, and when too many are selected. */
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

/**
 * Cancels the unfinished jobs and removes the finished ones as the person chose. Answers why the engine refused the first call it refused, for the
 * question to show; a call whose outcome is unknown shows its P-122 warning as a toast and is no refusal.
 */
export function removalRunner(api: EngineApi, queue: ToastQueue = toasts) {
  return async (plan: RemovalPlan, checked: ReadonlySet<string>): Promise<string | undefined> => {
    let refusal: string | undefined;
    for (const { isFinished, params } of removalRequests(plan, checked)) {
      try {
        const result = await removeChunked(api, params);
        const count = result.removedCount ?? 0;
        const kept = result.dataKeptCount ?? result.dataKept?.length ?? 0;
        const removed = removalToast(count, result.trashedCount ?? 0);
        const message = isFinished ? removed && removed + keptNote(kept) : cancelToast(count, kept);
        if (message !== undefined) {
          queue.show(removedToast(api, message, result.undo, queue));
        }
        showSkipped(queue, isFinished ? "remove" : "cancel", result, params.ids?.length ?? 0);
        showIfAny(queue, lostRunToast(result.lost, { done: "removed", nameOf: namesIn(plan) }));
      } catch (error) {
        const count = params.ids?.length ?? 0;
        const what = count === 1 ? "the download" : `${count} downloads`;
        const unknown = failedActionToast(error, { done: "removed", ids: params.ids ?? [], nameOf: namesIn(plan) });
        if (unknown === undefined) {
          refusal ??= `Bitwire couldn't ${isFinished ? "remove" : "cancel"} ${what}: ${reasonOf(error)}`;
        } else {
          queue.show(unknown);
        }
      }
    }
    return refusal;
  };
}

/** The names of the jobs a removal is about, by id. */
function namesIn(plan: RemovalPlan): NameOf {
  const names = new Map([...plan.finished, ...plan.unfinished].map((row) => [row.job.id, row.job.name]));
  return (id) => names.get(id);
}

export type MoveAction = "moveTop" | "moveBottom" | "moveToQueue";

/** What `job.move` is asked for each way of moving; a queue move needs the queue. */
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

/** Where a move tells of a failure, and the names of the jobs it moves, for one whose outcome is unknown. */
export interface MoveReport {
  queue?: ToastQueue;
  nameOf?: NameOf | undefined;
}

/** Sends `job.move`, in several calls when one takes too few ids: to the top, the last run goes first, so the runs keep their order; a refusal shows as a toast. */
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
    const what = count === 1 ? "the download" : `${count} downloads`;
    const unknown = failedActionToast(error, { done: "moved", ids: params.ids ?? [], nameOf: report.nameOf });
    queue.show(unknown ?? { message: `Bitwire couldn't move ${what}: ${reasonOf(error)}` });
  }
}

/** Moves the jobs; a failure shows as a toast. */
export function moveRunner(api: EngineApi, report: MoveReport = {}) {
  return (action: MoveAction, ids: string[], target?: string) => sendMove(api, moveParams(action, ids, target), report);
}
