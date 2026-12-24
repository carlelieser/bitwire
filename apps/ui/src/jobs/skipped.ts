// What the window says when a command left some of the selection as it was
// (FEATURES §5 "Messages").

import type { ToastQueue } from "../components/toasts";
import type { RefusedBy, SkippedJob, SkipReason } from "../engine/rpc.gen";

/** What a result says of the jobs it skipped. */
export interface Skips {
  skipped?: SkippedJob[];
  /** Absent from an engine from before the counts, which skipped none. */
  skippedCount?: number;
}

/** Why the engine left one job as it was, in the person's words. */
function why(reason: SkipReason, refusedBy: RefusedBy | undefined): string {
  switch (reason) {
    case "gone":
      return "it is no longer in the list";
    case "not_allowed":
      return "it can't do that in its state";
    case "state_changed":
      return "it changed since you chose it";
    case "failed":
      return refusedBy === "disk" ? "the disk refused" : refusedBy === "engine" ? "the engine is stopping" : "the engine couldn't store the change";
  }
}

/** "Couldn't pause 3 of 12 downloads."; for a single download, why, as the engine said it; nothing when the command skipped none. */
export function showSkipped(queue: ToastQueue, verb: string, skips: Skips, total: number): void {
  const count = skips.skippedCount ?? 0;
  if (count === 0) {
    return;
  }
  const only = skips.skipped?.[0];
  if (total === 1 && only !== undefined) {
    queue.show({ message: `Bitwire couldn't ${verb} the download: ${why(only.reason, only.refused)}.` });
    return;
  }
  const what = total === 1 ? "the download" : `${count.toLocaleString()} of ${total.toLocaleString()} downloads`;
  queue.show({ message: `Couldn't ${verb} ${what}.` });
}
