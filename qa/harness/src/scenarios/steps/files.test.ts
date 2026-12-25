import { describe, expect, it } from "vitest";
import { bytesFetchedAgain, osSize, rangeStart } from "./files.ts";

const record = (range: string | null, bytesSent: number) => ({
  startedAt: 0,
  at: 0,
  connection: 1,
  method: "GET",
  path: "/files/large.bin",
  range,
  status: 206,
  bytesSent,
  headers: {},
});

describe("scenario file arithmetic", () => {
  it("writes sizes in each OS's convention with one decimal", () => {
    expect(osSize(1_500_000, "macos")).toBe("1.5 MB");
    expect(osSize(1_500_000, "linux")).toBe("1.4 MB");
    expect(osSize(200_000_000, "windows")).toBe("190.7 MB");
  });

  it("counts bytes sent beyond the file's size as fetched again", () => {
    expect(bytesFetchedAgain([record("bytes=0-0", 1), record(null, 100), record("bytes=60-99", 40)], 100)).toBe(41);
  });

  it("reads where a request's range starts", () => {
    expect(rangeStart(record("bytes=500-", 0))).toBe(500);
    expect(rangeStart(record(null, 0))).toBe(0);
  });
});
