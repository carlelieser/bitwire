import type { JobFilter, JobView, OptionsChange } from "../engine/rpc.gen";

export type JobChanges = Partial<Pick<JobView, "name" | "directory" | "queue" | "input">> & { checksum?: string | null; category?: string | null } & OptionsChange;

export interface Taken {
  entry: JobView;
  place: number;
}

export interface Selection {
  ids?: readonly string[];
  filter?: JobFilter;
}
