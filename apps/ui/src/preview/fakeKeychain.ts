// The keychain's failures in the fake engine, chosen by a word in a job's
// name: reading its saved options with `job.get`, or sealing new ones with
// `job.update`, fails as the engine fails when the credential store does.

import type { FailureDetail, JobView } from "../engine/rpc.gen";
import { refused } from "./refusals";

export type Access = "read" | "save";

const FAILURES: readonly (readonly [string, Access, FailureDetail, string])[] = [
  ["keychain-read-locked", "read", "credentials_unavailable", "the credential store could not be reached: User interaction is not allowed."],
  ["keychain-read-lost", "read", "credentials_unreadable", "the key for this job's saved cookies and headers is missing from the credential store"],
  ["keychain-save-locked", "save", "credentials_unavailable", "the credential store could not be reached: User interaction is not allowed."],
  ["keychain-save-lost", "save", "credentials_unreadable", "the key for this job's saved cookies and headers is missing from the credential store"],
];

/** Throws when a job's name asks for the credential store to fail on `access`. */
export function checkKeychain(job: Pick<JobView, "name">, access: Access): void {
  const failure = FAILURES.find(([word, when]) => when === access && job.name.includes(word));
  if (failure !== undefined) {
    const [, , detail, message] = failure;
    throw refused({ kind: "storage", error: { kind: "storage", detail } }, message);
  }
}
