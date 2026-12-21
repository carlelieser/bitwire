// Calls the window makes beyond engine commands; a failure shows as a toast
// (FEATURES §5 "Messages").

import { toasts, type ToastQueue } from "../components/toasts";
import type { Shell } from "../shell";
import { describe } from "./failure";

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
    queue.show({ message: `Bitwire couldn't ${action} ${what}: ${describe(first.reason)}` });
  };
}
