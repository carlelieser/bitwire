// An engine for the tests of what a plugin's sign-in retries: `job.list`
// answers the jobs as they are when it is asked, `job.get` the job asked
// for, and every `job.retry` is recorded.

import { EngineApi, type JobListParams, type JobRetryParams, type JobView } from "../engine/rpc.gen";
import { engineJobs } from "../plugins/signInRetry";

export function failedJobsEngine(current: () => readonly JobView[], retryRefusal?: unknown) {
  const retried: string[][] = [];
  const answer = (method: string, params: unknown): unknown => {
    if (method === "job.list") {
      const states = (params as JobListParams).states;
      return { jobs: current().filter((job) => states === undefined || states.includes(job.state)) };
    }
    if (method === "job.get") {
      return current().find((job) => job.id === (params as { id: string }).id);
    }
    return { jobs: [] };
  };
  const api = new EngineApi({
    call: (method, params) => {
      if (method !== "job.retry") {
        return Promise.resolve(answer(method, params));
      }
      retried.push([...((params as JobRetryParams).ids ?? [])]);
      return retryRefusal === undefined ? Promise.resolve({ jobs: [] }) : Promise.reject(retryRefusal);
    },
  });
  return { api, jobs: engineJobs(api), retried };
}
