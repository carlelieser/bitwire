// After a `job.add` whose reply never came because the connection closed
// (FEATURES §5 "Add dialog": The reply to an add was lost): the engine may
// have stored the call's jobs, so its rows are asked about again before any
// is sent again, and those the engine now has go back to the person's
// choice of what to do with a duplicate.

import { LinkError } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import type { DuplicateOf, Entry } from "./model";
import { AddFailure } from "./submit";

/** The most inputs one `job.checkDuplicates` takes (ARCHITECTURE §9.2). */
export const MAX_CHECKED_ROWS = 500;

/** Whether the add failed for a reply that was lost after it was sent, so its last call may have been stored. */
export function isLostReply(error: unknown): error is AddFailure {
  return error instanceof AddFailure && error.cause instanceof LinkError && error.cause.failure.kind === "closed";
}

/** What asking again found: the job the engine has for each row it now has, or that it could not be asked. */
export type Recheck = { kind: "found"; jobs: ReadonlyMap<string, DuplicateOf> } | { kind: "unknown" };

/** Asks the engine which of `rows` it now has, `pageSize` inputs to a call. */
export async function recheck(api: EngineApi, rows: readonly Entry[], pageSize = MAX_CHECKED_ROWS): Promise<Recheck> {
  const jobs = new Map<string, DuplicateOf>();
  try {
    for (let start = 0; start < rows.length; start += pageSize) {
      const inputs = rows.slice(start, start + pageSize).map((row) => row.input);
      const { duplicates } = await api.jobCheckDuplicates({ inputs });
      duplicates.forEach((row, index) => row.kind === "existing" && jobs.set(inputs[index] as string, { id: row.job, state: row.state }));
    }
  } catch {
    return { kind: "unknown" };
  }
  return { kind: "found", jobs };
}

/** The alert after a lost reply: how many rows the engine has, or that it could not be asked. */
export function lostReplyAlert(found: Recheck, rows: number): string {
  if (found.kind === "unknown") {
    const count = rows === 1 ? "The row it may have added is" : `The ${rows.toLocaleString("en-US")} rows it may have added are`;
    return `The engine connection closed before the add was answered, and Bitwire couldn't check what it added. ${count} unchecked; check them to send them again.`;
  }
  if (found.jobs.size === 0) {
    return "The engine connection closed before the add was answered. Nothing of it was added; Download sends it again.";
  }
  const count = found.jobs.size === 1 ? "1 row is" : `${found.jobs.size.toLocaleString("en-US")} rows are`;
  return `The engine connection closed before the add was answered. ${count} already in downloads; choose what to do with each.`;
}
