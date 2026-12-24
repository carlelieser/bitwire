// How a failed engine call reads to the person (FEATURES §5 "Messages").

import { toasts, type ToastQueue } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import { type Command, send } from "./commands";
import { showSkipped } from "./skipped";

/** Sends the command; a failure shows as a toast. */
export function commandRunner(api: EngineApi, queue: ToastQueue = toasts) {
  return (command: Command, ids: string[]) => {
    const what = ids.length === 1 ? "the download" : `${ids.length} downloads`;
    send(api, { command, ids })
      .then((result) => showSkipped(queue, command, result, ids.length))
      .catch((error: unknown) => queue.show({ message: `Bitwire couldn't ${command} ${what}: ${reasonOf(error)}` }));
  };
}

/** Resumes every paused download, wherever it is listed; a failure shows as a toast. */
export function resumeAllRunner(api: EngineApi, queue: ToastQueue = toasts) {
  return () => {
    api
      .jobResume({ filter: { state: "paused" } })
      .then((result) => showSkipped(queue, "resume", result, (result.changedCount ?? 0) + (result.skippedCount ?? 0)))
      .catch((error: unknown) => queue.show({ message: `Bitwire couldn't resume the downloads: ${reasonOf(error)}` }));
  };
}
