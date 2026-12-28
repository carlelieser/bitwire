import type { ChecksumView } from "../engine/rpc.gen";
import { message } from "../i18n";

export type ListChecksumStatus = "mismatch" | "unverified" | "verified";

const LABEL_IDS: Record<ListChecksumStatus, string> = { mismatch: "jobs-checksum-mismatch", unverified: "jobs-checksum-unverified", verified: "jobs-checksum-verified" };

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
  return status === undefined ? "" : message(LABEL_IDS[status]);
}

export function checksumStatusRank(status: ListChecksumStatus | undefined): number | undefined {
  return status === undefined ? undefined : RANKS[status];
}
