// A system download folder whose name is not valid text (#598): no download
// folder is set, so `job.add` with no folder of its own or its queue's is
// refused with `folder_not_unicode`, as the engine refuses it.

import type { ErrorData, JobAddParams, QueueView, SettingsView } from "../engine/rpc.gen";
import { refused } from "./refusals";

/** Refuses an add that would go to the download folder while none can be used. */
export function checkSystemFolder(params: JobAddParams, view: SettingsView, queues: readonly QueueView[]): void {
  const queue = params.options?.queue;
  const hasQueueFolder = queues.some((entry) => entry.id === queue && entry.directory !== undefined);
  const isToDefault = params.options?.directory === undefined && !hasQueueFolder;
  if (view.defaultDirUnusable === true && isToDefault) {
    const data: ErrorData = { kind: "invalid_input", detail: "folder_not_unicode", field: "storage.default_dir" };
    throw refused(data, "storage.default_dir is a folder whose name is not valid Unicode");
  }
}

/** The sample settings on a system whose download folder can't be used. */
export function withUnusableSystemFolder(settings: SettingsView): SettingsView {
  return { ...settings, "storage.default_dir": "", defaultDirUnusable: true };
}
