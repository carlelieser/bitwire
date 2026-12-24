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

/** Full views are read this many ids at a time: a view has no size bound and a reply must fit one frame (A-130). */
export const READ_RUN = 250;

function refuseOverCap(ids: readonly string[]): void {
  if (!isWithinCap(ids.length)) {
    throw new RangeError(`Reading ${ids.length} downloads by id: at most ${MAX_BY_ID} at once`);
  }
}

/** The jobs of one run of ids, following each page's cursor: a page may end early for its bytes (ARCHITECTURE §9.2). */
async function readRun(api: Pick<EngineApi, "jobList">, run: string[]): Promise<JobView[]> {
  const jobs: JobView[] = [];
  let cursor: string | undefined;
  do {
    const page = await api.jobList(cursor === undefined ? { ids: run, limit: READ_RUN } : { ids: run, limit: READ_RUN, cursor });
    jobs.push(...page.jobs);
    cursor = page.nextCursor;
  } while (cursor !== undefined);
  return jobs;
}

/** The jobs of `ids` that still exist, in the order asked; one that is gone is left out. */
export async function readJobsById(api: Pick<EngineApi, "jobList">, ids: readonly string[]): Promise<JobView[]> {
  refuseOverCap(ids);
  const found = new Map<string, JobView>();
  for (let start = 0; start < ids.length; start += READ_RUN) {
    const run = ids.slice(start, start + READ_RUN);
    for (const job of await readRun(api, run)) {
      found.set(job.id, job);
    }
  }
  return ids.flatMap((id) => found.get(id) ?? []);
}

/** The ids of `ids` that still exist, in the order asked, without reading the jobs. */
export async function readExistingIds(api: Pick<EngineApi, "jobList">, ids: readonly string[]): Promise<string[]> {
  refuseOverCap(ids);
  if (ids.length === 0) {
    return [];
  }
  const { ids: existing = [] } = await api.jobList({ ids: [...ids], fields: "ids", limit: MAX_BY_ID });
  const kept = new Set(existing);
  return ids.filter((id) => kept.has(id));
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
