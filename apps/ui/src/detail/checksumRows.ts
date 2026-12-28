// What the Integrity tab says about a job's checksums (FEATURES §5 "Detail pane").

import { algorithmLabel } from "../checksum/algorithm";
import type { ChecksumOriginView, ChecksumView, JobView } from "../engine/rpc.gen";
import { formatAbsolute, formatAdded } from "../jobs/format";
import { message } from "../i18n";

const ORIGIN_IDS: Record<ChecksumOriginView, string> = {
  user: "detail-checksum-origin-user",
  header: "detail-checksum-origin-header",
  metalink: "detail-checksum-origin-metalink",
  sidecar: "detail-checksum-origin-sidecar",
  plugin: "detail-checksum-origin-plugin",
};

const SHOWN_DIGITS = 13;
const HEAD_DIGITS = 6;
const TAIL_DIGITS = 6;

export function shortDigest(hex: string): string {
  return hex.length <= SHOWN_DIGITS ? hex : `${hex.slice(0, HEAD_DIGITS)}…${hex.slice(-TAIL_DIGITS)}`;
}

export interface IntegrityRow {
  algorithm: string;
  isWeak: boolean;
  expected: string;
  origin: string;
  status: string;
  statusTitle?: string;
  isMismatch: boolean;
  computed?: string;
  bytes?: string;
  reason?: string;
}

const IGNORED_REASON_ID = "detail-checksum-ignored-reason";
/** Why a digest with no computed one is ignored: no read of the range asked for could check it. */
const OVERREACHING_REASON_ID = "detail-checksum-overreaching-reason";

function ignoredReason(checksum: ChecksumView): string {
  return message(checksum.actual === undefined ? OVERREACHING_REASON_ID : IGNORED_REASON_ID);
}

function bytesText([start, end]: number[]): string {
  return message("detail-checksum-bytes", { start: (start ?? 0).toLocaleString(), end: Math.max((end ?? 0) - 1, 0).toLocaleString() });
}

export type Verifying = { isVerifying: false } | { isVerifying: true; percent: number | undefined };

/** `now` is in Unix seconds. */
export interface Moment {
  verifying: Verifying;
  now: number;
}

function statusText(checksum: ChecksumView, moment: Moment): string {
  switch (checksum.status) {
    case "unsupported":
      return message("detail-checksum-unsupported");
    case "mismatch":
      return message("detail-checksum-mismatch");
    case "ignored":
      return message("detail-checksum-ignored");
    case "verified":
      return checksum.verifiedAt === undefined ? message("detail-checksum-verified") : verifiedText(checksum.verifiedAt, moment.now);
    case "unverified":
      return unverifiedText(moment.verifying);
  }
}

function verifiedText(at: number, now: number): string {
  const when = formatAdded(at, now);
  return when === "Just now" ? message("detail-checksum-verified-just-now") : message("detail-checksum-verified-at", { when });
}

function unverifiedText(verifying: Verifying): string {
  if (!verifying.isVerifying) {
    return message("detail-checksum-not-yet-verified");
  }
  return verifying.percent === undefined ? message("detail-checksum-verifying") : message("detail-checksum-verifying-percent", { percent: verifying.percent });
}

export function integrityRows(job: Pick<JobView, "checksums">, moment: Moment): IntegrityRow[] {
  return (job.checksums ?? []).map((checksum) => ({
    algorithm: algorithmLabel(checksum.algorithm),
    isWeak: checksum.isWeak,
    expected: checksum.expected,
    origin: message(ORIGIN_IDS[checksum.origin]),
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

export function serverChecksumNote(): string {
  return message("detail-checksum-server-note");
}
