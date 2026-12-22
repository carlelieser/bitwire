// The shapes the fake engine's job methods take and give back.

import type { JobFilter, JobView, OptionsChange } from "../engine/rpc.gen";

/** What `job.update` changes, apart from the job. */
export type JobChanges = Partial<Pick<JobView, "name" | "directory" | "queue" | "input">> & { checksum?: string | null; category?: string | null } & OptionsChange;

/** A removed job and its place among the others. */
export interface Taken {
  entry: JobView;
  place: number;
}

export interface Selection {
  ids?: readonly string[];
  filter?: JobFilter;
}
