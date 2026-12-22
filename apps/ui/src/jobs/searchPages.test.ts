import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { found, harness } from "../testing/searchModel";

const page = (nextCursor: string, ...ids: string[]) => ({ jobs: ids.map((id) => ({ id }) as JobView), nextCursor });

describe("a search reading pages", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("shows the first page when it arrives, reading until the last", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("report");
    await pause();

    await answer(page("j2", "j1", "j2"));
    expect(latest()).toMatchObject({ isReading: true, result: { query: "report", ids: new Set(["j1", "j2"]) } });
    expect(calls).toHaveLength(2);
    await answer(found("j3"));

    expect(latest()).toMatchObject({ isReading: false, result: { ids: new Set(["j1", "j2", "j3"]) } });
  });

  it("keeps the jobs it listed while a read of the same query comes in, and ends with the engine's answer", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("report");
    await pause();
    await answer(found("j1", "j2"));

    search.receive({ kind: "resync" });
    await pause();
    await answer(page("j1", "j1", "j3"));
    expect(latest().result?.ids).toEqual(new Set(["j1", "j2", "j3"]));
    await answer(found("j4"));

    expect(latest().result?.ids).toEqual(new Set(["j1", "j3", "j4"]));
  });

  it("stops at the next page boundary when the query changes, the engine goes away, or it is stopped", async () => {
    for (const supersede of [(model: ReturnType<typeof harness>) => model.search.setText("rep"), (model: ReturnType<typeof harness>) => model.search.setConnected(false), (model: ReturnType<typeof harness>) => model.search.stop()]) {
      const model = harness();
      model.search.setText("report");
      await model.pause();
      supersede(model);

      await model.answer(page("j1", "j1"));

      expect(model.calls).toHaveLength(1);
    }
  });

  it("does not list a job removed while pages came in, though a later page names it", async () => {
    const { search, latest, pause, answer } = harness();
    search.setText("report");
    await pause();
    await answer(page("j2", "j1", "j2"));

    search.receive({ kind: "removed", id: "j2" });
    expect(latest().result?.ids).toEqual(new Set(["j1"]));
    await answer(found("j2", "j3"));

    expect(latest().result?.ids).toEqual(new Set(["j1", "j3"]));
  });

  it("reads again from the start when the engine comes back", async () => {
    const { search, calls, latest, pause, answer } = harness();
    search.setText("report");
    await pause();
    search.setConnected(false);
    expect(latest().isReading).toBe(false);
    await answer(page("j1", "j1"));

    search.setConnected(true);
    await pause();

    expect(calls).toHaveLength(2);
    expect(calls[1]?.params).toEqual({ query: "report", limit: 1000 });
  });
});
