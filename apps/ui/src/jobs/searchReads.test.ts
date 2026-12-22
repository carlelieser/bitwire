import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { refused } from "../preview/refusals";
import { found, harness } from "../testing/searchModel";
import { SEARCH_DEBOUNCE_MS } from "./search";

/** A search for "report" that has its answer: j1 and j2. */
async function answered() {
  const model = harness();
  model.search.setText("report");
  await model.pause();
  await model.answer(found("j1", "j2"));
  return model;
}

describe("a search reading what events touched", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("drops a removed job at once and reads nothing", async () => {
    const { search, calls, latest, pause } = await answered();

    search.receive({ kind: "removed", id: "j1" });
    await pause();

    expect(latest().result?.ids).toEqual(new Set(["j2"]));
    expect(calls).toHaveLength(1);
  });

  it("reads only the jobs added since the new one, after the pause, and keeps the rest", async () => {
    const { search, calls, latest, pause, answer } = await answered();

    search.receive({ kind: "added", createdAt: 500 });
    await pause(SEARCH_DEBOUNCE_MS - 1);
    expect(calls).toHaveLength(1);
    await pause(1);
    expect(calls[1]?.params).toEqual({ query: "report", limit: 1000, addedSince: 500 });
    await answer(found("j3"));

    expect(latest().result?.ids).toEqual(new Set(["j1", "j2", "j3"]));
  });

  it("reads the second a renamed job was added in, and lists it only if it matches there", async () => {
    const { search, calls, latest, pause, answer } = await answered();

    search.receive({ kind: "renamed", id: "j1", createdAt: 70 });
    search.receive({ kind: "renamed", id: "j9", createdAt: 71 });
    await pause();
    expect(calls.slice(1).map((call) => call.params)).toEqual([{ query: "report", limit: 1000, addedSince: 70, addedBefore: 71 }]);
    await answer(found("j4"));
    expect(calls.slice(2).map((call) => call.params)).toEqual([{ query: "report", limit: 1000, addedSince: 71, addedBefore: 72 }]);
    await answer(found("j9"));

    expect(latest().result?.ids).toEqual(new Set(["j2", "j9"]));
  });

  it("reads the whole answer again when events were lost, and when many jobs were renamed", async () => {
    const { search, calls, latest, pause, answer } = await answered();

    search.receive({ kind: "resync" });
    await pause();
    expect(calls[1]?.params).toEqual({ query: "report", limit: 1000 });
    await answer(found("j2"));
    expect(latest().result?.ids).toEqual(new Set(["j2"]));
    for (let created = 1; created <= 9; created += 1) {
      search.receive({ kind: "renamed", id: `r${created}`, createdAt: created });
    }
    await pause();

    expect(calls[2]?.params).toEqual({ query: "report", limit: 1000 });
  });

  it("reads what events touched during a read once it is done, and a job removed meanwhile stays gone", async () => {
    const { search, calls, latest, pause, answer } = await answered();
    search.receive({ kind: "resync" });
    await pause();

    search.receive({ kind: "added", createdAt: 600 });
    search.receive({ kind: "removed", id: "j1" });
    await pause();
    expect(calls).toHaveLength(2);
    await answer(found("j1", "j2"));
    expect(latest().result?.ids).toEqual(new Set(["j2"]));
    await pause();

    expect(calls[2]?.params).toEqual({ query: "report", limit: 1000, addedSince: 600 });
  });

  it("reads nothing for an event while there is no query", async () => {
    const { search, calls, pause } = harness();

    search.receive({ kind: "resync" });
    await pause();

    expect(calls).toEqual([]);
  });

  it("does not send a refused query again for an event or a return of the engine, only when its text changes", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("a b c");
    await pause();
    await answer(refused({ kind: "invalid_params", field: "query", queryLimit: { name: "tooManyWords", max: 2 } }, "words"));

    search.receive({ kind: "resync" });
    search.receive({ kind: "added", createdAt: 3 });
    search.setConnected(false);
    search.setConnected(true);
    await pause(10_000);
    expect(calls).toHaveLength(1);
    expect(latest().refusal).not.toBeNull();
    search.setText("a b");
    await pause();

    expect(calls).toHaveLength(2);
  });
});
