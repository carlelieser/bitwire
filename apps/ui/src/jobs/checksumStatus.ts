import type { ChecksumView } from "../engine/rpc.gen";

export type ListChecksumStatus = "mismatch" | "unverified" | "verified";

const LABELS: Record<ListChecksumStatus, string> = { mismatch: "Mismatch", unverified: "Unverified", verified: "Verified" };

/** What needs a look sorts first. */
const RANKS: Record<ListChecksumStatus, number> = { mismatch: 0, unverified: 1, verified: 2 };

const UNENFORCED: readonly ChecksumView["status"][] = ["unsupported", "ignored"];

/** A job with no enforced checksum has no status; a failed piece counts as a mismatch. */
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
