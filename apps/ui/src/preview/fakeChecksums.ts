// What the fake engine does with checksums: parse what it is given, and
// judge a downloaded file.

import { digestBytes } from "../checksum/algorithm";
import { parseChecksum } from "../checksum/text";
import type { AddEntry, ChecksumOriginView, ChecksumView } from "../engine/rpc.gen";
import { refused } from "./refusals";

/** A digest ending in this does not match the file; every other one does. */
export const MISMATCH_ENDING = "dead";

const WEAK = new Set(["md5", "sha1"]);

export function viewOf(text: string, origin: ChecksumOriginView): ChecksumView {
  const parsed = parseChecksum(text);
  if (parsed === undefined) {
    throw refused({ kind: "invalid_input" }, `${JSON.stringify(text)} is not a recognized checksum`);
  }
  const isBuiltIn = digestBytes(parsed.algorithm) !== undefined;
  return { algorithm: parsed.algorithm, expected: parsed.expected, origin, status: isBuiltIn ? "unverified" : "unsupported", isWeak: WEAK.has(parsed.algorithm) };
}

/** The checksums an added entry carries: the user's, then the published one, kept as found in its sidecar file. */
export function givenChecksums(entry: AddEntry): ChecksumView[] {
  const user = entry.checksum === undefined ? [] : [viewOf(entry.checksum, "user")];
  const published = entry.publishedChecksum === undefined ? [] : [viewOf(entry.publishedChecksum, "sidecar")];
  return [...user, ...published];
}

/** The checksums with the user's replaced by `text`, or removed by `null`. */
export function withUser(existing: readonly ChecksumView[] | undefined, text: string | null): ChecksumView[] {
  const others = (existing ?? []).filter((checksum) => checksum.origin !== "user");
  return text === null ? others : [viewOf(text, "user"), ...others];
}

/** Whether the engine would hash the file: some checksum is in an algorithm it has. */
export function isHashed(checksums: readonly ChecksumView[] | undefined): boolean {
  return (checksums ?? []).some((checksum) => checksum.status !== "unsupported");
}

/** Back to unverified, as when a file is fetched again, without the server's piece checksums. */
export function cleared(checksums: readonly ChecksumView[] | undefined): ChecksumView[] {
  return (checksums ?? []).filter((checksum) => checksum.range === undefined).map(({ actual: _actual, verifiedAt: _verifiedAt, ...rest }) => ({ ...rest, status: rest.status === "unsupported" ? "unsupported" : "unverified" }));
}

/** As a plain retry leaves them: a piece that failed is fetched and checked again, an ignored one stays. */
export function withoutFailedPieces(checksums: readonly ChecksumView[] | undefined): ChecksumView[] | undefined {
  return checksums?.filter((checksum) => checksum.range === undefined || checksum.status === "ignored");
}

function judged(checksum: ChecksumView, now: number): ChecksumView {
  if (checksum.status === "unsupported" || checksum.range !== undefined) {
    return checksum;
  }
  if (checksum.expected.endsWith(MISMATCH_ENDING)) {
    return { ...checksum, status: "mismatch", actual: `${checksum.expected.slice(0, -MISMATCH_ENDING.length)}beef` };
  }
  return { ...checksum, status: "verified", actual: checksum.expected, verifiedAt: now };
}

/** The checksums as verifying leaves them at `now`, and whether any differs. */
export function judge(checksums: readonly ChecksumView[] | undefined, now: number): { checksums: ChecksumView[]; isMismatch: boolean } {
  const found = (checksums ?? []).map((checksum) => judged(checksum, now));
  return { checksums: found, isMismatch: found.some((checksum) => checksum.status === "mismatch") };
}
