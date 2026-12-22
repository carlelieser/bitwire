// Which engine events change the sidebar's counts (ARCHITECTURE §9.4), so the window reads `job.counts` again for these alone.

import type { EngineNotification } from "../engine/transport";
import type { JobState } from "../engine/rpc.gen";
import { viewState } from "../jobs/format";

interface StateParams {
  previous: JobState;
  job: { state: JobState };
}

/** Whether the notification changes a count: a job coming, going, or moving to another queue or category, or to another group of states; or events dropped. */
export function changesCounts(notification: EngineNotification): boolean {
  const params = notification.params as Record<string, unknown>;
  switch (notification.method) {
    case "job.added":
    case "job.removed":
    case "events.resync":
      return true;
    case "job.updated":
      return params["hasMoved"] === true;
    case "job.state": {
      const { previous, job } = params as unknown as StateParams;
      return viewState(previous) !== viewState(job.state);
    }
    default:
      return false;
  }
}
