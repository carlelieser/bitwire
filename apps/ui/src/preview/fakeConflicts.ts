// The fake engine's files: a finished download stands for a file of its name.

import type { JobView } from "../engine/rpc.gen";

/** Whether a failed `file_exists` job still meets its clash: a file of its name among `jobs`, or a folder, which nothing frees. */
export function isStillBlocked(jobs: readonly JobView[], entry: JobView): boolean {
  return entry.error?.kind === "file_exists" && (entry.error.detail === "folder_in_the_way" || hasFile(jobs, entry.name, entry.directory));
}

/** Whether a finished download among `jobs` has `name` in `directory`. */
export function hasFile(jobs: readonly JobView[], name: string | undefined, directory: string | undefined): boolean {
  return jobs.some((entry) => entry.state === "complete" && entry.name === name && entry.directory === directory);
}
