// The keychain's failures in the fake engine, chosen by a word in a job's
// name: reading its saved options with `job.get`, or sealing new ones with
// `job.update`, fails as the engine fails when the credential store does.

import type { FailureDetail, JobView } from "../engine/rpc.gen";
import { refused } from "./refusals";

export type Access = "read" | "save";

const LOCKED = "the credential store could not be reached: User interaction is not allowed.";
const LOST = "the key for this job's saved cookies and headers is missing from the credential store";

const FAILURES: readonly (readonly [string, Access, FailureDetail, string])[] = [
  ["keychain-read-locked", "read", "credentials_unavailable", LOCKED],
  ["keychain-read-lost", "read", "credentials_unreadable", LOST],
  ["keychain-save-locked", "save", "credentials_unavailable", LOCKED],
  ["keychain-save-lost", "save", "credentials_unreadable", LOST],
];

/** Throws when a job's name asks for the credential store to fail on `access`. */
export function checkKeychain(job: Pick<JobView, "name">, access: Access): void {
  const failure = FAILURES.find(([word, when]) => when === access && job.name.includes(word));
  if (failure !== undefined) {
    const [, , detail, message] = failure;
    throw refused({ kind: "storage", error: { kind: "storage", detail } }, message);
  }
}

/** The word that makes a job's saved options unreadable for a few reads, then readable. */
export const RECOVERING_WORD = "keychain-read-recovers";

/** How many reads of such a job fail before one answers. */
export const READS_BEFORE_RECOVERY = 4;

/** A locked keychain that opens: the first reads of a job fail, one answers, and the next visit fails again. */
export class RecoveringKeychain {
  private readonly failed = new Map<string, number>();

  check(job: Pick<JobView, "id" | "name">): void {
    if (!job.name.includes(RECOVERING_WORD)) {
      return;
    }
    const count = this.failed.get(job.id) ?? 0;
    if (count >= READS_BEFORE_RECOVERY) {
      this.failed.delete(job.id);
      return;
    }
    this.failed.set(job.id, count + 1);
    throw refused({ kind: "storage", error: { kind: "storage", detail: "credentials_unavailable" } }, LOCKED);
  }
}

/** The words of a link that make `job.add` fail as it does when the keychain cannot keep the add's cookies and headers. */
const ADD_FAILURES: readonly (readonly [string, FailureDetail, string])[] = [
  ["keychain-locked", "credentials_unavailable", LOCKED],
  ["keychain-unreadable", "credentials_unreadable", "the saved request context cannot be read: the credential store cannot hand back the key"],
];

export function checkKeychainAdd(inputs: readonly string[]): void {
  const failure = ADD_FAILURES.find(([word]) => inputs.some((input) => input.includes(word)));
  if (failure !== undefined) {
    const [, detail, message] = failure;
    throw refused({ kind: "storage", error: { kind: "storage", detail } }, message);
  }
}
