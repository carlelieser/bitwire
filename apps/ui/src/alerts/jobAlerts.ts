// OS notifications for jobs that finish or fail while nobody is looking at
// the window (FEATURES §5 "Job list" messages).

import type { JobStateEvent } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";
import { failed, finished } from "../notify/wording";
import type { Notifier } from "../notify/notifier";

/** A reaction to each `job.state` the engine reports; `isAway` says whether to notify at all. */
export function jobAlerts(notifier: Pick<Notifier, "post">, isAway: () => boolean): (notification: EngineNotification) => void {
  return (notification) => {
    if (notification.method !== "job.state" || !isAway()) {
      return;
    }
    const { job, previous } = notification.params as JobStateEvent;
    if (job.state === previous) {
      return;
    }
    if (job.state === "complete") {
      void notifier.post("finished", finished(job));
    } else if (job.state === "failed") {
      void notifier.post("failed", failed(job));
    }
  };
}
