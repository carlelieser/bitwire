// The downloads of the history-retention scenarios: finished ones of every
// age, so each value of **Keep history** removes a different number of them.

import { build, type SampleJobs, type Seed } from "./jobs";

const MB = 1_000_000;
const DAY = 86_400;

/** How many days ago each finished download completed. */
export const FINISHED_DAYS_AGO = [1, 2, 5, 10, 20, 45, 60, 90, 120, 200, 300, 400] as const;

function seeds(now: number): Seed[] {
  return FINISHED_DAYS_AGO.map((days) => ({
    name: `finished-${days}-days-ago.zip`,
    state: "complete",
    totalBytes: 2 * MB,
    completedBytes: 2 * MB,
    completedAt: now - days * DAY,
    mime: "application/zip",
  }));
}

export function retentionJobs(now: number): SampleJobs {
  return { jobs: build(seeds(now), now), retrying: [], held: [] };
}
