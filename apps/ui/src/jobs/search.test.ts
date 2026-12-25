import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { refused } from "../preview/refusals";
import { RETRY_FIRST_MS } from "../detail/retry";
import { found, harness } from "../testing/searchModel";
import { queryLimitOf, queryOf } from "./search";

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
    expect(latest().isReading).toBe(false);
    await pause();
    expect(calls).toHaveLength(1);
  });

  it("takes a text of nothing a person can see as no query: spaces, a zero-width space, a joiner, a byte order mark", async () => {
    const { search, calls, latest, pause } = harness();

    for (const text of ["\u200b", "  \u200b\u200c\u200d\u2060\ufeff ", "\u00ad\u3000"]) {
      search.setText(text);
      expect(latest()).toBeUndefined();
    }
    search.setText("a");
    search.setText("\u200b");
    await pause();

    expect(latest().query).toBe("");
    expect(calls).toEqual([]);
    expect(queryOf("\u200b report \u200b")).toBe("\u200b report \u200b");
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
    expect(latest().isReading).toBe(true);

    await answer(found("old"), 0);
    expect(latest().result).toBeNull();
    expect(latest().isReading).toBe(true);
    await answer(found("new"), 1);

    expect(calls).toHaveLength(2);
    expect(latest()).toMatchObject({ isReading: false, result: { query: "ab", ids: new Set(["new"]) } });
  });

  it("stops reading pages for a query that is gone", async () => {
    const { search, calls, pause, answer } = harness();
    search.setText("a");
    await pause();
    search.setText("");

    await answer({ jobs: [{ id: "j1" } as JobView], nextCursor: "j1" });

    expect(calls).toHaveLength(1);
  });

  it("holds no results of an earlier query once the query changes", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    await answer(found("j1"));

    search.setText("ab");

    expect(latest()).toMatchObject({ query: "ab", isReading: true, result: null });
  });

  it("takes a refused query as a limit, from the engine's data and not its message", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("one two");
    await pause();

    const queryLimit = { name: "tooManyWords", max: 16 } as const;
    await answer(refused({ kind: "invalid_params", field: "query", queryLimit }, "words: 17 > 16"));

    expect(latest()).toMatchObject({ refusal: queryLimit, failure: null, isReading: false, result: { query: "one two", ids: new Set() } });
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
    search.receive({ kind: "resync" });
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
    expect(latest().isReading).toBe(true);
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
    search.receive({ kind: "resync" });
    await pause(10_000);
    expect(calls).toHaveLength(1);
    expect(latest()).toMatchObject({ query: "ab", result: null });

    search.setConnected(true);
    await pause();
    expect(calls.map((call) => call.params.query)).toEqual(["a", "ab"]);
    await answer(found("j2"));

    expect(latest().result).toMatchObject({ query: "ab", ids: new Set(["j2"]) });
  });

  it("lists no match once the engine is back, until the new connection's answer comes (#441)", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    await answer(found("j1"));

    search.setConnected(false);
    expect(latest().result).toMatchObject({ ids: new Set(["j1"]) });
    search.setConnected(true);

    expect(latest()).toMatchObject({ query: "a", result: null, isReading: true });
    await pause();
    await answer(found("j2"));
    expect(latest().result).toMatchObject({ query: "a", ids: new Set(["j2"]) });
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

  it("lists nothing when the first read of a query fails, even if pages came, and nothing of it for the next text", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("a");
    await pause();
    await answer({ jobs: [{ id: "j1" } as JobView], nextCursor: "j1" });
    expect(latest().result?.ids).toEqual(new Set(["j1"]));

    await answer(refused({ kind: "storage", storage: "other" }, "disk"));
    expect(latest()).toMatchObject({ query: "a", result: null, isReading: false });
    expect(latest().failure).not.toBeNull();
    search.setText("ab");

    expect(latest()).toMatchObject({ query: "ab", result: null, failure: null });
  });
});
