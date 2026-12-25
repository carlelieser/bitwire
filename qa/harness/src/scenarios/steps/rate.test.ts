import { expect, test } from "vitest";
import { describeRate, isWithin } from "./rate.ts";

test("a rate within ±3 % of the cap holds it, one past it does not", () => {
  expect(isWithin({ bytes: 60_000_000, seconds: 29.5, rate: 2_050_000 }, 2_000_000, 0.03)).toBe(true);
  expect(isWithin({ bytes: 60_000_000, seconds: 30, rate: 2_070_000 }, 2_000_000, 0.03)).toBe(false);
  expect(isWithin({ bytes: 60_000_000, seconds: 30, rate: 1_930_000 }, 2_000_000, 0.03)).toBe(false);
});

test("a rate is shown in MB/s with what it was measured from", () => {
  expect(describeRate({ bytes: 30_150_000, seconds: 15.0751, rate: 2_000_000 })).toBe("2.000 MB/s (30150000 bytes in 15.08 s)");
});
