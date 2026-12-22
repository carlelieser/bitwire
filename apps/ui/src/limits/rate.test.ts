import { describe, expect, it } from "vitest";

import labels from "./rateLabels.json";
import { formatRate, parseRate } from "./rate";

describe("parseRate", () => {
  it.each([
    ["5", 5_000_000],
    ["500k", 500_000],
    ["500K", 500_000],
    ["5m", 5_000_000],
    ["5MB", 5_000_000],
    ["5 MB/s", 5_000_000],
    ["5 mb / s", 5_000_000],
    ["1.5m", 1_500_000],
    ["1MiB", 1_048_576],
    ["512KiB", 524_288],
    ["2g", 2_000_000_000],
    ["1234B", 1_234],
    ["  10  ", 10_000_000],
    ["100KB", 100_000],
  ])("reads %j as %i bytes per second", (text, bytes) => {
    expect(parseRate(text)).toBe(bytes);
  });

  it.each(["off", "OFF", "unlimited", "none", " off "])("reads %j as no limit", (text) => {
    expect(parseRate(text)).toBeNull();
  });

  it.each(["", " ", "fast", "5x", "-5", "5 5", "1,5m", "m", "0", "0k", "0.0001k", "5 MB/", "99999999999999999999g"])("does not read %j as a rate", (text) => {
    expect(parseRate(text)).toBeUndefined();
  });

  it("leaves a rate the engine would refuse to the engine", () => {
    expect(parseRate("200g")).toBe(200_000_000_000);
    expect(parseRate("1b")).toBe(1);
  });
});

describe("formatRate", () => {
  it("writes no limit as Unlimited", () => {
    expect(formatRate(null)).toBe("Unlimited");
  });

  it.each(labels.cases as [number, string][])("writes %i bytes per second as %j", (bytes, text) => {
    expect(formatRate(bytes)).toBe(text);
  });

  it("writes what the person typed back the same way", () => {
    for (const text of ["5", "500k", "1.5m", "2g"]) {
      const bytes = parseRate(text) as number;
      expect(parseRate(formatRate(bytes))).toBe(bytes);
    }
  });
});
