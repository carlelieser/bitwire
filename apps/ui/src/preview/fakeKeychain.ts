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

export function checkKeychain(job: Pick<JobView, "name">, access: Access): void {
  const failure = FAILURES.find(([word, when]) => when === access && job.name.includes(word));
  if (failure !== undefined) {
    const [, , detail, message] = failure;
    throw refused({ kind: "storage", error: { kind: "storage", detail } }, message);
  }
}

export const RECOVERING_WORD = "keychain-read-recovers";

export const READS_BEFORE_RECOVERY = 4;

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

/** A link containing this makes `job.add` fail as when the keychain cannot keep cookies and headers. */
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
