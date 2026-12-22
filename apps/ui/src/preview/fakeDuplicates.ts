// The fake engine's `job.checkDuplicates`: the rule `job.add` applies to a
// link before it skips, replaces, or refuses a duplicate. Links compare as
// the engine stores them, without the login either holds and written as a
// URL is (api/duplicate-cases.json); only the first row of a link is kept.

import type { CheckDuplicatesResult, DuplicateRow, JobCheckDuplicatesParams, JobView } from "../engine/rpc.gen";
import { linkWithoutLogin } from "../request/signIn";
import { refused } from "./refusals";

/** As the add reads rows: 1 to 500 of them. */
const MAX_ROWS = 500;

function stored(input: string): string {
  const link = linkWithoutLogin(input);
  return URL.parse(link)?.href ?? link;
}

export function checkDuplicates(jobs: readonly JobView[], params: JobCheckDuplicatesParams): CheckDuplicatesResult {
  if (params.inputs.length === 0) {
    throw refused({ kind: "invalid_params" }, "inputs must not be empty");
  }
  if (params.inputs.length > MAX_ROWS) {
    throw refused({ kind: "invalid_params", maxRows: MAX_ROWS }, `inputs has more than ${MAX_ROWS} rows`);
  }
  const existing = new Map<string, JobView>();
  for (const job of jobs) {
    const link = stored(job.input);
    if (!existing.has(link)) {
      existing.set(link, job);
    }
  }
  const first = new Map<string, number>();
  const duplicates = params.inputs.map((input, index): DuplicateRow => {
    const link = stored(input);
    const earlier = first.get(link);
    first.set(link, earlier ?? index);
    const job = existing.get(link);
    if (earlier !== undefined) {
      return { kind: "repeat", of: earlier };
    }
    return job === undefined ? { kind: "fresh" } : { kind: "existing", job: job.id, state: job.state };
  });
  return { duplicates };
}
