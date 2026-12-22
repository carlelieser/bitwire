// Calls the window makes beyond engine commands; a failure shows as a toast
// (FEATURES §5 "Messages").

import { toasts, type ToastQueue } from "../components/toasts";
import type { EngineApi, JobMoveParams } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import { reasonOf } from "../engine/errors";
import { isTrashable, type RemovalPlan, removalRequests, removalToast } from "./removal";
import { removedToast } from "./undo";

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

/** How many of the removed jobs had a file that went to the Trash. */
function trashedCount(plan: RemovalPlan, removed: readonly string[], isTrashing: boolean): number {
  const replaced = new Set(plan.finished.filter((row) => !isTrashable(row)).map((row) => row.job.id));
  return isTrashing ? removed.filter((id) => !replaced.has(id)).length : 0;
}

/** Cancels the unfinished jobs and removes the finished ones as the person chose. */
export function removalRunner(api: EngineApi, queue: ToastQueue = toasts) {
  return async (plan: RemovalPlan, checked: ReadonlySet<string>) => {
    for (const { isFinished, params } of removalRequests(plan, checked)) {
      try {
        const { removed, undo } = await api.jobRemove(params);
        const message = isFinished ? removalToast(removed.length, trashedCount(plan, removed, params.deleteData === true)) : undefined;
        if (message !== undefined) {
          queue.show(removedToast(api, message, undo, queue));
        }
      } catch (error) {
        const count = params.ids?.length ?? 0;
        const what = count === 1 ? "the download" : `${count} downloads`;
        queue.show({ message: `Bitwire couldn't ${isFinished ? "remove" : "cancel"} ${what}: ${reasonOf(error)}` });
      }
    }
  };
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

/** Sends `job.move`; a refusal shows as a toast. */
export async function sendMove(api: EngineApi, params: JobMoveParams, queue: ToastQueue = toasts): Promise<void> {
  try {
    await api.jobMove(params);
  } catch (error) {
    const count = params.ids?.length ?? 0;
    const what = count === 1 ? "the download" : `${count} downloads`;
    queue.show({ message: `Bitwire couldn't move ${what}: ${reasonOf(error)}` });
  }
}

/** Moves the jobs; a failure shows as a toast. */
export function moveRunner(api: EngineApi, queue: ToastQueue = toasts) {
  return (action: MoveAction, ids: string[], target?: string) => sendMove(api, moveParams(action, ids, target), queue);
}
