import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import type { EngineApi, JobListParams, JobView, ListResult } from "../engine/rpc.gen";
import { refused } from "../preview/refusals";
import { RETRY_FIRST_MS } from "../detail/retry";
import { JobSearch, queryLimitOf, SEARCH_DEBOUNCE_MS, type SearchState } from "./search";

const found = (...ids: string[]): ListResult => ({ jobs: ids.map((id) => ({ id }) as JobView) });

/** A `job.list` that answers when the test says so. */
function harness() {
  const calls: { params: JobListParams; answer: (result: ListResult | Error) => void }[] = [];
  const api = {
    jobList: (params: JobListParams) =>
      new Promise<ListResult>((resolve, reject) => {
        calls.push({ params, answer: (result) => (result instanceof Error ? reject(result) : resolve(result)) });
      }),
  } as unknown as EngineApi;
  const states: SearchState[] = [];
  const search = new JobSearch(api, (state) => states.push(state));
  const latest = () => states.at(-1) as SearchState;
  const answer = async (result: ListResult | Error, call = calls.length - 1) => {
    calls[call]?.answer(result);
    await vi.advanceTimersByTimeAsync(0);
  };
  const pause = (ms = SEARCH_DEBOUNCE_MS) => vi.advanceTimersByTimeAsync(ms);
  return { search, calls, latest, answer, pause };
}

const MEMBERSHIP_EVENTS = ["job.added", "job.updated", "job.state", "job.removed", "events.resync"];
const event = (method: string) => ({ method, params: {} });

describe("JobSearch", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("reads once, 150 ms after the last keystroke", async () => {
    const { search, calls, pause } = harness();

    search.setText("re");
    await pause(100);
    search.setText("rep");
    await pause(100);
    expect(calls).toEqual([]);
    await pause(50);

    expect(calls.map((call) => call.params)).toEqual([{ query: "rep", limit: 1000 }]);
  });

  it("shows the whole list at once for a query without text, and cancels the read that waited", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("report");
    await pause();
    await answer(found("j1"));
    expect(latest().result?.query).toBe("report");

    search.setText("rep");
    search.setText("  ");

    expect(latest().result).toBeNull();
    expect(latest().isPending).toBe(false);
    await pause();
    expect(calls).toHaveLength(1);
  });

  it("reads every page of the answer", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("report");
    await pause();

    await answer({ jobs: [{ id: "j1" } as JobView], nextCursor: "j1" });
    await answer(found("j2"));

    expect(calls.map((call) => call.params)).toEqual([{ query: "report", limit: 1000 }, { query: "report", limit: 1000, cursor: "j1" }]);
    expect([...(latest().result?.ids ?? [])]).toEqual(["j1", "j2"]);
  });

  it("never shows the answer to an older query, whichever order they come in", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    search.setText("ab");
    await pause();
    expect(latest().isPending).toBe(true);

    await answer(found("old"), 0);
    expect(latest().result).toBeNull();
    expect(latest().isPending).toBe(true);
    await answer(found("new"), 1);

    expect(calls).toHaveLength(2);
    expect(latest()).toMatchObject({ isPending: false, result: { query: "ab", ids: new Set(["new"]) } });
  });

  it("stops reading pages for a query that is gone", async () => {
    const { search, calls, pause, answer } = harness();
    search.setText("a");
    await pause();
    search.setText("");

    await answer({ jobs: [{ id: "j1" } as JobView], nextCursor: "j1" });

    expect(calls).toHaveLength(1);
  });

  it("keeps the earlier results while the next query is pending", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    await answer(found("j1"));

    search.setText("ab");

    expect(latest()).toMatchObject({ isPending: true, result: { query: "a" } });
  });

  it("reads again, after the pause, when a job is added, changed, moved on, removed, or events were lost", async () => {
    const { search, calls, pause, answer } = harness();
    search.setText("report");
    await pause();
    await answer(found("j1"));

    for (const [index, method] of MEMBERSHIP_EVENTS.entries()) {
      search.receive(event(method));
      await pause(SEARCH_DEBOUNCE_MS - 1);
      expect(calls).toHaveLength(index + 1);
      await pause(1);
      await answer(found("j1"));
    }

    expect(calls).toHaveLength(MEMBERSHIP_EVENTS.length + 1);
  });

  it("does not read again for progress, or when it has no query", async () => {
    const { search, calls, pause, answer } = harness();
    search.receive(event("job.added"));
    search.setText("report");
    await pause();
    await answer(found("j1"));

    search.receive(event("job.progress"));
    await pause();

    expect(calls).toHaveLength(1);
  });

  it("reads again after an answer when an event came while it was read", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("report");
    await pause();

    search.receive(event("job.added"));
    await pause();
    expect(calls).toHaveLength(1);
    await answer(found("j1"));
    expect(latest().result?.ids).toEqual(new Set(["j1"]));
    await pause();

    expect(calls).toHaveLength(2);
    await answer(found("j1", "j2"));
    expect(latest().result?.ids).toEqual(new Set(["j1", "j2"]));
  });

  it("takes a refused query as a limit, from the engine's data and not its message", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("one two");
    await pause();

    const queryLimit = { name: "tooManyWords", max: 16 } as const;
    await answer(refused({ kind: "invalid_params", field: "query", queryLimit }, "words: 17 > 16"));

    expect(latest()).toMatchObject({ refusal: queryLimit, failure: null, isPending: false, result: { query: "one two", ids: new Set() } });
  });

  it("does not take a refusal of anything else as a limit", () => {
    const queryLimit = { name: "tooLong", maxBytes: 1_024 } as const;
    expect(queryLimitOf(refused({ kind: "invalid_params", field: "query", queryLimit }, "x"))).toEqual(queryLimit);
    expect(queryLimitOf(refused({ kind: "invalid_params", field: "maxConnections", queryLimit }, "x"))).toBeUndefined();
    expect(queryLimitOf(refused({ kind: "invalid_params", field: "query" }, "x"))).toBeUndefined();
    expect(queryLimitOf(new Error("x"))).toBeUndefined();
  });

  it("clears a refusal when the text changes", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    await answer(refused({ kind: "invalid_params", field: "query", queryLimit: { name: "tooLong", maxBytes: 1_024 } }, "x"));

    search.setText("ab");

    expect(latest().refusal).toBeNull();
  });

  it("keeps the earlier results after a failed read, and reads again after a delay that doubles", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    await answer(found("j1"));
    search.receive(event("job.added"));
    await pause();

    await answer(refused({ kind: "storage", storage: "other" }, "disk"));
    expect(latest().failure).not.toBeNull();
    expect(latest().result?.ids).toEqual(new Set(["j1"]));
    await pause(RETRY_FIRST_MS - 1);
    expect(calls).toHaveLength(2);
    await pause(1);
    expect(calls).toHaveLength(3);
    await answer(refused({ kind: "storage", storage: "other" }, "disk"));
    await pause(2 * RETRY_FIRST_MS);
    expect(calls).toHaveLength(4);
    await answer(found("j1", "j2"));

    expect(latest()).toMatchObject({ failure: null, result: { ids: new Set(["j1", "j2"]) } });
  });

  it("shows no failure of a read for a query that is no longer the query", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    search.setText("ab");
    await pause();

    await answer(refused({ kind: "storage", storage: "other" }, "disk"), 0);

    expect(latest().failure).toBeNull();
    expect(latest().isPending).toBe(true);
  });

  it("starts the delays between tries again for a new query", async () => {
    const { search, calls, pause, answer } = harness();
    search.setText("a");
    await pause();
    await answer(refused({ kind: "storage", storage: "other" }, "disk"));
    await pause(RETRY_FIRST_MS);
    await answer(refused({ kind: "storage", storage: "other" }, "disk"));

    search.setText("ab");
    await pause();
    await answer(refused({ kind: "storage", storage: "other" }, "disk"));
    await pause(RETRY_FIRST_MS);

    expect(calls).toHaveLength(4);
  });

  it("reads nothing while the engine is away, and again once it is back", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    await answer(found("j1"));

    search.setConnected(false);
    search.setText("ab");
    search.receive(event("job.added"));
    await pause(10_000);
    expect(calls).toHaveLength(1);
    expect(latest().result?.query).toBe("a");

    search.setConnected(true);
    await pause();
    expect(calls.map((call) => call.params.query)).toEqual(["a", "ab"]);
    await answer(found("j2"));

    expect(latest().result).toMatchObject({ query: "ab", ids: new Set(["j2"]) });
  });

  it("says nothing of a read the engine's going away cut off, and reads again once it is back", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    search.setConnected(false);

    await answer(new LinkError({ kind: "closed", cause: "gone" }));
    expect(latest().failure).toBeNull();
    await pause(60_000);
    expect(calls).toHaveLength(1);
    search.setConnected(true);
    await pause();

    expect(calls).toHaveLength(2);
  });

  it("reports nothing after it is stopped", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("a");
    await pause();

    search.stop();
    await answer(found("j1"));

    expect(latest().result).toBeNull();
  });
});
