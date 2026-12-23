// An engine for the tests of what a plugin's sign-in retries: `job.list`
// answers the jobs as they are when it is asked, at most `limit` a page
// with a `nextCursor` while more follow, `job.get` the job asked for, and
// `job.retry` queues the failed jobs it names and is recorded. A job named
// that is gone or not failed is refused as main's engine refuses it
// (`refuses`: an unknown id changes nothing, a job not failed stops the
// call there) or skipped and counted as the bulk commands will (`skips`).

import { EngineError } from "../engine/errors";
import { EngineApi, type ErrorKind, type JobListParams, type JobRetryParams, type JobView } from "../engine/rpc.gen";
import { engineJobs } from "../plugins/signInRetry";

export type RetryBehaviour = "refuses" | "skips";

export interface FailedJobsOptions {
  /** Refuses every `job.retry` with this. */
  retryRefusal?: unknown;
  behaviour?: RetryBehaviour;
}

const refusal = (code: number, kind: ErrorKind, message: string) => new EngineError({ code, message, data: { kind } });

/** The page of `jobs` a `job.list` with these params answers. */
function pageOf(jobs: readonly JobView[], params: JobListParams) {
  const kept = jobs.filter((job) => params.states === undefined || params.states.includes(job.state));
  const start = Number(params.cursor ?? 0);
  const end = start + (params.limit ?? 100);
  return { jobs: kept.slice(start, end), ...(end < kept.length ? { nextCursor: String(end) } : {}) };
}

export function failedJobsEngine(current: () => readonly JobView[], options: FailedJobsOptions = {}) {
  const retried: string[][] = [];
  const lists: JobListParams[] = [];
  const queued = new Set<string>();
  const jobs = () => current().map((job): JobView => (queued.has(job.id) ? { ...job, state: "queued" } : job));
  const retry = (ids: readonly string[]) => {
    const now = new Map(jobs().map((job) => [job.id, job]));
    const isSkipping = options.behaviour === "skips";
    if (!isSkipping && ids.some((id) => !now.has(id))) {
      throw refusal(1101, "not_found", "unknown job");
    }
    let skippedCount = 0;
    for (const id of ids) {
      const isFailed = now.get(id)?.state === "failed";
      if (!isFailed && !isSkipping) {
        throw refusal(1102, "invalid_state", `job ${id} is not failed`);
      }
      if (isFailed) {
        queued.add(id);
      } else {
        skippedCount += 1;
      }
    }
    return { jobs: [], skippedCount };
  };
  const answer = (method: string, params: unknown): unknown => {
    if (method === "job.list") {
      lists.push(params as JobListParams);
      return pageOf(jobs(), params as JobListParams);
    }
    if (method === "job.get") {
      return jobs().find((job) => job.id === (params as { id: string }).id);
    }
    return { jobs: [] };
  };
  const api = new EngineApi({
    call: async (method, params) => {
      if (method !== "job.retry") {
        return answer(method, params);
      }
      const ids = [...((params as JobRetryParams).ids ?? [])];
      retried.push(ids);
      if (options.retryRefusal !== undefined) {
        throw options.retryRefusal;
      }
      return retry(ids);
    },
  });
  return { api, jobs: engineJobs(api), retried, lists };
}
