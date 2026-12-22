// The rows an action on the selection acts on: every selected job's, though
// the list holds the rows of only some. Those it holds are at hand; the rest
// are read from the engine by id, 1,000 a read, and never taken from the
// table every job was once loaded into (FEATURES §5 "Selection and keyboard").

import { toasts } from "../components";
import { reasonOf } from "../engine/errors";
import { PAGE, type ListApi } from "./listRead";
import { readRow } from "./rowUpdates";
import type { Row } from "./tableOrder";

/** Runs `run` on the rows of the jobs `ids` names, in their order; a job removed meanwhile is not among them. */
export type WithRows = (ids: readonly string[], run: (rows: Row[]) => void) => void;

/** Reads the rows `held` has not, 1,000 ids a read; a failure refuses the action with a toast, so nothing acts on part of the selection. */
export function createWithRows(api: ListApi, held: (id: string) => Row | undefined): WithRows {
  return (ids, run) => {
    const missing = ids.filter((id) => held(id) === undefined);
    if (missing.length === 0) {
      return run(ids.flatMap((id) => held(id) ?? []));
    }
    const answered = (read: ReadonlyMap<string, Row>) => run(ids.flatMap((id) => held(id) ?? read.get(id) ?? []));
    void readByIds(api, missing).then(answered, (error: unknown) => toasts.show({ message: `Bitwire couldn't read the selected downloads: ${reasonOf(error)}` }));
  };
}

async function readByIds(api: ListApi, ids: readonly string[]): Promise<Map<string, Row>> {
  const read = new Map<string, Row>();
  for (let start = 0; start < ids.length; start += PAGE) {
    const named = ids.slice(start, start + PAGE);
    const page = await api.jobList({ ids: named, limit: named.length });
    page.jobs.forEach((job) => read.set(job.id, readRow(job, undefined)));
  }
  return read;
}
