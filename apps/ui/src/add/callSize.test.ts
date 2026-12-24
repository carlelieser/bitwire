import { describe, expect, it } from "vitest";

import { isSplit } from "./callSize";
import type { Sums } from "./tally";

const LIMITS = { maxRows: 3, maxBytes: 100, maxIds: 2 };

/** Sums of `rows` rows of `bytes` in all, for the `skip` batch. */
const sums = (rows: number, bytes: number): Sums => ({
  amount: (key) => (key === "call-rows:skip" ? rows : key === "call-bytes:skip" ? bytes : 0),
  keys: () => [],
});

describe("isSplit", () => {
  it("calls one row past the bytes one call, as it is sent alone", () => {
    expect(isSplit(sums(1, 101), "skip", LIMITS)).toBe(false);
  });

  it("splits rows past the bytes or the rows a call takes, and no fewer", () => {
    expect(isSplit(sums(2, 101), "skip", LIMITS)).toBe(true);
    expect(isSplit(sums(4, 10), "skip", LIMITS)).toBe(true);
    expect(isSplit(sums(3, 100), "skip", LIMITS)).toBe(false);
  });
});
