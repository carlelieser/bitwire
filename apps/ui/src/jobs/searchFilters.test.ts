import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { changed, found, harness } from "../testing/searchModel";
import { SEARCH_DEBOUNCE_MS } from "./search";

const FAILED = { states: ["failed" as const] };

/** A search for failed jobs that has its answer: j1 and j2. */
async function failedJobs() {
  const model = harness();
  model.search.setFilters(FAILED);
  await model.pause();
  await model.answer(found("j1", "j2"));
  return model;
}

describe("a search by filters alone", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("reads with the filters and no query, after the pause, and lists what it finds", async () => {
    const { search, calls, latest, pause, answer } = harness();

    search.setFilters({ states: ["failed"], minSize: 5 });
    expect(latest()).toMatchObject({ query: "", isFiltered: true, isReading: true, result: null });
    await pause(SEARCH_DEBOUNCE_MS - 1);
    expect(calls).toEqual([]);
    await pause(1);
    expect(calls.map((call) => call.params)).toEqual([{ limit: 1000, states: ["failed"], minSize: 5 }]);
    await answer(found("j1"));

    expect(latest()).toMatchObject({ isFiltered: true, isReading: false, result: { ids: new Set(["j1"]) } });
  });

  it("sends the filters with a query, and drops the answer when a filter changes", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("report");
    search.setFilters(FAILED);
    await pause();
    await answer(found("j1"));
    expect(calls[0]?.params).toEqual({ query: "report", limit: 1000, states: ["failed"] });

    search.setFilters({ states: ["paused"] });
    expect(latest().result).toBeNull();
    await pause();
    await answer(found("j7"));

    expect(calls[1]?.params).toEqual({ query: "report", limit: 1000, states: ["paused"] });
    expect(latest().result?.ids).toEqual(new Set(["j7"]));
  });

  it("asks nothing again for the same filters, and shows the whole list when the last is cleared", async () => {
    const { search, calls, latest, pause } = await failedJobs();

    search.setFilters({ states: ["failed"] });
    await pause();
    expect(calls).toHaveLength(1);
    search.setFilters({});

    expect(latest()).toMatchObject({ isFiltered: false, result: null, isReading: false });
    await pause();
    expect(calls).toHaveLength(1);
  });

  it("never shows the answer to filters that are no longer in force", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setFilters(FAILED);
    await pause();
    search.setFilters({ states: ["paused"] });
    await pause();

    await answer(found("old"), 0);

    expect(latest().result).toBeNull();
    await answer(found("new"), calls.length - 1);
    expect(latest().result?.ids).toEqual(new Set(["new"]));
  });
});

describe("a search by filters reading what events touched", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("reads only the second of a job whose state changed, and lists it or not as the engine says", async () => {
    const { search, calls, latest, pause, answer } = await failedJobs();

    search.receive(changed("j1", 70, { isState: true }));
    search.receive(changed("j9", 71, { isState: true }));
    await pause();
    expect(calls.slice(1).map((call) => call.params)).toEqual([{ limit: 1000, states: ["failed"], addedSince: 70, addedBefore: 71 }]);
    await answer(found("j4"));
    await answer(found("j9"));

    expect(latest().result?.ids).toEqual(new Set(["j2", "j9"]));
    expect(calls).toHaveLength(3);
  });

  it("reads nothing for a state change when no state filter is on, or for a name change with no query", async () => {
    const model = harness();
    model.search.setFilters({ minSize: 5 });
    await model.pause();
    await model.answer(found("j1"));

    model.search.receive(changed("j1", 70, { isState: true }));
    model.search.receive(changed("j1", 70, { isName: true }));
    model.search.receive(changed("j1", 70, { isQueue: true }));
    await model.pause();

    expect(model.calls).toHaveLength(1);
  });

  it("reads a job whose total size became known only for a size filter, and a moved job only for a queue filter", async () => {
    const model = harness();
    model.search.setFilters({ maxSize: 9 });
    await model.pause();
    await model.answer(found("j1"));

    model.search.receive(changed("j2", 80, { isSize: true }));
    await model.pause();
    expect(model.calls[1]?.params).toEqual({ limit: 1000, maxSize: 9, addedSince: 80, addedBefore: 81 });
    await model.answer(found("j2"));
    expect(model.latest().result?.ids).toEqual(new Set(["j1", "j2"]));

    model.search.setFilters({ queue: "q1" });
    await model.pause();
    await model.answer(found("j1"));
    model.search.receive(changed("j3", 90, { isQueue: true }));
    model.search.receive(changed("j4", 91, { isSize: true }));
    await model.pause();

    expect(model.calls.slice(3).map((call) => call.params)).toEqual([{ limit: 1000, queue: "q1", addedSince: 90, addedBefore: 91 }]);
  });

  it("reads the whole answer again when more than eight jobs changed state", async () => {
    const { search, calls, pause } = await failedJobs();

    for (let created = 1; created <= 9; created += 1) {
      search.receive(changed(`r${created}`, created, { isState: true }));
    }
    await pause();

    expect(calls.slice(1).map((call) => call.params)).toEqual([{ limit: 1000, states: ["failed"] }]);
  });

  it("reads a changed job's second inside the date filter, and drops one added outside it without a read", async () => {
    const model = harness();
    model.search.setFilters({ states: ["failed"], addedSince: 100, addedBefore: 200 });
    await model.pause();
    await model.answer(found("j1", "j2"));

    model.search.receive(changed("j1", 50, { isState: true }));
    model.search.receive(changed("j3", 150, { isState: true }));
    await model.pause();

    expect(model.calls.slice(1).map((call) => call.params)).toEqual([{ limit: 1000, states: ["failed"], addedSince: 150, addedBefore: 151 }]);
    await model.answer(found("j3"));
    expect(model.latest().result?.ids).toEqual(new Set(["j2", "j3"]));
  });

  it("reads jobs added since the new one inside the date filter, and none added after it", async () => {
    const model = harness();
    model.search.setFilters({ addedSince: 100, addedBefore: 200 });
    await model.pause();
    await model.answer(found("j1"));

    model.search.receive({ kind: "added", createdAt: 50 });
    await model.pause();
    expect(model.calls[1]?.params).toEqual({ limit: 1000, addedSince: 100, addedBefore: 200 });
    await model.answer(found("j2"));
    model.search.receive({ kind: "added", createdAt: 250 });
    await model.pause();

    expect(model.calls).toHaveLength(2);
    expect(model.latest().result?.ids).toEqual(new Set(["j1", "j2"]));
  });
});
