import { createRoot, createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import type { EngineStatus } from "../engine/rpc.gen";
import { createHistory } from "./history";

const settle = () => new Promise((done) => setTimeout(done));

function status(hasHadJobs: boolean): EngineStatus {
  return { version: "1", runningJobs: 0, queuedJobs: 0, pausedJobs: 0, hasHadJobs, uptimeSeconds: 0, clients: 0 };
}

const disposers: (() => void)[] = [];
afterEach(() => disposers.splice(0).forEach((dispose) => dispose()));

const NO_EVENTS = { listen: () => () => undefined };

function start(answer: Promise<EngineStatus>, hasJobs = () => false) {
  const failures: unknown[] = [];
  const history = createRoot((dispose) => {
    disposers.push(dispose);
    return createHistory({ api: { engineStatus: () => answer }, transport: NO_EVENTS }, hasJobs, { failed: (error) => failures.push(error), recovered: () => undefined });
  });
  return { history, failures };
}

describe("createHistory", () => {
  it("is unknown until the engine answers, then says what it reported", async () => {
    const { history } = start(Promise.resolve(status(false)));
    expect(history()).toBeUndefined();

    await settle();
    expect(history()).toBe(false);
  });

  it("counts a cleared history as having had jobs", async () => {
    const { history } = start(Promise.resolve(status(true)));
    await settle();

    expect(history()).toBe(true);
  });

  it("knows jobs were added once it has seen one, whatever the engine said at first", async () => {
    const [hasJobs, setJobs] = createSignal(false);
    const { history } = start(Promise.resolve(status(false)), hasJobs);
    await settle();
    setJobs(true);
    setJobs(false);

    expect(history()).toBe(true);
  });

  it("stays unknown and reports a failure", async () => {
    const { history, failures } = start(Promise.reject(new Error("engine gone")));
    await settle();

    expect(history()).toBeUndefined();
    expect(failures).toEqual([new Error("engine gone")]);
  });
});

describe("createHistory after a failed read", () => {
  afterEach(() => void vi.useRealTimers());

  it("reads again after 1 s, then 2 s, and says each time it answers", async () => {
    vi.useFakeTimers();
    const events: string[] = [];
    const replies = [() => Promise.reject(new Error("gone")), () => Promise.reject(new Error("gone")), () => Promise.resolve(status(true))];
    const history = createRoot((dispose) => {
      disposers.push(dispose);
      return createHistory({ api: { engineStatus: () => (replies.shift() ?? (() => Promise.reject(new Error("read too often"))))() }, transport: NO_EVENTS }, () => false, { failed: () => events.push("failed"), recovered: () => events.push("recovered") });
    });
    await vi.advanceTimersByTimeAsync(999);
    expect(events).toEqual(["failed"]);

    await vi.advanceTimersByTimeAsync(1);
    await vi.advanceTimersByTimeAsync(1999);
    expect(events).toEqual(["failed", "failed"]);
    expect(history()).toBeUndefined();

    await vi.advanceTimersByTimeAsync(1);
    expect(events).toEqual(["failed", "failed", "recovered"]);
    expect(history()).toBe(true);
  });

  it("stops reading when the window goes", async () => {
    vi.useFakeTimers();
    let reads = 0;
    const dispose = createRoot((stop) => (createHistory({ api: { engineStatus: () => (reads += 1, Promise.reject(new Error("gone"))) }, transport: NO_EVENTS }, () => false, { failed: () => undefined, recovered: () => undefined }), stop));
    await vi.advanceTimersByTimeAsync(0);
    dispose();

    await vi.advanceTimersByTimeAsync(60_000);

    expect(reads).toBe(1);
  });
});

describe("createHistory with the engine asking for a fresh read", () => {
  afterEach(() => void vi.useRealTimers());

  const withEvents = (...first: (() => Promise<EngineStatus>)[]) => {
    vi.useFakeTimers();
    const listeners: ((notification: { method: string; params: unknown }) => void)[] = [];
    const replies = [...first];
    let reads = 0;
    const engine = { engineStatus: () => (reads += 1, (replies.shift() ?? (() => Promise.reject(new Error("gone"))))()) };
    const events: string[] = [];
    const history = createRoot((dispose) => {
      disposers.push(dispose);
      return createHistory({ api: engine, transport: { listen: (listener) => (listeners.push(listener), () => undefined) } }, () => false, { failed: () => events.push("failed"), recovered: () => events.push("recovered") });
    });
    return { history, replies, events, reads: () => reads, resync: () => listeners.forEach((listener) => listener({ method: "events.resync", params: { seq: 1 } })) };
  };

  it("reads at once after a failed read, not waiting out the delay", async () => {
    const held = withEvents();
    await vi.advanceTimersByTimeAsync(0);
    held.replies.push(() => Promise.resolve(status(true)));

    held.resync();
    await vi.advanceTimersByTimeAsync(0);

    expect(held.events).toEqual(["failed", "recovered"]);
    expect(held.history()).toBe(true);
  });

  it("does not read again once it has answered", async () => {
    const held = withEvents(() => Promise.resolve(status(false)));
    await vi.advanceTimersByTimeAsync(0);

    held.resync();
    await vi.advanceTimersByTimeAsync(60_000);

    expect(held.reads()).toBe(1);
  });

  it.each(["fail", "answer"] as const)("reports nothing from a read that has to %s after the window went", async (outcome) => {
    vi.useFakeTimers();
    const settle: ((outcome: "fail" | "answer") => void)[] = [];
    const events: string[] = [];
    const engineStatus = () => new Promise<EngineStatus>((resolve, reject) => settle.push((outcome) => (outcome === "fail" ? reject(new Error("late")) : resolve(status(true)))));
    const dispose = createRoot((stop) => (createHistory({ api: { engineStatus }, transport: NO_EVENTS }, () => false, { failed: () => events.push("failed"), recovered: () => events.push("recovered") }), stop));

    dispose();
    settle[0]?.(outcome);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(events).toEqual([]);
    expect(vi.getTimerCount()).toBe(0);
  });

  const held = () => {
    vi.useFakeTimers();
    const settle: ((outcome: "fail" | "answer") => void)[] = [];
    const engineStatus = () => new Promise<EngineStatus>((resolve, reject) => settle.push((outcome) => (outcome === "fail" ? reject(new Error("gone")) : resolve(status(true)))));
    const listeners: ((notification: { method: string; params: unknown }) => void)[] = [];
    const events: string[] = [];
    const dispose = createRoot((stop) => {
      createHistory({ api: { engineStatus }, transport: { listen: (listener) => (listeners.push(listener), () => undefined) } }, () => false, { failed: () => events.push("failed"), recovered: () => events.push("recovered") });
      return stop;
    });
    const resync = () => listeners.forEach((listener) => listener({ method: "events.resync", params: { seq: 1 } }));
    return { settle, events, dispose, resync, reads: () => settle.length };
  };

  it("leaves no timer when two reads that overlap both fail and the window goes between", async () => {
    const engine = held();
    engine.resync();
    settleAt(engine, 0, "fail");
    settleAt(engine, 1, "fail");
    await vi.advanceTimersByTimeAsync(0);

    engine.dispose();
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads()).toBe(2);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("reads once when the engine asks for a fresh read while a retry waits, and the retry is gone", async () => {
    const engine = held();
    settleAt(engine, 0, "fail");
    await vi.advanceTimersByTimeAsync(0);

    engine.resync();
    settleAt(engine, 1, "answer");
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads()).toBe(2);
  });

  it("does not wait out the retry as well when the engine asks for a fresh read that is still in flight", async () => {
    const engine = held();
    settleAt(engine, 0, "fail");
    await vi.advanceTimersByTimeAsync(0);

    engine.resync();
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads()).toBe(2);
  });

  it("reads once more, not twice, when a read answers while another's retry waits", async () => {
    const engine = held();
    engine.resync();
    settleAt(engine, 0, "fail");
    await vi.advanceTimersByTimeAsync(0);

    settleAt(engine, 1, "answer");
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads()).toBe(2);
  });

  it("waits at most 30 s between reads", async () => {
    const engine = held();
    for (const wait of [1000, 2000, 4000, 8000, 16_000, 30_000]) {
      settleAt(engine, engine.reads() - 1, "fail");
      await vi.advanceTimersByTimeAsync(wait);
    }
    settleAt(engine, engine.reads() - 1, "fail");
    await vi.advanceTimersByTimeAsync(29_999);
    expect(engine.reads()).toBe(7);

    await vi.advanceTimersByTimeAsync(1);

    expect(engine.reads()).toBe(8);
  });
});

describe("createHistory after the connection returns (#438)", () => {
  afterEach(() => void vi.useRealTimers());

  const lostWithTheOld = () => new LinkError({ kind: "closed", cause: "early eof" }, { generation: 1, isStale: true });

  const reconnected = () => {
    vi.useFakeTimers();
    const reads: { resolve: (status: EngineStatus) => void; reject: (error: unknown) => void }[] = [];
    const engineStatus = () => new Promise<EngineStatus>((resolve, reject) => reads.push({ resolve, reject }));
    const listeners: ((notification: { method: string; params: unknown }) => void)[] = [];
    const events: string[] = [];
    const history = createRoot((dispose) => {
      disposers.push(dispose);
      return createHistory({ api: { engineStatus }, transport: { listen: (listener) => (listeners.push(listener), () => undefined) } }, () => false, { failed: () => events.push("failed"), recovered: () => events.push("recovered") });
    });
    listeners.forEach((listener) => listener({ method: "events.resync", params: { seq: 0 } }));
    return { history, reads, events };
  };

  it("shows no failure of a read sent on the older connection that fails after the new read answered", async () => {
    const engine = reconnected();
    engine.reads[1]?.resolve(status(true));
    await vi.advanceTimersByTimeAsync(0);

    engine.reads[0]?.reject(lostWithTheOld());
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.events).toEqual(["recovered"]);
    expect(engine.reads).toHaveLength(2);
    expect(engine.history()).toBe(true);
  });

  it("shows no failure of a read sent on the older connection that fails before the new read answers", async () => {
    const engine = reconnected();
    engine.reads[0]?.reject(lostWithTheOld());
    await vi.advanceTimersByTimeAsync(0);
    expect(engine.events).toEqual([]);

    engine.reads[1]?.resolve(status(true));
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.events).toEqual(["recovered"]);
    expect(engine.reads).toHaveLength(2);
  });

  it("shows the failure of a read on the current connection", async () => {
    const engine = reconnected();

    engine.reads[1]?.reject(new LinkError({ kind: "closed", cause: "early eof" }, { generation: 2, isStale: false }));
    await vi.advanceTimersByTimeAsync(0);

    expect(engine.events).toEqual(["failed"]);
  });
});

function settleAt(engine: { settle: ((outcome: "fail" | "answer") => void)[] }, index: number, outcome: "fail" | "answer"): void {
  engine.settle[index]?.(outcome);
}
