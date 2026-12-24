import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { countExpired } from "./fakeHistory";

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
    expect(() => countExpired(JOBS, "soon", NOW)).toThrow(/must be "forever"/);
  });
});
