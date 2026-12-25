// The fake engine's files: a finished download stands for a file of its name.

import type { JobView } from "../engine/rpc.gen";

/** Details no retry frees: a folder at a download's name, and a file or a link at a torrent's folder name. */
const UNFREED = new Set(["folder_in_the_way", "file_in_the_way"]);

/** Whether a failed `file_exists` job still meets its clash: a file of its name among `jobs`, or what nothing frees. */
export function isStillBlocked(jobs: readonly JobView[], entry: JobView): boolean {
  return entry.error?.kind === "file_exists" && (UNFREED.has(entry.error.detail ?? "") || hasFile(jobs, entry.name, entry.directory));
}

/** Whether a finished download among `jobs` has `name` in `directory`. */
export function hasFile(jobs: readonly JobView[], name: string | undefined, directory: string | undefined): boolean {
  return jobs.some((entry) => entry.state === "complete" && entry.name === name && entry.directory === directory);
}
