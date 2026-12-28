import { toasts, type ToastQueue } from "../components/toasts";
import { message } from "../i18n";
import { reasonOf } from "../engine/errors";
import type { EngineApi, JobView } from "../engine/rpc.gen";

export const MAX_BY_ID = 1000;

export function overCapText(): string {
  return message("jobs-over-cap");
}

export function overCapNote(): string {
  return message("jobs-over-cap-note");
}

export function isWithinCap(count: number): boolean {
  return count <= MAX_BY_ID;
}

/** Full views are read at most this many ids at a time, the most `job.list` takes. A page cut short for its bytes is followed through its cursor. */
export const READ_RUN = 1000;

function refuseOverCap(ids: readonly string[]): void {
  if (!isWithinCap(ids.length)) {
    throw new RangeError(message("jobs-read-by-id-too-many", { count: ids.length, max: MAX_BY_ID }));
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

export type GoneVerb = "copy" | "download-again" | "edit" | "open" | "reveal";

const GONE_IDS: Record<GoneVerb, string> = { copy: "jobs-all-gone-copy", "download-again": "jobs-all-gone-download-again", edit: "jobs-all-gone-edit", open: "jobs-all-gone-open", reveal: "jobs-all-gone-reveal" };

export function allGoneText(verb: GoneVerb): string {
  return message(GONE_IDS[verb]);
}

export function showOverCap(queue: ToastQueue = toasts): void {
  queue.show({ message: overCapText() });
}

const READ_IDS: Record<"copy-the-url-of" | "download-again" | "edit" | "read" | "show" | "open" | "reveal", string> = { "copy-the-url-of": "jobs-read-failed-copy-the-url-of", "download-again": "jobs-read-failed-download-again", edit: "jobs-read-failed-edit", read: "jobs-read-failed-read", show: "jobs-read-failed-show", open: "jobs-read-failed-open", reveal: "jobs-read-failed-reveal" };

export function readFailedText(verb: "copy-the-url-of" | "download-again" | "edit" | "read" | "show" | "open" | "reveal", count: number, error: unknown): string {
  return message(READ_IDS[verb], { count, reason: reasonOf(error) });
}
