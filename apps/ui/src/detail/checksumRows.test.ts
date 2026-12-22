import { describe, expect, it } from "vitest";

import type { ChecksumView } from "../engine/rpc.gen";
import { formatAbsolute, formatAdded } from "../jobs/format";
import { hasServerChecksum, integrityRows, shortDigest, type Verifying } from "./checksumRows";

const NOW = 1_700_000_000;

const SHA256 = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const IDLE: Verifying = { isVerifying: false };

const checksum = (overrides: Partial<ChecksumView> = {}): ChecksumView => ({ algorithm: "sha256", expected: SHA256, origin: "user", status: "unverified", isWeak: false, ...overrides });
const only = (view: ChecksumView, verifying: Verifying = IDLE) => integrityRows({ checksums: [view] }, { verifying, now: NOW })[0];

describe("integrityRows", () => {
  it("has no rows for a job without checksums", () => {
    expect(integrityRows({}, { verifying: IDLE, now: NOW })).toEqual([]);
  });

  it("names the algorithm and the origin as people read them", () => {
    expect(only(checksum({ algorithm: "sha512", origin: "header" }))).toMatchObject({ algorithm: "SHA-512", origin: "Server header" });
    expect(["user", "header", "metalink", "sidecar", "plugin"].map((origin) => only(checksum({ origin: origin as ChecksumView["origin"] }))?.origin)).toEqual(["You", "Server header", "Metalink", "Sidecar file", "Plugin"]);
    expect(only(checksum({ algorithm: "xxh3", origin: "plugin" }))?.algorithm).toBe("xxh3");
  });

  it("says a checksum is not yet verified until the job verifies", () => {
    expect(only(checksum())?.status).toBe("Not yet verified");
  });

  it("follows the hashing while the job verifies", () => {
    expect(only(checksum(), { isVerifying: true, percent: 63 })?.status).toBe("Verifying 63%");
    expect(only(checksum(), { isVerifying: true, percent: undefined })?.status).toBe("Verifying");
  });

  it("says when the file matched", () => {
    expect(only(checksum({ status: "verified", verifiedAt: NOW - 30 }))?.status).toBe("Verified just now");
    expect(only(checksum({ status: "verified", verifiedAt: NOW - 720 }))).toMatchObject({ status: "Verified 12 min ago", statusTitle: formatAbsolute(NOW - 720) });
    expect(only(checksum({ status: "verified", verifiedAt: NOW - 3 * 86_400 }))?.status).toBe(`Verified ${formatAdded(NOW - 3 * 86_400, NOW)}`);
    expect(only(checksum({ status: "verified" }))?.status).toBe("Verified");
  });

  it("flags a mismatch and keeps the computed digest for the second line", () => {
    const row = only(checksum({ status: "mismatch", actual: "ab".repeat(32) }), { isVerifying: true, percent: 100 });

    expect(row).toMatchObject({ status: "Mismatch", isMismatch: true, computed: "ab".repeat(32) });
    expect(only(checksum({ status: "verified", actual: SHA256 }))?.computed).toBeUndefined();
  });

  it("names the bytes of a piece checksum, first to last", () => {
    const row = only(checksum({ origin: "header", status: "mismatch", range: [65_536, 1_114_112], actual: "ab".repeat(32) }));

    expect(row).toMatchObject({ bytes: "Bytes 65,536–1,114,111", status: "Mismatch", isMismatch: true, computed: "ab".repeat(32) });
    expect(only(checksum())?.bytes).toBeUndefined();
  });

  it("says a server's digest the job stopped checking is ignored, and why", () => {
    const row = only(checksum({ origin: "header", status: "ignored", range: [0, 4096], actual: "ab".repeat(32) }));

    expect(row).toMatchObject({ status: "Ignored", isMismatch: false, bytes: "Bytes 0–4,095" });
    expect(row?.reason).toBe("The server's digest of these bytes failed the same bytes twice, so it is no longer checked.");
    expect(row?.computed).toBeUndefined();
  });

  it("says a digest that covered more than was asked for is ignored, and why", () => {
    const row = only(checksum({ origin: "header", status: "ignored", range: [0, 8192] }));

    expect(row).toMatchObject({ status: "Ignored", isMismatch: false, bytes: "Bytes 0–8,191" });
    expect(row?.reason).toBe("The server sent this digest for more bytes than were asked for, so it is no longer checked.");
  });

  it("notes what a server's own checksum proves only when there is one", () => {
    expect(hasServerChecksum({ checksums: [checksum()] })).toBe(false);
    expect(hasServerChecksum({ checksums: [checksum(), checksum({ origin: "sidecar" })] })).toBe(true);
    expect(hasServerChecksum({ checksums: [checksum({ origin: "header" })] })).toBe(true);
  });

  it("leaves the note out when the server's only checksums are pieces it failed or the job ignores", () => {
    const ignored = checksum({ origin: "header", status: "ignored", range: [0, 4096] });
    const failed = checksum({ origin: "header", status: "mismatch", range: [0, 4096] });

    expect(hasServerChecksum({ checksums: [checksum(), ignored, failed] })).toBe(false);
    expect(hasServerChecksum({ checksums: [checksum({ origin: "header" }), ignored] })).toBe(true);
  });

  it("says an algorithm nothing provides is not enforced, even while verifying", () => {
    expect(only(checksum({ algorithm: "xxh3", status: "unsupported" }), { isVerifying: true, percent: 10 })?.status).toBe("Unsupported algorithm");
  });

  it("marks weak algorithms", () => {
    expect(only(checksum({ algorithm: "md5", isWeak: true }))?.isWeak).toBe(true);
    expect(only(checksum())?.isWeak).toBe(false);
  });
});

describe("shortDigest", () => {
  it("cuts a long digest in the middle and leaves a short one whole", () => {
    expect(shortDigest(SHA256)).toBe("9f86d0…f00a08");
    expect(shortDigest("00ff")).toBe("00ff");
  });
});
