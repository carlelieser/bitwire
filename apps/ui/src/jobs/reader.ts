// Where the jobs an action needs come from: the engine, by id, while it is
// connected, and the jobs the window holds while it is not.

import type { EngineApi, JobView } from "../engine/rpc.gen";
import { readExistingIds, readJobsById } from "./byId";
import type { JobTable } from "./table";

export interface JobReader {
  /** The jobs of `ids` that still exist, in the order asked. */
  jobs: (ids: readonly string[]) => Promise<JobView[]>;
  /** The ids of `ids` that still exist, in the order asked. */
  existing: (ids: readonly string[]) => Promise<string[]>;
}

/** Disconnected, an action that needs no engine acts on the jobs the window holds and makes no call; one it does not hold is left out. */
export function createJobReader(api: Pick<EngineApi, "jobList">, table: JobTable, isDimmed: () => boolean): JobReader {
  const held = (ids: readonly string[]) => ids.flatMap((id) => table.row(id)?.job ?? []);
  return {
    jobs: (ids) => (isDimmed() ? Promise.resolve(held(ids)) : readJobsById(api, ids)),
    existing: (ids) => (isDimmed() ? Promise.resolve(held(ids).map((job) => job.id)) : readExistingIds(api, ids)),
  };
}
