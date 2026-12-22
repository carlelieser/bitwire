import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { RETRY_FIRST_MS } from "../detail/retry";
import { refused } from "../preview/refusals";
import { found, harness } from "../testing/searchModel";
import { SEARCH_DEBOUNCE_MS, SEARCH_MAX_WAIT_MS } from "./search";

async function answered() {
  const model = harness();
  model.search.setText("report");
  await model.pause();
  await model.answer(found("j1"));
  return model;
}

describe("when a search waits", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("reads at the latest the longest wait after the first event, however steadily events come", async () => {
    const { search, calls, pause } = await answered();
    const gap = SEARCH_DEBOUNCE_MS - 50;
    const events = Math.floor(SEARCH_MAX_WAIT_MS / gap);

    for (let count = 1; count < events; count += 1) {
      search.receive({ kind: "resync" });
      await pause(gap);
    }
    search.receive({ kind: "resync" });
    expect(calls).toHaveLength(1);
    await pause(SEARCH_MAX_WAIT_MS - (events - 1) * gap - 1);
    expect(calls).toHaveLength(1);
    await pause(1);

    expect(calls).toHaveLength(2);
  });

  it("says it is reading from the event that asks for the answer again until the answer is in", async () => {
    const { search, latest, pause, answer } = await answered();
    expect(latest().isReading).toBe(false);

    search.receive({ kind: "added", createdAt: 5 });
    expect(latest().isReading).toBe(true);
    await pause();
    expect(latest().isReading).toBe(true);
    await answer(found("j2"));

    expect(latest().isReading).toBe(false);
  });

  it("goes on saying it reads while an event that came during the read waits for its own", async () => {
    const { search, latest, pause, answer } = await answered();
    search.receive({ kind: "resync" });
    await pause();

    search.receive({ kind: "added", createdAt: 5 });
    await answer(found("j1"));

    expect(latest().isReading).toBe(true);
  });

  it("does not let events shorten the wait after a failed read", async () => {
    const { search, calls, pause, answer } = await answered();
    search.receive({ kind: "resync" });
    await pause();
    await answer(refused({ kind: "storage", storage: "other" }, "disk"));

    await pause(RETRY_FIRST_MS - SEARCH_DEBOUNCE_MS * 3);
    search.receive({ kind: "added", createdAt: 5 });
    await pause(SEARCH_DEBOUNCE_MS * 3 - 1);
    expect(calls).toHaveLength(2);
    await pause(1);

    expect(calls).toHaveLength(3);
    expect(calls[2]?.params).toEqual({ query: "report", limit: 1000 });
  });
});
