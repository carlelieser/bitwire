import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { ALL } from "../sidebar/views";
import { DATE_ORDER_PROBLEM, DATE_PROBLEM, DATE_YEAR_PROBLEM, filterResolver, filterSource, filtersForView, isUnfiltered, NO_FILTERS, NOT_A_SIZE, resolveFilters, SIZE_ORDER_PROBLEM } from "./filters";

const resolve = (changes: Partial<typeof NO_FILTERS>, base: 1000 | 1024 = 1000) => resolveFilters({ ...NO_FILTERS, ...changes }, base);

beforeAll(() => void vi.stubEnv("TZ", "America/New_York"));
afterAll(() => void vi.unstubAllEnvs());

describe("resolveFilters", () => {
  it("is no filter for empty fields", () => {
    expect(resolve({})).toEqual({ params: {}, count: 0, problems: {} });
  });

  it("names every engine state of each state ticked, as the sidebar groups them", () => {
    expect(resolve({ states: ["downloading", "failed"] }).params.states).toEqual(["starting", "resolving", "active", "verifying", "post_processing", "failed"]);
    expect(resolve({ states: ["completed", "paused", "queued", "waiting"] }).params.states).toEqual(["queued", "waiting", "complete", "paused"]);
  });

  it("takes the queue and the category, and counts state, queue, category, date, and size once each", () => {
    const filters = resolve({ states: ["failed", "paused"], queue: "q1", category: "audio", addedFrom: "2026-03-01", addedTo: "2026-03-02", minSize: "1", maxSize: "2" });

    expect(filters.params.queue).toBe("q1");
    expect(filters.params.category).toBe("audio");
    expect(filters.count).toBe(5);
    expect(resolve({ category: "audio" }).count).toBe(1);
    expect(resolve({ addedTo: "2026-03-02" }).count).toBe(1);
  });

  it("reads dates as whole days in the person's time zone, the last one included", () => {
    expect(resolve({ addedFrom: "2026-06-15", addedTo: "2026-06-15" }).params).toEqual({ addedSince: 1781496000, addedBefore: 1781582400 });
  });

  it("makes the day the spring clocks go forward 23 hours long", () => {
    expect(resolve({ addedFrom: "2026-03-08", addedTo: "2026-03-08" }).params).toEqual({ addedSince: 1772946000, addedBefore: 1773028800 });
    expect(resolve({ addedFrom: "2026-03-07", addedTo: "2026-03-09" }).params).toEqual({ addedSince: 1772859600, addedBefore: 1773115200 });
  });

  it("makes the day the autumn clocks go back 25 hours long", () => {
    expect(resolve({ addedFrom: "2026-11-01", addedTo: "2026-11-01" }).params).toEqual({ addedSince: 1793505600, addedBefore: 1793595600 });
    expect(resolve({ addedFrom: "2026-10-31", addedTo: "2026-11-02" }).params).toEqual({ addedSince: 1793419200, addedBefore: 1793682000 });
  });

  it("applies neither date of a range that is backwards, and none that is no day", () => {
    expect(resolve({ addedFrom: "2026-03-05", addedTo: "2026-03-04" })).toMatchObject({ params: {}, count: 0, problems: { date: { text: DATE_ORDER_PROBLEM, ends: ["first", "last"] } } });
    expect(resolve({ addedFrom: "2026-02-30" })).toMatchObject({ params: {}, problems: { date: { text: DATE_PROBLEM, ends: ["first"] } } });
    expect(resolve({ addedFrom: "2026-03-01", addedTo: "03/01/2026" }).problems.date).toEqual({ text: DATE_PROBLEM, ends: ["last"] });
    expect(resolve({ addedFrom: "2026-03-05", addedTo: "2026-03-05" }).problems).toEqual({});
  });

  it("refuses a month that is not 1 to 12 instead of rolling it into the next year", () => {
    for (const text of ["2026-00-15", "2026-13-15", "2026-99-01"]) {
      expect(resolve({ addedFrom: text })).toMatchObject({ params: {}, count: 0, problems: { date: { text: DATE_PROBLEM, ends: ["first"] } } });
    }
    expect(resolve({ addedTo: "2026-12-31" }).params).toEqual({ addedBefore: 1798779600 });
    expect(resolve({ addedFrom: "2026-02-00" }).problems.date?.text).toBe(DATE_PROBLEM);
  });

  it("refuses a year below 1000 or of five digits, and says what is accepted", () => {
    for (const text of ["0099-03-01", "0999-12-31", "12026-03-01", "275760-09-13"]) {
      expect(resolve({ addedTo: text })).toMatchObject({ params: {}, problems: { date: { text: DATE_YEAR_PROBLEM, ends: ["last"] } } });
    }
    expect(resolve({ addedFrom: "1000-01-01" }).problems).toEqual({});
  });

  it("reads sizes in the unit and base of the Size column, both bounds included", () => {
    expect(resolve({ minSize: "1.5", maxSize: "2", unit: "GB" }).params).toMatchObject({ minSize: 1_500_000_000, maxSize: 2_000_000_000 });
    expect(resolve({ minSize: "1", unit: "MB" }, 1024).params.minSize).toBe(1_048_576);
    expect(resolve({ maxSize: "0" }).params.maxSize).toBe(0);
  });

  it("reads a leading or trailing point, spaces around the amount, and a decimal comma", () => {
    for (const text of [".5", "0.5", "  .5 ", "0,5", " 0,5"]) {
      expect(resolve({ minSize: text, unit: "GB" })).toMatchObject({ params: { minSize: 500_000_000 }, problems: {} });
    }
    expect(resolve({ maxSize: "5." }).params.maxSize).toBe(5_000_000);
    expect(resolve({ minSize: "   " })).toMatchObject({ params: {}, count: 0, problems: {} });
  });

  it("applies neither size of a range that is backwards, and none that is no number", () => {
    expect(resolve({ minSize: "5", maxSize: "4" })).toMatchObject({ params: {}, problems: { size: { text: SIZE_ORDER_PROBLEM, ends: ["first", "last"] } } });
    for (const text of ["abc", "-1", "1,5,5", "1e3", ".", "1.2.3", "9".repeat(30)]) {
      expect(resolve({ minSize: text, unit: "GB" })).toMatchObject({ params: {}, problems: { size: { text: NOT_A_SIZE, ends: ["first"] } } });
    }
  });

  it("keeps a problem of one field from holding back the others", () => {
    const filters = resolve({ states: ["failed"], addedFrom: "x", minSize: "1" });

    expect(filters.params).toEqual({ states: ["failed"], minSize: 1_000_000 });
    expect(filters.count).toBe(2);
  });
});

describe("isUnfiltered", () => {
  it("holds for empty fields whatever the unit, and not for text left in one", () => {
    expect(isUnfiltered(NO_FILTERS)).toBe(true);
    expect(isUnfiltered({ ...NO_FILTERS, unit: "GB" })).toBe(true);
    expect(isUnfiltered({ ...NO_FILTERS, minSize: "x" })).toBe(false);
    const touched: Partial<typeof NO_FILTERS>[] = [{ states: ["failed"] }, { queue: "q1" }, { category: "audio" }, { addedFrom: "2026-03-01" }, { addedTo: "2026-03-01" }, { maxSize: "1" }];
    for (const change of touched) {
      expect(isUnfiltered({ ...NO_FILTERS, ...change })).toBe(false);
    }
  });
});

describe("filterSource", () => {
  const job = { createdAt: 1781496000 - 1 } as JobView;

  it("reads the days in the time zone of the moment it is asked, and keeps its answer while nothing changed", () => {
    const fields = { ...NO_FILTERS, addedFrom: "2026-06-15" };
    const source = filterSource(() => fields, 1000);

    const inNewYork = source();
    expect(source()).toBe(inNewYork);
    expect(inNewYork?.(job)).toBe(false);
    vi.stubEnv("TZ", "Asia/Tokyo");
    const inTokyo = source();

    expect(inTokyo).not.toBe(inNewYork);
    expect(inTokyo?.(job)).toBe(true);
    vi.stubEnv("TZ", "America/New_York");
  });

  it("is no filter while the fields hold none", () => {
    expect(filterSource(() => NO_FILTERS, 1000)()).toBeNull();
  });
});

describe("filterResolver", () => {
  it("reads the days in the time zone of the moment it is asked, and keeps its answer while nothing changed", () => {
    const fields = { ...NO_FILTERS, addedFrom: "2026-06-15" };
    const resolve = filterResolver(1000);

    const inNewYork = resolve(fields);
    expect(resolve(fields)).toBe(inNewYork);
    vi.stubEnv("TZ", "Asia/Tokyo");
    const inTokyo = resolve(fields);

    expect(inTokyo).not.toBe(inNewYork);
    expect((inTokyo.params.addedSince ?? 0) < (inNewYork.params.addedSince ?? 0)).toBe(true);
    vi.stubEnv("TZ", "America/New_York");
  });
});

describe("filtersForView", () => {
  const set = { ...NO_FILTERS, states: ["failed" as const], category: "audio", queue: "q1", minSize: "5" };

  it("drops the state filter in a state view and the category filter in a category view, and nothing else", () => {
    expect(filtersForView(set, { kind: "state", state: "paused" })).toEqual({ ...set, states: [] });
    expect(filtersForView(set, { kind: "category", id: "video" })).toEqual({ ...set, category: "" });
  });

  it("keeps every filter in All and in a queue view, as the same object", () => {
    expect(filtersForView(set, ALL)).toBe(set);
    expect(filtersForView(set, { kind: "queue", id: "q1" })).toBe(set);
  });
});
