import { describe, expect, it } from "vitest";

import { intervals, median, summarize, sweep } from "./frames";

const REFRESH_120_HZ = 8.33;
const REFRESH_60_HZ = 16.67;

describe("intervals", () => {
  it("rounds a frame to a whole number of refresh intervals, and never to none", () => {
    expect(intervals(17.4, REFRESH_120_HZ)).toBe(2);
    expect(intervals(24.6, REFRESH_120_HZ)).toBe(3);
    expect(intervals(3, REFRESH_120_HZ)).toBe(1);
  });
});

describe("summarize", () => {
  it("takes the p99 by nearest rank and counts the frames over each limit", () => {
    const steady = Array.from({ length: 98 }, () => REFRESH_60_HZ);

    const report = summarize([...steady, 33.3, 66.6], REFRESH_60_HZ);

    expect(report).toMatchObject({ frames: 100, overBudget: 2, overLimit: 1 });
    expect(report.p99Ms).toBeCloseTo(33.34);
    expect(report.maxMs).toBeCloseTo(66.68);
  });

  it("reports nothing for no frames", () => {
    expect(summarize([], REFRESH_60_HZ)).toMatchObject({ frames: 0, p99Ms: 0, maxMs: 0 });
  });
});

describe("a run's budget", () => {
  const frames = (count: number, ms: number) => Array.from({ length: count }, () => ms);

  it("passes two refreshes at 120 Hz and one at 60 Hz, whatever the timer's jitter", () => {
    expect(summarize(frames(200, 17.4), REFRESH_120_HZ).isWithinBudget).toBe(true);
    expect(summarize(frames(200, 16.0), REFRESH_60_HZ).isWithinBudget).toBe(true);
  });

  it("fails when 2% of frames take a refresh more than the budget", () => {
    const late = [...frames(196, REFRESH_60_HZ), ...frames(4, 33.3)];

    expect(summarize(late, REFRESH_60_HZ).isWithinBudget).toBe(false);
  });

  it("fails on a frame over 50 ms and on no frames", () => {
    expect(summarize([...frames(500, REFRESH_120_HZ), 58.3], REFRESH_120_HZ).isWithinBudget).toBe(false);
    expect(summarize([], REFRESH_120_HZ).isWithinBudget).toBe(false);
  });
});

describe("median and sweep", () => {
  it("takes the middle frame", () => {
    expect(median([30, 8, 8, 9, 8])).toBe(8);
  });

  it("goes down the range and back", () => {
    expect([0, 50, 100, 150, 200, 250].map((distance) => sweep(distance, 100))).toEqual([0, 50, 100, 50, 0, 50]);
  });
});
