// The downloads of the integrity scenario: one for each way the Integrity tab
// can read, and two that go on to verify while the page is open.

import type { ChecksumOriginView, ChecksumView } from "../engine/rpc.gen";
import { MISMATCH_ENDING } from "./fakeChecksums";
import { build, type SampleJobs, type Seed } from "./jobs";

const MB = 1_000_000;
const GB = 1_000 * MB;

/** The share of the file the held job has hashed. */
const HELD_SHARE = 0.63;

export const HELD_NAME = "verifying-63-percent.iso";

const SHA256 = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const SHA512 = "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e";
const SHA1 = "da39a3ee5e6b4b0d3255bfef95601890afd80709";
const MD5 = "d41d8cd98f00b204e9800998ecf8427e";
const XXH3 = "2d06800538d394c2";

function checksum(algorithm: string, expected: string, extra: Partial<ChecksumView> & { origin?: ChecksumOriginView } = {}): ChecksumView {
  return { algorithm, expected, origin: "user", status: "unverified", isWeak: algorithm === "md5" || algorithm === "sha1", ...extra };
}

const PIECE_DIGEST = "5d41402abc4b2a76b9719d911017c592";
const PIECE_ACTUAL = "7d793037a0760186574b0282f2f435e7";

/** The server's digest of the bytes `start` to `end`, from one response. */
function piece(start: number, end: number, extra: Partial<ChecksumView>): ChecksumView {
  return checksum("md5", PIECE_DIGEST, { origin: "header", range: [start, end], ...extra });
}

function seeds(now: number): Seed[] {
  const part = { totalBytes: GB, completedBytes: 400 * MB };
  const paused = { ...part, state: "paused" as const, pausedReason: "user" as const };
  const done = { totalBytes: 40 * MB, completedBytes: 40 * MB, completedAt: now - 600, state: "complete" as const };
  const live = { totalBytes: 36 * MB, completedBytes: 3 * MB, startedAt: now - 5, state: "active" as const, hasRanges: true };
  return [
    { ...paused, name: "unverified-sha256.iso", checksums: [checksum("sha256", SHA256)] },
    { name: HELD_NAME, state: "verifying", totalBytes: GB, completedBytes: GB, checksums: [checksum("sha256", SHA256)] },
    { ...done, name: "verified-two-origins.iso", checksums: [checksum("sha256", SHA256, { status: "verified", verifiedAt: now - 590 }), checksum("sha512", SHA512, { origin: "header", status: "verified", verifiedAt: now - 590 })] },
    { ...part, name: "failed-checksum-mismatch.iso", state: "failed", completedBytes: GB, error: { kind: "checksum_mismatch" }, checksums: [checksum("sha256", SHA256, { status: "mismatch", actual: `${SHA256.slice(0, -8)}0badc0de` }), checksum("sha512", SHA512, { origin: "metalink", status: "verified", verifiedAt: now - 30 })] },
    { ...paused, name: "unsupported-plugin-algorithm.iso", checksums: [checksum("xxh3", XXH3, { origin: "plugin", status: "unsupported" }), checksum("sha256", SHA256, { origin: "sidecar" })] },
    { ...done, name: "weak-md5-and-sha1.iso", checksums: [checksum("md5", MD5, { status: "verified", verifiedAt: now - 590 }), checksum("sha1", SHA1, { origin: "header", status: "verified", verifiedAt: now - 590 })] },
    { ...paused, name: "no-checksum.iso" },
    { ...part, name: "failed-blocks-in-segment-map.iso", state: "failed", completedBytes: 600 * MB, error: { kind: "checksum_mismatch" }, checksums: [checksum("sha256", SHA256), piece(300 * MB, 340 * MB, { status: "mismatch", actual: PIECE_ACTUAL })], segments: { size: GB, complete: [], failed: [[300 * MB, 340 * MB], [720 * MB, 728 * MB]] } },
    { ...done, name: "ignored-server-digest.iso", checksums: [checksum("sha256", SHA256, { status: "verified", verifiedAt: now - 590 }), piece(0, 4 * MB, { status: "ignored", actual: PIECE_ACTUAL })] },
    { ...done, name: "ignored-overreaching-digest.iso", checksums: [piece(0, 40 * MB, { status: "ignored" })] },
    { ...paused, name: "ignored-digest-not-yet-verified.iso", checksums: [checksum("sha256", SHA256), piece(0, 4 * MB, { status: "ignored", actual: PIECE_ACTUAL })] },
    { ...paused, name: "failed-blocks-paused.iso", completedBytes: 500 * MB, checksums: [checksum("sha256", SHA256, { origin: "header" })], segments: { size: GB, complete: [], failed: [[96 * MB, 112 * MB]] } },
    { ...live, name: "downloads-then-verifies.iso", checksums: [checksum("sha256", SHA256)] },
    { ...live, name: "downloads-then-mismatches.iso", checksums: [checksum("sha256", `${SHA256.slice(0, -MISMATCH_ENDING.length)}${MISMATCH_ENDING}`)] },
  ];
}

export function integrityJobs(now: number): SampleJobs {
  const jobs = build(seeds(now), now);
  const held = jobs.filter((entry) => entry.name === HELD_NAME).map((entry) => ({ id: entry.id, verifiedBytes: Math.floor(entry.completedBytes * HELD_SHARE) }));
  return { jobs, retrying: [], held };
}
