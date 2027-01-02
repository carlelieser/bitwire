import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineApi, type JobLogView } from "../engine/rpc.gen";
import { RETRY_FIRST_MS, RETRY_LAST_MS } from "./retry";
import { watchLog } from "./logFeed";

function engine() {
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
  return { onLog: vi.fn(), onRead: vi.fn(), onFailure: vi.fn() };
}

function log(first: number, last: number, hasEarlier = false): JobLogView {
  return { hasEarlier, entries: Array.from({ length: last - first + 1 }, (_, index) => ({ seq: first + index, at: 1, level: "info", kind: "resumed" })) as JobLogView["entries"] };
}

describe("watchLog", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("asks for the whole log, then only what follows the last entry", async () => {
    const fake = engine();
    const heard = listener();
    const stop = watchLog(fake.api, { id: "j1", everyMs: 250 }, heard);

    fake.waiting[0]?.resolve({ log: log(1, 3) });
    await vi.advanceTimersByTimeAsync(250);
    fake.waiting[1]?.resolve({ log: log(4, 5) });
    await vi.advanceTimersByTimeAsync(250);

    expect(fake.calls).toEqual([
      ["job.get", { id: "j1", include: ["log"] }],
      ["job.get", { id: "j1", include: ["log"], logAfter: 3 }],
      ["job.get", { id: "j1", include: ["log"], logAfter: 5 }],
    ]);
    expect(heard.onLog.mock.calls.map(([state]) => state.entries.map((each: { seq: number }) => each.seq))).toEqual([[1, 2, 3], [1, 2, 3, 4, 5]]);
    stop();
  });

  it("reports what each read added, and nothing added by the first", async () => {
    const fake = engine();
    const heard = listener();
    const stop = watchLog(fake.api, { id: "j1", everyMs: 250 }, heard);
    fake.waiting[0]?.resolve({ log: log(1, 3) });
    await vi.advanceTimersByTimeAsync(250);
    fake.waiting[1]?.resolve({ log: log(4, 4) });
    await vi.advanceTimersByTimeAsync(0);

    expect(heard.onLog.mock.calls.map(([, added]) => added.length)).toEqual([0, 1]);
    stop();
  });

  it("does not report a read that changed nothing, but says it was read", async () => {
    const fake = engine();
    const heard = listener();
    const stop = watchLog(fake.api, { id: "j1", everyMs: 250 }, heard);
    fake.waiting[0]?.resolve({ log: log(1, 3) });
    await vi.advanceTimersByTimeAsync(250);
    fake.waiting[1]?.resolve({ log: { hasEarlier: false, entries: [] } });
    await vi.advanceTimersByTimeAsync(0);

    expect(heard.onLog).toHaveBeenCalledTimes(1);
    expect(heard.onRead).toHaveBeenCalledTimes(2);
    stop();
  });

  it("replaces a failure with its merged entry, then asks after the merged entry's seq", async () => {
    const fake = engine();
    const heard = listener();
    const failure = (seq: number, count: number) => ({ seq, at: 1, level: "warning", kind: "connection_failed", error: "network", message: "reset", count, firstAt: 1 });
    const stop = watchLog(fake.api, { id: "j1", everyMs: 250 }, heard);

    fake.waiting[0]?.resolve({ log: { hasEarlier: false, entries: [failure(1, 1)] } });
    await vi.advanceTimersByTimeAsync(250);
    fake.waiting[1]?.resolve({ log: { hasEarlier: false, entries: [failure(4, 2)] } });
    await vi.advanceTimersByTimeAsync(250);

    expect(fake.calls[2]).toEqual(["job.get", { id: "j1", include: ["log"], logAfter: 4 }]);
    expect(heard.onLog.mock.calls.at(-1)?.[0].entries).toEqual([failure(4, 2)]);
    stop();
  });

  it("reports an empty log that lost earlier entries, and keeps asking for the whole log", async () => {
    const fake = engine();
    const heard = listener();
    const stop = watchLog(fake.api, { id: "j1", everyMs: 250 }, heard);

    fake.waiting[0]?.resolve({ log: { hasEarlier: true, entries: [] } });
    await vi.advanceTimersByTimeAsync(250);

    expect(heard.onLog).toHaveBeenCalledWith({ entries: [], hasEarlier: true, gaps: [] }, []);
    expect(fake.calls[1]).toEqual(["job.get", { id: "j1", include: ["log"] }]);
    stop();
  });

  it("goes on from what the tab already shows", async () => {
    const fake = engine();
    const from = { entries: log(1, 3).entries, hasEarlier: false, gaps: [] };
    watchLog(fake.api, { id: "j1", everyMs: null, from }, listener());

    expect(fake.calls).toEqual([["job.get", { id: "j1", include: ["log"], logAfter: 3 }]]);
  });

  it("reads once without a period, and never two at once", async () => {
    const fake = engine();
    watchLog(fake.api, { id: "j1", everyMs: null }, listener());

    await vi.advanceTimersByTimeAsync(5000);
    expect(fake.calls).toHaveLength(1);
    fake.waiting[0]?.resolve({ log: log(1, 1) });
    await vi.advanceTimersByTimeAsync(5000);
    expect(fake.calls).toHaveLength(1);
  });

  it("ignores a reply that arrives after it was stopped, so another job's tab stays clean", async () => {
    const fake = engine();
    const heard = listener();
    watchLog(fake.api, { id: "j1", everyMs: 250 }, heard)();
    fake.waiting[0]?.resolve({ log: log(1, 3) });

    await vi.advanceTimersByTimeAsync(1000);
    expect(heard.onLog).not.toHaveBeenCalled();
    expect(heard.onRead).not.toHaveBeenCalled();
    expect(fake.calls).toHaveLength(1);
  });

  it("reports a failure and tries again; a reply with no log is a failure", async () => {
    const fake = engine();
    const heard = listener();
    const stop = watchLog(fake.api, { id: "j1", everyMs: 250 }, heard);
    fake.waiting[0]?.reject("gone");
    await vi.advanceTimersByTimeAsync(250);
    fake.waiting[1]?.resolve({});
    await vi.advanceTimersByTimeAsync(250);

    expect(heard.onFailure).toHaveBeenCalledTimes(2);
    expect(heard.onFailure.mock.calls[1]?.[0]).toEqual(new Error("job.get: j1"));
    expect(fake.calls).toHaveLength(3);
    stop();
  });

  it("retries a failed read of a job nothing is polling, waiting longer each time up to a bound", async () => {
    const fake = engine();
    const stop = watchLog(fake.api, { id: "j1", everyMs: null }, listener());

    for (const [attempt, delay] of [RETRY_FIRST_MS, 2_000, 4_000, 8_000, 16_000, RETRY_LAST_MS, RETRY_LAST_MS].entries()) {
      fake.waiting[attempt]?.reject("gone");
      await vi.advanceTimersByTimeAsync(delay - 1);
      expect(fake.calls).toHaveLength(attempt + 1);
      await vi.advanceTimersByTimeAsync(1);
      expect(fake.calls).toHaveLength(attempt + 2);
    }
    stop();
  });

  it("stops retrying after a good read", async () => {
    const fake = engine();
    const stop = watchLog(fake.api, { id: "j1", everyMs: null }, listener());
    fake.waiting[0]?.reject("gone");
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);
    fake.waiting[1]?.resolve({ log: log(1, 1) });
    await vi.advanceTimersByTimeAsync(RETRY_LAST_MS * 2);

    expect(fake.calls).toHaveLength(2);
    stop();
  });

  it("does not report a listener's own exception as an engine failure, and keeps polling", async () => {
    const fake = engine();
    const heard = listener();
    heard.onLog.mockImplementation(() => {
      throw new Error("render failed");
    });
    const unhandled: unknown[] = [];
    const hear = (reason: unknown) => void unhandled.push(reason);
    (globalThis as unknown as { process: { once: (event: string, listener: (reason: unknown) => void) => void } }).process.once("unhandledRejection", hear);
    const stop = watchLog(fake.api, { id: "j1", everyMs: 250 }, heard);
    fake.waiting[0]?.resolve({ log: log(1, 1) });
    await vi.advanceTimersByTimeAsync(250);

    expect(heard.onFailure).not.toHaveBeenCalled();
    expect(fake.calls).toHaveLength(2);
    expect(unhandled).toEqual([new Error("render failed")]);
    stop();
  });
});
