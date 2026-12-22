// The job list's Checksum column (FEATURES F-4.1 "Status shown in list"):
// one status for all of a job's checksums.

import type { ChecksumView } from "../engine/rpc.gen";

export type ListChecksumStatus = "mismatch" | "unverified" | "verified";

const LABELS: Record<ListChecksumStatus, string> = { mismatch: "Mismatch", unverified: "Unverified", verified: "Verified" };

/** Sorted first to last ascending: what needs a look comes first. */
const RANKS: Record<ListChecksumStatus, number> = { mismatch: 0, unverified: 1, verified: 2 };

/** Statuses of checksums the engine does not enforce. */
const UNENFORCED: readonly ChecksumView["status"][] = ["unsupported", "ignored"];

/**
 * `mismatch` when any checksum failed, a piece of the file included;
 * `verified` once every checksum the engine enforces matched; `unverified`
 * before. An ignored piece is left out, so the status follows the job's
 * whole-file checksums. A job with no checksum the engine enforces, such
 * as one whose only checksum is an ignored piece, has no status.
 */
export function listChecksumStatus(checksums: readonly ChecksumView[] | undefined): ListChecksumStatus | undefined {
  const enforced = (checksums ?? []).filter((checksum) => !UNENFORCED.includes(checksum.status));
  if (enforced.length === 0) {
    return undefined;
  }
  if (enforced.some((checksum) => checksum.status === "mismatch")) {
    return "mismatch";
  }
  return enforced.every((checksum) => checksum.status === "verified") ? "verified" : "unverified";
}

export function checksumStatusLabel(status: ListChecksumStatus | undefined): string {
  return status === undefined ? "" : LABELS[status];
}

export function checksumStatusRank(status: ListChecksumStatus | undefined): number | undefined {
  return status === undefined ? undefined : RANKS[status];
}
