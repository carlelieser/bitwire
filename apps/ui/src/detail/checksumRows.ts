// What the Integrity tab says about a job's checksums (FEATURES §5 "Detail
// pane", F-4.1).

import { algorithmLabel } from "../checksum/algorithm";
import type { ChecksumOriginView, ChecksumView, JobView } from "../engine/rpc.gen";
import { formatAbsolute, formatAdded } from "../jobs/format";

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
  /** The absolute time of a verification, for the status's tooltip. */
  statusTitle?: string;
  isMismatch: boolean;
  /** The digest the file had, shown under a mismatch. */
  computed?: string;
  /** The bytes a piece checksum covers, under the algorithm. */
  bytes?: string;
  /** Why the engine no longer checks it, under an ignored status. */
  reason?: string;
}

const IGNORED_REASON = "The server's digest of these bytes failed the same bytes twice, so it is no longer checked.";
/** Why a digest with no computed one is ignored: no read of the range asked for could check it. */
const OVERREACHING_REASON = "The server sent this digest for more bytes than were asked for, so it is no longer checked.";

function ignoredReason(checksum: ChecksumView): string {
  return checksum.actual === undefined ? OVERREACHING_REASON : IGNORED_REASON;
}

/** "Bytes {first}–{last}" of the end-exclusive `range`. */
function bytesText([start, end]: number[]): string {
  return `Bytes ${(start ?? 0).toLocaleString()}–${Math.max((end ?? 0) - 1, 0).toLocaleString()}`;
}

/** How far verifying is, when the job is being verified. */
export type Verifying = { isVerifying: false } | { isVerifying: true; percent: number | undefined };

/** What the job is doing now, and the time, in Unix seconds. */
export interface Moment {
  verifying: Verifying;
  now: number;
}

/** "Verified {time}" writes the time as the Added column does. */
function statusText(checksum: ChecksumView, moment: Moment): string {
  switch (checksum.status) {
    case "unsupported":
      return "Unsupported algorithm";
    case "mismatch":
      return "Mismatch";
    case "ignored":
      return "Ignored";
    case "verified":
      return checksum.verifiedAt === undefined ? "Verified" : verifiedText(checksum.verifiedAt, moment.now);
    case "unverified":
      return unverifiedText(moment.verifying);
  }
}

function verifiedText(at: number, now: number): string {
  const when = formatAdded(at, now);
  return when === "Just now" ? "Verified just now" : `Verified ${when}`;
}

function unverifiedText(verifying: Verifying): string {
  if (!verifying.isVerifying) {
    return "Not yet verified";
  }
  return verifying.percent === undefined ? "Verifying" : `Verifying ${verifying.percent}%`;
}

export function integrityRows(job: Pick<JobView, "checksums">, moment: Moment): IntegrityRow[] {
  return (job.checksums ?? []).map((checksum) => ({
    algorithm: algorithmLabel(checksum.algorithm),
    isWeak: checksum.isWeak,
    expected: checksum.expected,
    origin: ORIGINS[checksum.origin],
    status: statusText(checksum, moment),
    ...(checksum.status === "verified" && checksum.verifiedAt !== undefined ? { statusTitle: formatAbsolute(checksum.verifiedAt) } : {}),
    isMismatch: checksum.status === "mismatch",
    ...(checksum.status === "mismatch" && checksum.actual !== undefined ? { computed: checksum.actual } : {}),
    ...(checksum.range === undefined ? {} : { bytes: bytesText(checksum.range) }),
    ...(checksum.status === "ignored" ? { reason: ignoredReason(checksum) } : {}),
  }));
}

const SERVER_ORIGINS: readonly ChecksumOriginView[] = ["header", "sidecar"];

/**
 * Whether a Verified status here says only that the server's file arrived intact (FEATURES §5 "Integrity").
 * A piece checksum never verifies anything: it records a server digest that failed, or one ignored.
 */
export function hasServerChecksum(job: Pick<JobView, "checksums">): boolean {
  return (job.checksums ?? []).some((checksum) => checksum.range === undefined && SERVER_ORIGINS.includes(checksum.origin));
}

export const SERVER_CHECKSUM_NOTE =
  "A checksum from the server, or from a file it publishes next to the download, shows the file arrived as that server sent it. It does not show who made the file; only a checksum from the publisher, entered as yours, does.";
