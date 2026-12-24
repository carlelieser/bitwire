// How much of what a call changed the fake engine's answers list, by the
// engine's one rule (ARCHITECTURE §9.2 "Listing"): the first views, within a
// count and their bytes as a JSON array, with the count of them all and the
// ids of the first 100,000 beside.

import type { JobsResult, JobView, RestoreResult } from "../engine/rpc.gen";

/** The bounds of one list; tests give smaller ones. */
export interface Listing {
  maxEntries: number;
  maxBytes: number;
  maxIds: number;
}

/** The engine's own. */
export const LISTING: Listing = { maxEntries: 1_000, maxBytes: 4 * 1024 * 1024, maxIds: 100_000 };

const ENCODER = new TextEncoder();

/** The first views `listing` lists: `[`, `]`, and a comma between two count as the engine counts them. */
export function firstViews(jobs: readonly JobView[], listing: Listing): JobView[] {
  let bytes = "[]".length;
  const views: JobView[] = [];
  for (const job of jobs.slice(0, listing.maxEntries)) {
    bytes += (views.length === 0 ? 0 : 1) + ENCODER.encode(JSON.stringify(job)).length;
    if (bytes > listing.maxBytes) {
      break;
    }
    views.push(job);
  }
  return views;
}

/** What a command that changed `jobs` answers. */
export function jobsResult(jobs: readonly JobView[], listing: Listing): JobsResult {
  return { jobs: firstViews(jobs, listing), changedCount: jobs.length, ids: jobs.slice(0, listing.maxIds).map((job) => job.id) };
}

/** What `job.restore` answers of the jobs it brought back, before the files it could not. */
export function restoreResult(jobs: readonly JobView[], listing: Listing): Pick<RestoreResult, "jobs" | "restoredCount" | "ids"> {
  return { jobs: firstViews(jobs, listing), restoredCount: jobs.length, ids: jobs.slice(0, listing.maxIds).map((job) => job.id) };
}
