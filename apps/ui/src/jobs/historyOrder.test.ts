import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { EngineStatus } from "../engine/rpc.gen";
import { createHistory } from "./history";

function status(hasHadJobs: boolean): EngineStatus {
  return { version: "1", runningJobs: 0, queuedJobs: 0, pausedJobs: 0, hasHadJobs };
}

const disposers: (() => void)[] = [];
afterEach(() => {
  disposers.splice(0).forEach((dispose) => dispose());
  vi.useRealTimers();
});

/** Two reads out at once, the second begun by the engine asking for a fresh read. */
function twoReads() {
  vi.useFakeTimers();
  const reads: { resolve: (status: EngineStatus) => void; reject: (error: unknown) => void }[] = [];
  const engineStatus = () => new Promise<EngineStatus>((resolve, reject) => reads.push({ resolve, reject }));
  const listeners: ((notification: { method: string; params: unknown }) => void)[] = [];
  const events: string[] = [];
  const history = createRoot((dispose) => {
    disposers.push(dispose);
    return createHistory({ api: { engineStatus }, transport: { listen: (listener) => (listeners.push(listener), () => undefined) } }, () => false, { failed: () => events.push("failed"), recovered: () => events.push("recovered") });
  });
  listeners.forEach((listener) => listener({ method: "events.resync", params: { seq: 1 } }));
  return { history, reads, events };
}

describe("createHistory when replies arrive out of order", () => {
  it("keeps the value unknown, the failure shown and the retry waiting when an older read answers after a newer one failed", async () => {
    const engine = twoReads();
    engine.reads[1]?.reject(new Error("gone"));
    await vi.advanceTimersByTimeAsync(0);

    engine.reads[0]?.resolve(status(true));
    await vi.advanceTimersByTimeAsync(0);

    expect(engine.history()).toBeUndefined();
    expect(engine.events).toEqual(["failed"]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(engine.reads).toHaveLength(3);
  });

  it("keeps what a newer read answered when an older one fails after it", async () => {
    const engine = twoReads();
    engine.reads[1]?.resolve(status(true));
    await vi.advanceTimersByTimeAsync(0);

    engine.reads[0]?.reject(new Error("gone"));
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.history()).toBe(true);
    expect(engine.events).toEqual(["recovered"]);
    expect(engine.reads).toHaveLength(2);
  });

  it("uses an older read's answer while a newer read is in flight, and the newer answer replaces it", async () => {
    const engine = twoReads();
    engine.reads[0]?.resolve(status(false));
    await vi.advanceTimersByTimeAsync(0);
    expect(engine.history()).toBe(false);

    engine.reads[1]?.resolve(status(true));
    await vi.advanceTimersByTimeAsync(0);

    expect(engine.history()).toBe(true);
  });
});
