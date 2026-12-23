// A download list as long as NFR-P7 asks for: thousands of rows, a hundred of
// them reporting progress.

import type { JobState, JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { QUEUE_DEFAULT } from "./queues";
import type { SampleJobs } from "./jobs";

const GB = 1_000_000_000;
export const MANY_JOBS = 10_000;
export const HUGE_JOBS = 100_000;
export const RUNNING_JOBS = 100;
/** How the jobs that are not running are spread. */
const IDLE_STATES: readonly JobState[] = ["complete", "complete", "queued", "paused", "failed", "waiting"];

function runningJob(index: number, now: number): JobView {
  const id = `j${index + 1}`;
  return job(id, { name: `running-${index + 1}.iso`, queue: QUEUE_DEFAULT, state: "active", totalBytes: 400 * GB, completedBytes: GB, createdAt: now - index, startedAt: now - 60, hasRanges: true, targetConnections: 4, position: index });
}

function idleJob(index: number, now: number): JobView {
  const id = `j${index + 1}`;
  const state = IDLE_STATES[index % IDLE_STATES.length] ?? "queued";
  const done = state === "complete";
  return job(id, { name: `${state}-example-${index + 1}.zip`, queue: QUEUE_DEFAULT, state, totalBytes: GB, completedBytes: done ? GB : GB / 4, createdAt: now - index, position: index, ...(done ? { completedAt: now - index } : {}) });
}

/** RUNNING_JOBS of `count` run, spaced evenly, so running rows are spread down the whole list. */
export function jobsOf(count: number, now: number): SampleJobs {
  const spacing = count / RUNNING_JOBS;
  const jobs = Array.from({ length: count }, (_, index) => (index % spacing === 0 ? runningJob(index, now) : idleJob(index, now)));
  return { jobs, retrying: [], held: [] };
}

export const manyJobs = (now: number): SampleJobs => jobsOf(MANY_JOBS, now);

export const hugeJobs = (now: number): SampleJobs => jobsOf(HUGE_JOBS, now);
