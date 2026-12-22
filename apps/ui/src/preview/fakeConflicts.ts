// The fake engine's files: a finished download stands for a file of its name.

import type { JobView } from "../engine/rpc.gen";

/** Whether a finished download among `jobs` has `name` in `directory`. */
export function hasFile(jobs: readonly JobView[], name: string | undefined, directory: string | undefined): boolean {
  return jobs.some((entry) => entry.state === "complete" && entry.name === name && entry.directory === directory);
}
