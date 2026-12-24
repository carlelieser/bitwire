// Reading selected jobs from the engine by id, for the actions that need
// each job's own data (FEATURES F-5.1 "Selection and keyboard").

import { toasts, type ToastQueue } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import type { EngineApi, JobView } from "../engine/rpc.gen";

/** `job.list` takes at most this many ids. */
export const MAX_BY_ID = 1000;

/** The tooltip of an action that is disabled because too many downloads are selected. */
export const OVER_CAP_TEXT = "Select at most 1,000 downloads for this.";

/** The line that follows the disabled items of the menu and the pane. */
export const OVER_CAP_NOTE = "Select at most 1,000 downloads for these.";

/** Whether Copy URL, Open, Reveal, Edit…, and Re-download work on a selection this size. */
export function isWithinCap(count: number): boolean {
  return count <= MAX_BY_ID;
}

/** The jobs of `ids` that still exist, in the order asked; one that is gone is left out. */
export async function readJobsById(api: Pick<EngineApi, "jobList">, ids: readonly string[]): Promise<JobView[]> {
  if (!isWithinCap(ids.length)) {
    throw new RangeError(`Reading ${ids.length} downloads by id: at most ${MAX_BY_ID} at once`);
  }
  if (ids.length === 0) {
    return [];
  }
  const { jobs } = await api.jobList({ ids: [...ids], limit: MAX_BY_ID });
  const found = new Map(jobs.map((job) => [job.id, job]));
  return ids.flatMap((id) => found.get(id) ?? []);
}

/** As `readJobsById`, for any number of ids, a run at a time. */
export async function readAllById(api: Pick<EngineApi, "jobList">, ids: readonly string[]): Promise<JobView[]> {
  const jobs: JobView[] = [];
  for (let start = 0; start < ids.length; start += MAX_BY_ID) {
    jobs.push(...(await readJobsById(api, ids.slice(start, start + MAX_BY_ID))));
  }
  return jobs;
}

/** What a toast says when a read found none of the downloads an action was for; `verb` is "edit", "download again", "copy", "open", or "reveal". */
export function allGoneText(verb: string): string {
  return `The selected downloads were removed, so there's nothing to ${verb}.`;
}

/** Tells the person that the action they chose needs fewer downloads selected. */
export function showOverCap(queue: ToastQueue = toasts): void {
  queue.show({ message: OVER_CAP_TEXT });
}

/** What a toast says when a read failed. */
export function readFailedText(verb: string, count: number, error: unknown): string {
  return `Bitwire couldn't ${verb} ${count === 1 ? "the download" : `${count.toLocaleString()} downloads`}: ${reasonOf(error)}`;
}
