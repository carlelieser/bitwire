// A download list as long as NFR-P7 asks for: thousands of rows, a hundred of
// them reporting progress.

import type { JobState, JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { QUEUE_DEFAULT } from "./queues";
import type { SampleJobs } from "./jobs";

const GB = 1_000_000_000;
export const MANY_JOBS = 10_000;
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

function queuedJob(index: number, now: number): JobView {
  return job(`j${index + 1}`, { name: `queued-example-${index + 1}.zip`, queue: QUEUE_DEFAULT, state: "queued", totalBytes: GB, completedBytes: 0, createdAt: now - index, position: index });
}

/** `count` queued downloads, every one of which a pause takes. */
export function listOf(count: number, now: number): SampleJobs {
  return { jobs: Array.from({ length: count }, (_, index) => queuedJob(index, now)), retrying: [], held: [] };
}

/** Every hundredth job runs, so running rows are spread down the whole list. */
export function manyJobs(now: number): SampleJobs {
  const spacing = MANY_JOBS / RUNNING_JOBS;
  const jobs = Array.from({ length: MANY_JOBS }, (_, index) => (index % spacing === 0 ? runningJob(index, now) : idleJob(index, now)));
  return { jobs, retrying: [], held: [] };
}

/** 10,000 links of every size the fake engine knows, and some it refuses. */
export function manyLinks(): string {
  const kinds = ["small.zip", "big.iso", "unknown-size.bin", "broken.tar", "huge.mkv"];
  return Array.from({ length: 10_000 }, (_, index) => `https://files.example/batch/${index + 1}-${kinds[index % kinds.length]}`).join("\n");
}
