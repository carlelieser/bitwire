import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { EngineError } from "../engine/errors";
import { checkedRetention, countExpired } from "./fakeHistory";

const NOW = 1_700_000_000;
const DAY = 86_400;

function job(state: JobView["state"], completedAt?: number): JobView {
  return { state, ...(completedAt === undefined ? {} : { completedAt }) } as JobView;
}

const JOBS = [job("complete", NOW - 40 * DAY), job("complete", NOW - DAY), job("failed", NOW - 400 * DAY), job("complete", NOW - 50 * DAY)];

describe("countExpired", () => {
  it("counts the finished downloads past a number of days, and none for forever", () => {
    expect(countExpired(JOBS, "30d", NOW)).toEqual({ count: 2 });
    expect(countExpired(JOBS, "forever", NOW)).toEqual({ count: 0 });
  });

  it("counts the finished downloads beyond a number of items", () => {
    expect(countExpired(JOBS, "1 item", NOW)).toEqual({ count: 2 });
    expect(countExpired(JOBS, "500 items", NOW)).toEqual({ count: 0 });
  });

  it("refuses a value that is none of the forms, with its rule", () => {
    expect(ruleOf(() => countExpired(JOBS, "soon", NOW))).toEqual({ name: "notARetention" });
  });

  it("refuses a count that is not whole, and one outside the range of its unit, with the range", () => {
    expect(ruleOf(() => checkedRetention("1.5d"))).toEqual({ name: "notACount" });
    expect(ruleOf(() => checkedRetention("0d"))).toEqual({ name: "tooSmall", range: { unit: "days", min: 1, max: 36_500 } });
    expect(ruleOf(() => checkedRetention("36501d"))).toEqual({ name: "tooLarge", range: { unit: "days", min: 1, max: 36_500 } });
    expect(ruleOf(() => checkedRetention("1000001 items"))).toEqual({ name: "tooLarge", range: { unit: "items", min: 1, max: 1_000_000 } });
  });

  it("reads a value back as the engine does", () => {
    expect([" 30D", "1 ITEM", "2 items", "Forever"].map(checkedRetention)).toEqual(["30d", "1 item", "2 items", "forever"]);
  });

  it("also answers what a watched clock would remove, for days only", () => {
    const watch = { more: 3, remainingSeconds: 1_800 };

    expect(countExpired(JOBS, "30d", NOW, watch)).toEqual({ count: 2, pending: { count: 5, remainingSeconds: 1_800 } });
    expect(countExpired(JOBS, "1 item", NOW, watch)).toEqual({ count: 2 });
  });
});

function ruleOf(call: () => unknown): unknown {
  try {
    call();
  } catch (error) {
    return error instanceof EngineError ? error.data?.rule : error;
  }
  return undefined;
}
