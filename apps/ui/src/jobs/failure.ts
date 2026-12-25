// How a failed engine call reads to the person (FEATURES §5 "Messages"); one
// whose connection closed before the answer reads as P-122's warning instead.

import { toasts, type ToastQueue } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import { type Command, send } from "./commands";
import { showSkipped } from "./skipped";
import { type ActionDone, failedActionToast, lostRunToast, type NameOf, showIfAny, unknownOutcomeToast } from "./unknownOutcome";

/** What each command would have done; `restart` is **Re-download** (P-122, P2). */
const DONE: Readonly<Record<Command, ActionDone>> = { pause: "paused", resume: "resumed", retry: "retried", restart: "redownloaded" };

/** Sends the command; a failure shows as a toast, naming the one job by `nameOf` when its outcome is unknown. */
export function commandRunner(api: EngineApi, queue: ToastQueue = toasts, nameOf?: NameOf) {
  return (command: Command, ids: string[]) => {
    const done = DONE[command];
    send(api, { command, ids })
      .then((result) => {
        showSkipped(queue, command, result, ids.length);
        showIfAny(queue, lostRunToast(result.lost, { done, nameOf }));
      })
      .catch((error: unknown) => queue.show(failedActionToast(error, { done, ids, nameOf }) ?? { message: refusalText(command, ids, error) }));
  };
}

/** Why the engine refused `command` on `ids`. */
function refusalText(command: Command, ids: string[], error: unknown): string {
  const what = ids.length === 1 ? "the download" : `${ids.length} downloads`;
  return `Bitwire couldn't ${command} ${what}: ${reasonOf(error)}`;
}

/**
 * As [`commandRunner`] for a command a question waits on: answers why the engine refused it, for the question to show, and leaves the
 * toast to a call whose outcome is unknown (P-122) and to the jobs it skipped.
 */
export function heldCommandRunner(api: EngineApi, queue: ToastQueue = toasts, nameOf?: NameOf) {
  return async (command: Command, ids: string[]): Promise<string | undefined> => {
    const done = DONE[command];
    try {
      const result = await send(api, { command, ids });
      showSkipped(queue, command, result, ids.length);
      showIfAny(queue, lostRunToast(result.lost, { done, nameOf }));
      return undefined;
    } catch (error) {
      const unknown = failedActionToast(error, { done, ids, nameOf });
      if (unknown !== undefined) {
        queue.show(unknown);
        return undefined;
      }
      return refusalText(command, ids, error);
    }
  };
}

/** Resumes every paused download, wherever it is listed; a failure shows as a toast. */
export function resumeAllRunner(api: EngineApi, queue: ToastQueue = toasts) {
  return () =>
    api
      .jobResume({ filter: { state: "paused" } })
      .then((result) => showSkipped(queue, "resume", result, (result.changedCount ?? 0) + (result.skippedCount ?? 0)))
      .catch((error: unknown) => queue.show(unknownOutcomeToast(error, { ids: [] }) ?? { message: `Bitwire couldn't resume the downloads: ${reasonOf(error)}` }));
}
