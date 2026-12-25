import { toasts, type ToastQueue } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import type { EngineApi, JobView } from "../engine/rpc.gen";

export const MAX_BY_ID = 1000;

export const OVER_CAP_TEXT = "Select at most 1,000 downloads for this.";

export const OVER_CAP_NOTE = "Select at most 1,000 downloads for these.";

export function isWithinCap(count: number): boolean {
  return count <= MAX_BY_ID;
}

/** Full views are read this many ids at a time: a view has no size bound and a reply must fit one frame. */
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

export async function readExistingIds(api: Pick<EngineApi, "jobList">, ids: readonly string[]): Promise<string[]> {
  refuseOverCap(ids);
  if (ids.length === 0) {
    return [];
  }
  const { ids: existing = [] } = await api.jobList({ ids: [...ids], fields: "ids", limit: MAX_BY_ID });
  const kept = new Set(existing);
  return ids.filter((id) => kept.has(id));
}

export async function readAllById(api: Pick<EngineApi, "jobList">, ids: readonly string[]): Promise<JobView[]> {
  const jobs: JobView[] = [];
  for (let start = 0; start < ids.length; start += MAX_BY_ID) {
    jobs.push(...(await readJobsById(api, ids.slice(start, start + MAX_BY_ID))));
  }
  return jobs;
}

export function allGoneText(verb: string): string {
  return `The selected downloads were removed, so there's nothing to ${verb}.`;
}

export function showOverCap(queue: ToastQueue = toasts): void {
  queue.show({ message: OVER_CAP_TEXT });
}

export function readFailedText(verb: string, count: number, error: unknown): string {
  return `Bitwire couldn't ${verb} ${count === 1 ? "the download" : `${count.toLocaleString()} downloads`}: ${reasonOf(error)}`;
}
