import type { JobsResult, JobView, RestoreResult } from "../engine/rpc.gen";

export interface Listing {
  maxEntries: number;
  maxBytes: number;
  maxIds: number;
}

export const LISTING: Listing = { maxEntries: 1_000, maxBytes: 4 * 1024 * 1024, maxIds: 100_000 };

const ENCODER = new TextEncoder();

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

export function jobsResult(jobs: readonly JobView[], listing: Listing): JobsResult {
  return { jobs: firstViews(jobs, listing), changedCount: jobs.length, ids: jobs.slice(0, listing.maxIds).map((job) => job.id) };
}

export function restoreResult(jobs: readonly JobView[], listing: Listing): Pick<RestoreResult, "jobs" | "restoredCount" | "ids"> {
  return { jobs: firstViews(jobs, listing), restoredCount: jobs.length, ids: jobs.slice(0, listing.maxIds).map((job) => job.id) };
}
