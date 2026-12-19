import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { watchJob } from "./poll";

/** Answers each `job.get` when the test says so. */
function fakeEngine() {
  const waiting: { resolve: (job: unknown) => void; reject: (error: unknown) => void }[] = [];
  const calls: unknown[] = [];
  const api = new EngineApi({
    call: (method, params) => {
      calls.push([method, params]);
      return new Promise((resolve, reject) => waiting.push({ resolve, reject }));
    },
  });
  return { api, calls, waiting };
}

function listener() {
  return { onJob: vi.fn(), onFailure: vi.fn() };
}

describe("watchJob", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("reads again a period after each answer, never two at once", async () => {
    const engine = fakeEngine();
    const heard = listener();
    const stop = watchJob(engine.api, { id: "j1", everyMs: 250 }, heard);

    await vi.advanceTimersByTimeAsync(1000);
    expect(engine.calls).toEqual([["job.get", { id: "j1", include: ["segments", "connections"] }]]);

    engine.waiting[0]?.resolve({ id: "j1" });
    await vi.advanceTimersByTimeAsync(250);
    expect(heard.onJob).toHaveBeenCalledWith({ id: "j1" });
    expect(engine.calls).toHaveLength(2);
    stop();
  });

  it("reads once without a period", async () => {
    const engine = fakeEngine();
    watchJob(engine.api, { id: "j1", everyMs: null }, listener());
    engine.waiting[0]?.resolve({ id: "j1" });

    await vi.advanceTimersByTimeAsync(5000);
    expect(engine.calls).toHaveLength(1);
  });

  it("reports nothing after it stops, so a slow answer can't show the wrong job", async () => {
    const engine = fakeEngine();
    const heard = listener();
    watchJob(engine.api, { id: "j1", everyMs: 250 }, heard)();
    engine.waiting[0]?.resolve({ id: "j1" });

    await vi.advanceTimersByTimeAsync(1000);
    expect(heard.onJob).not.toHaveBeenCalled();
    expect(engine.calls).toHaveLength(1);
  });

  it("reports a failure and keeps trying", async () => {
    const engine = fakeEngine();
    const heard = listener();
    const stop = watchJob(engine.api, { id: "j1", everyMs: 250 }, heard);
    engine.waiting[0]?.reject("gone");

    await vi.advanceTimersByTimeAsync(250);
    expect(heard.onFailure).toHaveBeenCalledWith("gone");
    expect(engine.calls).toHaveLength(2);
    stop();
  });
});
