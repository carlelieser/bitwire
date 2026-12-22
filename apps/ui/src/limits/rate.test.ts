import { describe, expect, it } from "vitest";

import { formatRate, parseRate } from "./rate";

describe("parseRate", () => {
  it.each([
    ["5", 5_000_000],
    ["500k", 500_000],
    ["500K", 500_000],
    ["5MB", 5_000_000],
    ["5 mb", 5_000_000],
    ["5MB/s", 5_000_000],
    ["5 Mbps", 5_000_000],
    ["2g", 2_000_000_000],
    ["100GB", 100_000_000_000],
    ["1.5M", 1_500_000],
    [".5m", 500_000],
    ["0.1k", 100],
    ["1KB", 1_000],
    ["512KiB", 524_288],
    ["1MiB/s", 1_048_576],
    ["1234567B", 1_234_567],
    ["0", 0],
    ["  7  ", 7_000_000],
  ])("reads %j as %i bytes per second", (text, bytes) => {
    expect(parseRate(text)).toBe(bytes);
  });

  it.each(["off", "OFF", " Unlimited ", "none"])("reads %j as no limit", (text) => {
    expect(parseRate(text)).toBeNull();
  });

  it.each(["", "  ", "fast", "five", "5x", "5 per second", "-5", "5.", "1e3", "MB", "5s", "1,5M", "5 M B", "off now"])("does not read %j as a rate", (text) => {
    expect(parseRate(text)).toBeUndefined();
  });
});

describe("formatRate", () => {
  it.each([
    [null, "Unlimited"],
    [1_000, "1 KB/s"],
    [500_000, "500 KB/s"],
    [1_000_000, "1 MB/s"],
    [5_000_000, "5 MB/s"],
    [1_500_000, "1.5 MB/s"],
    [1_234_567, "1.2 MB/s"],
    [999_949, "999.9 KB/s"],
    [999_960, "1 MB/s"],
    [999_000, "999 KB/s"],
    [100_000_000_000, "100 GB/s"],
    [2_500_000_000, "2.5 GB/s"],
    [524_288, "524.3 KB/s"],
    [900, "900 B/s"],
  ])("writes %j as %s", (bytes, text) => {
    expect(formatRate(bytes)).toBe(text);
  });

  it("writes what it reads", () => {
    for (const text of ["500k", "5M", "1.5M", "2G"]) {
      const bytes = parseRate(text);
      expect(parseRate(formatRate(bytes ?? null))).toBe(bytes);
    }
  });
});
