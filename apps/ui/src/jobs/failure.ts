// How a failed engine call reads to the person (FEATURES §5 "Messages"); one
// whose connection closed before the answer reads as P-122's warning instead.

import { toasts, type ToastQueue } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import { type Command, send } from "./commands";
import { showSkipped } from "./skipped";
import { type ActionDone, type NameOf, unknownOutcomeToast } from "./unknownOutcome";

/** What each command would have done; a restart has no words of its own (P-122). */
const DONE: Readonly<Record<Command, ActionDone | undefined>> = { pause: "paused", resume: "resumed", retry: "retried", restart: undefined };

/** Sends the command; a failure shows as a toast, naming the one job by `nameOf` when its outcome is unknown. */
export function commandRunner(api: EngineApi, queue: ToastQueue = toasts, nameOf?: NameOf) {
  return (command: Command, ids: string[]) => {
    const what = ids.length === 1 ? "the download" : `${ids.length} downloads`;
    send(api, { command, ids })
      .then((result) => showSkipped(queue, command, result, ids.length))
      .catch((error: unknown) =>
        queue.show(unknownOutcomeToast(error, { done: DONE[command], ids, nameOf }) ?? { message: `Bitwire couldn't ${command} ${what}: ${reasonOf(error)}` }),
      );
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
