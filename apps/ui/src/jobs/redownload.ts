// Re-download asks first: the bytes already downloaded are discarded
// (FEATURES §5.1 "Confirmation dialogs").

import type { JobView } from "../engine/rpc.gen";
import { message } from "../i18n";
import { formatSize, type SizeBase } from "./format";

export interface RedownloadDialog {
  title: string;
  body: string;
  keep: string;
  confirm: string;
}

export function redownloadDialog(jobs: readonly JobView[], base: SizeBase): RedownloadDialog {
  const received = jobs.reduce((sum, job) => sum + job.completedBytes, 0);
  const what = jobs.length === 1 ? (jobs[0] as JobView).name : message("jobs-redownload-many", { count: jobs.length });
  return {
    title: message("jobs-redownload-title", { what }),
    body: message("jobs-redownload-body", { size: formatSize(received, base) }),
    keep: message("jobs-redownload-keep"),
    confirm: message("jobs-redownload-confirm"),
  };
}
