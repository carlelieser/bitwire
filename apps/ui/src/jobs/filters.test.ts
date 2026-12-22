import { describe, expect, it } from "vitest";

import { DATE_ORDER_PROBLEM, DATE_PROBLEM, isUnfiltered, NO_FILTERS, NOT_A_SIZE, resolveFilters, SIZE_ORDER_PROBLEM } from "./filters";

const resolve = (changes: Partial<typeof NO_FILTERS>, base: 1000 | 1024 = 1000) => resolveFilters({ ...NO_FILTERS, ...changes }, base);
const localSeconds = (year: number, month: number, day: number) => new Date(year, month - 1, day).getTime() / 1000;

describe("resolveFilters", () => {
  it("is no filter for empty fields", () => {
    expect(resolve({})).toEqual({ params: {}, count: 0, problems: {} });
  });

  it("names every engine state of each state ticked, as the sidebar groups them", () => {
    expect(resolve({ states: ["downloading", "failed"] }).params.states).toEqual(["starting", "resolving", "active", "verifying", "post_processing", "failed"]);
    expect(resolve({ states: ["completed", "paused", "queued", "waiting"] }).params.states).toEqual(["queued", "waiting", "complete", "paused"]);
  });

  it("takes the queue, and counts state, queue, date, and size once each", () => {
    const filters = resolve({ states: ["failed", "paused"], queue: "q1", addedFrom: "2026-03-01", addedTo: "2026-03-02", minSize: "1", maxSize: "2" });

    expect(filters.params.queue).toBe("q1");
    expect(filters.count).toBe(4);
    expect(resolve({ addedTo: "2026-03-02" }).count).toBe(1);
  });

  it("reads dates as whole days in the person's time zone, the last one included", () => {
    const { params } = resolve({ addedFrom: "2026-03-01", addedTo: "2026-03-31" });

    expect(params.addedSince).toBe(localSeconds(2026, 3, 1));
    expect(params.addedBefore).toBe(localSeconds(2026, 4, 1));
  });

  it("applies neither date of a range that is backwards, and none that is no day", () => {
    expect(resolve({ addedFrom: "2026-03-05", addedTo: "2026-03-04" })).toMatchObject({ params: {}, count: 0, problems: { date: { text: DATE_ORDER_PROBLEM, ends: ["first", "last"] } } });
    expect(resolve({ addedFrom: "2026-02-30" })).toMatchObject({ params: {}, problems: { date: { text: DATE_PROBLEM, ends: ["first"] } } });
    expect(resolve({ addedFrom: "2026-03-01", addedTo: "03/01/2026" }).problems.date).toEqual({ text: DATE_PROBLEM, ends: ["last"] });
    expect(resolve({ addedFrom: "2026-03-05", addedTo: "2026-03-05" }).problems).toEqual({});
  });

  it("reads sizes in the unit and base of the Size column, both bounds included", () => {
    expect(resolve({ minSize: "1.5", maxSize: "2", unit: "GB" }).params).toMatchObject({ minSize: 1_500_000_000, maxSize: 2_000_000_000 });
    expect(resolve({ minSize: "1", unit: "MB" }, 1024).params.minSize).toBe(1_048_576);
    expect(resolve({ maxSize: "0" }).params.maxSize).toBe(0);
  });

  it("applies neither size of a range that is backwards, and none that is no number", () => {
    expect(resolve({ minSize: "5", maxSize: "4" })).toMatchObject({ params: {}, problems: { size: { text: SIZE_ORDER_PROBLEM, ends: ["first", "last"] } } });
    for (const text of ["abc", "-1", "1,5", "1e3", "9".repeat(30)]) {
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
  });
});
