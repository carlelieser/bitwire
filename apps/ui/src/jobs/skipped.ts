// What the window says when a command left some of the selection as it was
// (FEATURES §5 "Messages").

import type { ToastQueue } from "../components/toasts";
import type { RefusedBy, SkippedJob, SkipReason } from "../engine/rpc.gen";
import { message } from "../i18n";

export interface Skips {
  skipped?: SkippedJob[];
  /** Absent from an engine from before the counts, which skipped none. */
  skippedCount?: number;
}

function why(reason: SkipReason, refusedBy: RefusedBy | undefined): string {
  switch (reason) {
    case "gone":
      return message("jobs-why-gone");
    case "not_allowed":
      return message("jobs-why-not-allowed");
    case "state_changed":
      return message("jobs-why-state-changed");
    case "failed":
      return refusedBy === "disk" ? message("jobs-why-failed-disk") : refusedBy === "engine" ? message("jobs-why-failed-engine") : message("jobs-why-failed-store");
  }
}

export function showSkipped(queue: ToastQueue, verb: string, skips: Skips, total: number): void {
  const count = skips.skippedCount ?? 0;
  if (count === 0) {
    return;
  }
  const only = skips.skipped?.[0];
  if (total === 1 && only !== undefined) {
    queue.show({ message: message("jobs-skip-failed-one", { verb, why: why(only.reason, only.refused) }) });
    return;
  }
  const what = total === 1 ? message("jobs-skip-failed-one-what") : message("jobs-skip-failed-many-count", { count, total });
  queue.show({ message: message("jobs-skip-failed-many", { verb, what }) });
}
