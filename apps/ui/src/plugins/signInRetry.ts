// The downloads to retry are read from the engine when the sign-in is done, so
// what the window shows or selects by then changes nothing.

import { engineData } from "../engine/errors";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { send } from "../jobs/commands";
import { loadAll } from "../jobs/sync";
import type { PluginGateway } from "./gateway";

/** The jobs the runner reads and retries. */
export interface SignInJobs {
  /** Every failed job, page after page. */
  failed(): Promise<JobView[]>;
  /** `job.retry` of exactly these jobs. */
  retry(ids: string[]): Promise<void>;
}

/** The window's jobs through the engine, retried as the job list's **Retry** does. */
export function engineJobs(api: EngineApi): SignInJobs {
  return {
    failed: () => loadAll(api, { states: ["failed"] }),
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

/** Refusals of a `job.retry` that named a download gone or no longer failed by then; an engine that skips such a download refuses nothing. */
const WENT: ReadonlySet<string> = new Set(["not_found", "invalid_state"]);

const isWent = (error: unknown) => WENT.has(engineData(error)?.kind ?? "");

/** A download removed or retried between the read and the retry makes the engine refuse or stop midway; the rest are read again and retried once. */
export async function retryWaiting(jobs: SignInJobs, gateway: Pick<PluginGateway, "jobFields">, pluginId: string): Promise<void> {
  for (let attempt = 0; attempt < 2; attempt += 1) {
    const ids = await waitingOnSignIn(jobs, gateway, pluginId);
    if (ids.length === 0) {
      return;
    }
    try {
      await jobs.retry(ids);
      return;
    } catch (error: unknown) {
      if (!isWent(error)) {
        throw error;
      }
    }
  }
}
