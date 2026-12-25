// Cases shared with the engine: api/duplicate-cases.json.

import type { CheckDuplicatesResult, DuplicateRow, JobCheckDuplicatesParams, JobView } from "../engine/rpc.gen";
import { LinkError } from "../engine/errors";
import { linkWithoutLogin } from "../request/signIn";
import { refused } from "./refusals";
import type { Scenario } from "./scenario";

const MAX_ROWS = 500;

function written(link: string): string {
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
    const link = written(job.input);
    if (!existing.has(link)) {
      existing.set(link, job);
    }
  }
  const first = new Map<string, number>();
  const duplicates = params.inputs.map((input, index): DuplicateRow => {
    const link = written(linkWithoutLogin(input));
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

export function failCheck(plan: Scenario["duplicateCheck"], call: number): void {
  if (plan?.kind === "away") {
    throw new LinkError({ kind: "notConnected" });
  }
  if (plan?.kind === "refused" && call <= (plan.first ?? Infinity)) {
    throw refused({ kind: "internal" }, "the duplicate check failed");
  }
}
