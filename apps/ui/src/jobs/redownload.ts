// Re-download asks first: the bytes already downloaded are discarded
// (FEATURES §5.1 "Confirmation dialogs").

import type { JobView } from "../engine/rpc.gen";
import { formatSize, type SizeBase } from "./format";

export interface RedownloadDialog {
  title: string;
  body: string;
  keep: string;
  confirm: string;
}

export function redownloadDialog(jobs: readonly JobView[], base: SizeBase): RedownloadDialog {
  const received = jobs.reduce((sum, job) => sum + job.completedBytes, 0);
  const what = jobs.length === 1 ? (jobs[0] as JobView).name : `${jobs.length} downloads`;
  return {
    title: `Download ${what} again?`,
    body: `The ${formatSize(received, base)} already downloaded will be discarded.`,
    keep: "Keep",
    confirm: "Download again",
  };
}
