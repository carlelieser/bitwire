// The downloads a plugin failed for want of a sign-in, retried once the
// person signs in to it from one of them (FEATURES §5 "Overview"). They are
// read from the engine when the sign-in is done, so what the window shows
// or selects by then changes nothing.

import type { EngineApi, JobView } from "../engine/rpc.gen";
import { send } from "../jobs/commands";
import type { PluginGateway } from "./gateway";

/** The jobs the runner reads and retries. */
export interface SignInJobs {
  /** Every failed job, page after page. */
  failed(): Promise<JobView[]>;
  /** `job.retry` of exactly these jobs. */
  retry(ids: string[]): Promise<void>;
}

const PAGE = 1_000;

/** The window's jobs through the engine, retried as the job list's **Retry** does. */
export function engineJobs(api: EngineApi): SignInJobs {
  return {
    failed: async () => {
      const jobs: JobView[] = [];
      let cursor: string | undefined;
      do {
        const page = await api.jobList({ states: ["failed"], limit: PAGE, ...(cursor === undefined ? {} : { cursor }) });
        jobs.push(...page.jobs);
        cursor = page.nextCursor;
      } while (cursor !== undefined);
      return jobs;
    },
    retry: async (ids) => {
      await send(api, { command: "retry", ids });
    },
  };
}

/** Whether `pluginId` failed the job with `auth_required`, which its sign-in answers. */
export function isWaitingOnSignIn(job: JobView, gateway: Pick<PluginGateway, "jobFields">, pluginId: string): boolean {
  const isAuthFailure = job.state === "failed" && job.error?.kind === "auth_required";
  return isAuthFailure && gateway.jobFields(job).plugin?.id === pluginId;
}

/** The downloads that wait on the plugin's sign-in, as the engine has them now. */
export async function waitingOnSignIn(jobs: SignInJobs, gateway: Pick<PluginGateway, "jobFields">, pluginId: string): Promise<string[]> {
  return (await jobs.failed()).filter((job) => isWaitingOnSignIn(job, gateway, pluginId)).map((job) => job.id);
}
