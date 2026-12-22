import { describe, expect, it } from "vitest";

import type { ChecksumStatus, ChecksumView } from "../engine/rpc.gen";
import { checksumStatusLabel, checksumStatusRank, listChecksumStatus } from "./checksumStatus";

const checksum = (status: ChecksumStatus): ChecksumView => ({ algorithm: "sha256", expected: "00", isWeak: false, origin: "user", status });

describe("the list's checksum status", () => {
  it("is a mismatch when any checksum failed", () => {
    expect(listChecksumStatus([checksum("verified"), checksum("mismatch")])).toBe("mismatch");
  });

  it("is verified only once every enforced checksum matched", () => {
    expect(listChecksumStatus([checksum("verified"), checksum("unverified")])).toBe("unverified");
    expect(listChecksumStatus([checksum("verified"), checksum("unsupported")])).toBe("verified");
  });

  it("counts a failed piece as a mismatch, and follows the whole-file checksum an ignored server digest relies on", () => {
    const piece = (status: ChecksumStatus): ChecksumView => ({ ...checksum(status), origin: "header", range: [0, 4096] });

    expect(listChecksumStatus([checksum("unverified"), piece("mismatch")])).toBe("mismatch");
    expect(listChecksumStatus([checksum("unverified"), piece("ignored")])).toBe("unverified");
    expect(listChecksumStatus([checksum("verified"), piece("ignored")])).toBe("verified");
    expect(listChecksumStatus([checksum("mismatch"), piece("ignored")])).toBe("mismatch");
  });

  it("is absent without a checksum the engine computes", () => {
    expect(listChecksumStatus(undefined)).toBeUndefined();
    expect(listChecksumStatus([checksum("unsupported")])).toBeUndefined();
    expect(listChecksumStatus([{ ...checksum("ignored"), origin: "header", range: [0, 4096] }])).toBeUndefined();
    expect(checksumStatusLabel(undefined)).toBe("");
  });

  it("sorts mismatches first and verified last", () => {
    const ranks = (["verified", "mismatch", "unverified"] as const).map(checksumStatusRank);

    expect(ranks).toEqual([2, 0, 1]);
    expect(checksumStatusRank(undefined)).toBeUndefined();
  });
});
