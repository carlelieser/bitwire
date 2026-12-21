// How a failed engine call reads to the person (FEATURES §5 "Messages").

import { toasts, type ToastQueue } from "../components/toasts";
import type { EngineApi } from "../engine/rpc.gen";
import { type Command, send } from "./commands";

export function describe(error: unknown): string {
  if (typeof error === "string" && error.length > 0) {
    return error;
  }
  return error instanceof Error ? error.message : "the engine gave no reason.";
}

/** Sends the command; a failure shows as a toast. */
export function commandRunner(api: EngineApi, queue: ToastQueue = toasts) {
  return (command: Command, ids: string[]) => {
    const what = ids.length === 1 ? "the download" : `${ids.length} downloads`;
    send(api, { command, ids }).catch((error: unknown) => queue.show({ message: `Bitwire couldn't ${command} ${what}: ${describe(error)}` }));
  };
}
