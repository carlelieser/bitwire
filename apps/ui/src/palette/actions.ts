// What the palette's commands do in this window, and how a failure reads.

import { toasts, type ToastQueue } from "../components/toasts";
import { message } from "../i18n";
import type { EngineApi, JobsResult } from "../engine/rpc.gen";
import { endSentence, reasonOf } from "../engine/errors";
import type { ClientSettingsStore } from "../settings/client";
import { limitRefusal } from "../limits/refusal";
import { limitParams } from "../limits/speedLimit";
import type { Shell } from "../shell";
import type { Actions } from "./commands";

export interface ActionDeps {
  api: EngineApi;
  shell: Pick<Shell, "openSettings" | "checkForUpdate">;
  client: Pick<ClientSettingsStore, "patch">;
  queue?: ToastQueue;
  window: Pick<Actions, "jobAction" | "showJob" | "showView" | "add" | "searchDownloads" | "restartEngine">;
}

/** Runs `call`; a failure shows as a toast, and the promise settles either way. */
const FAILING_IDS: Record<"pause" | "resume" | "check" | "limit", string> = { pause: "palette-failed-pause", resume: "palette-failed-resume", check: "palette-failed-check", limit: "palette-failed-limit" };

function failing(queue: ToastQueue, what: "pause" | "resume" | "check" | "limit", call: () => Promise<unknown>, reason: (error: unknown) => string = reasonOf) {
  return () => call().then(() => undefined, (error: unknown) => void queue.show({ message: message(FAILING_IDS[what], { reason: reason(error) }) }));
}

const limitReason = (error: unknown) => limitRefusal(error) ?? reasonOf(error);

function finding(api: EngineApi): Actions["findDownloads"] {
  return async (query, limit) => (await api.jobList({ query, limit, sort: { by: "added", direction: "descending" } })).jobs;
}

/** Reads the one job again, as the palette shows its answer as of its read. */
function showing(deps: ActionDeps, queue: ToastQueue): Actions["showDownload"] {
  return async (id, name) => {
    try {
      const { jobs } = await deps.api.jobList({ ids: [id] });
      if (jobs.length === 0) {
        queue.show({ message: message("palette-download-removed", { name }) });
      } else {
        deps.window.showJob(id);
      }
    } catch (error) {
      queue.show({ message: message("palette-show-failed", { name, reason: endSentence(reasonOf(error)) }) });
    }
  };
}

export function paletteActions(deps: ActionDeps): Actions {
  const queue = deps.queue ?? toasts;
  const { api, shell } = deps;
  const all = (call: () => Promise<JobsResult>) => async () => void (await call());
  return {
    ...deps.window,
    findDownloads: finding(api),
    showDownload: showing(deps, queue),
    openSettings: (section) => shell.openSettings(section, "menu").then(() => undefined, (error: unknown) => void queue.show({ message: reasonOf(error) })),
    pauseAll: failing(queue, "pause", all(() => api.enginePauseAll())),
    resumeAll: failing(queue, "resume", all(() => api.engineResumeAll())),
    patchSettings: (changes) => deps.client.patch(changes),
    checkForUpdates: failing(queue, "check", () => shell.checkForUpdate()),
    setSpeedLimit: (bytesPerSecond) => failing(queue, "limit", () => api.engineSetLimits(limitParams(bytesPerSecond)), limitReason)(),
  };
}
