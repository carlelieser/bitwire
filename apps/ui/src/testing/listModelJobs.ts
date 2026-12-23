// The jobs the model tests of the job list's window run over, and the
// small sizes they read them with, so a few hundred jobs make many pages of
// ids and a view deep in the list is common.

import type { JobState, JobView } from "../engine/rpc.gen";
import type { ListSizes } from "../jobs/listSizes";
import { QUEUE_DEFAULT, QUEUE_WORK } from "../preview/queues";
import { job } from "../sidebar/fixtures";

/** Pages of 10 ids and 5 first rows: 240 jobs make 24 pages. */
export const MODEL_SIZES: ListSizes = { firstRows: 5, page: 10, lookahead: 20, margin: 3, maxRows: 40, anchorSearch: 50 };

export const MODEL_JOBS = 240;

/** Rows in view at a time. */
export const VIEW_ROWS = 8;

export const WORDS = ["alpha", "beta", "gamma"];
export const QUEUES = [QUEUE_DEFAULT, QUEUE_WORK];
export const CATEGORIES = ["disk_images", "video"];
const STATES: readonly JobState[] = ["active", "queued", "paused", "complete", "failed", "active"];
const MB = 1_000_000;

/** A name of `word` that sorts by `rank`. */
export const nameOf = (word: string, rank: number) => `${word}-${String(rank).padStart(5, "0")}.iso`;

/** A job whose size the engine does not know: every seventh. */
const isUnsized = (index: number) => index % 7 === 3;

/**
 * Names, sizes, states, queues, categories, and places spread through the
 * list, so every sort and filter orders it differently; sizes in megabytes,
 * so a running job takes several ticks of the engine to finish.
 */
export function modelJobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => {
    const spread = (index * 7_919) % count;
    const state = STATES[index % STATES.length] as JobState;
    const totalBytes = isUnsized(index) ? undefined : (10 + (spread % 50)) * MB;
    const completedBytes = state === "complete" ? (totalBytes ?? 5 * MB) : ((index * 31) % 9) * MB;
    const fields = { name: nameOf(WORDS[index % 3] as string, spread), createdAt: index + 1, state, totalBytes, completedBytes, queue: QUEUES[index % 2], category: CATEGORIES[(index >> 1) % 2], position: (index * 37) % count };
    return job(`j${index + 1}`, fields);
  });
}

/** The size each job of unknown size learns on its first tick downloading: one a size filter's bounds take in. */
export function modelSizing(jobs: readonly JobView[]): ReadonlyMap<string, number> {
  return new Map(jobs.filter((each) => each.totalBytes === undefined).map((each) => [each.id, 25 * MB]));
}
