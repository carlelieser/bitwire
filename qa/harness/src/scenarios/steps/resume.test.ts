import { describe, expect, it } from "vitest";
import type { RequestRecord } from "../../fixtures/server.ts";
import { resumeEvidence } from "./resume.ts";

const MB = 1_000_000;
const request = (startedAt: number, range: string, bytesSent: number): RequestRecord =>
  ({ startedAt, at: startedAt + 1, range, bytesSent, status: 206, connection: startedAt, method: "GET", path: "/f" }) as RequestRecord;

describe("resumeEvidence", () => {
  it("accepts a restart at byte 0 for a segment that never received its first bytes", () => {
    const records = [request(1, "bytes=50000000-99999999", 10 * MB), request(2, "bytes=0-49999999", 0), request(10, "bytes=0-49999999", 50 * MB), request(11, "bytes=60000000-99999999", 40 * MB)];
    expect(resumeEvidence(records, { since: 5, size: 100 * MB }).isResumed).toBe(true);
  });

  it("rejects a restart at byte 0 when bytes from 0 had already arrived", () => {
    const records = [request(1, "bytes=0-99999999", 10 * MB), request(10, "bytes=0-99999999", 100 * MB)];
    expect(resumeEvidence(records, { since: 5, size: 100 * MB }).isResumed).toBe(false);
  });
});
