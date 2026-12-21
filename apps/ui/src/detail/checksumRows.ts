// What the Integrity tab says about a job's checksums (FEATURES §5 "Detail
// pane", F-4.1).

import { algorithmLabel } from "../checksum/algorithm";
import type { ChecksumOriginView, ChecksumView, JobView } from "../engine/rpc.gen";
import { formatAbsolute } from "../jobs/format";

const ORIGINS: Record<ChecksumOriginView, string> = {
  user: "You",
  header: "Server header",
  metalink: "Metalink",
  sidecar: "Sidecar file",
  plugin: "Plugin",
};

/** Digests longer than this show their ends only. */
const SHOWN_DIGITS = 13;
const HEAD_DIGITS = 6;
const TAIL_DIGITS = 6;

/** A digest cut in the middle, so the start and the end stay readable. */
export function shortDigest(hex: string): string {
  return hex.length <= SHOWN_DIGITS ? hex : `${hex.slice(0, HEAD_DIGITS)}…${hex.slice(-TAIL_DIGITS)}`;
}

/** One line of the table. */
export interface IntegrityRow {
  algorithm: string;
  isWeak: boolean;
  expected: string;
  origin: string;
  status: string;
  isMismatch: boolean;
  /** The digest the file had, shown under a mismatch. */
  computed?: string;
}

/** How far verifying is, when the job is being verified. */
export type Verifying = { isVerifying: false } | { isVerifying: true; percent: number | undefined };

function statusText(checksum: ChecksumView, verifying: Verifying): string {
  switch (checksum.status) {
    case "unsupported":
      return "Unsupported algorithm";
    case "mismatch":
      return "Mismatch";
    case "verified":
      return checksum.verifiedAt === undefined ? "Verified" : `Verified ${formatAbsolute(checksum.verifiedAt)}`;
    case "unverified":
      return unverifiedText(verifying);
  }
}

function unverifiedText(verifying: Verifying): string {
  if (!verifying.isVerifying) {
    return "Not yet verified";
  }
  return verifying.percent === undefined ? "Verifying" : `Verifying ${verifying.percent}%`;
}

export function integrityRows(job: Pick<JobView, "checksums">, verifying: Verifying): IntegrityRow[] {
  return (job.checksums ?? []).map((checksum) => ({
    algorithm: algorithmLabel(checksum.algorithm),
    isWeak: checksum.isWeak,
    expected: checksum.expected,
    origin: ORIGINS[checksum.origin],
    status: statusText(checksum, verifying),
    isMismatch: checksum.status === "mismatch",
    ...(checksum.status === "mismatch" && checksum.actual !== undefined ? { computed: checksum.actual } : {}),
  }));
}
