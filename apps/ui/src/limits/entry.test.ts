import { describe, expect, it } from "vitest";

import { fieldsFor, NOT_A_NUMBER, readEntry } from "./entry";

describe("fieldsFor", () => {
  it.each([
    [null, "", "MB"],
    [5_000_000, "5", "MB"],
    [1_500_000, "1.5", "MB"],
    [1_000_000, "1", "MB"],
    [999_000, "999", "KB"],
    [1_000, "1", "KB"],
    [1_048_576, "1.05", "MB"],
  ])("writes %s as %j %s", (bytes, amount, unit) => {
    expect(fieldsFor(bytes)).toEqual({ amount, unit });
  });
});

describe("readEntry", () => {
  // A rate outside what the engine takes is the engine's to refuse.
  it.each([
    ["5", "MB", 5_000_000],
    ["1.5", "MB", 1_500_000],
    ["500", "KB", 500_000],
    [" 2 ", "MB", 2_000_000],
    [".5", "KB", 500],
    ["0", "KB", 0],
    ["2m", "MB", 2_000_000],
    ["2m", "KB", 2_000_000],
    ["500k", "MB", 500_000],
    ["1.5 MB/s", "KB", 1_500_000],
  ] as const)("reads %j %s as %i bytes per second", (amount, unit, bytesPerSecond) => {
    expect(readEntry(amount, unit)).toEqual({ kind: "rate", bytesPerSecond });
  });

  it("reads nothing typed as empty, which is no mistake yet", () => {
    expect(readEntry("  ", "MB")).toEqual({ kind: "empty" });
  });

  it.each(["abc", "off", "-5", "1,5", "5 5", "1e3"])("refuses %j", (amount) => {
    expect(readEntry(amount, "KB")).toEqual({ kind: "invalid", message: NOT_A_NUMBER });
  });
});
