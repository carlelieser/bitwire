import { createRoot, createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { EngineStatus } from "../engine/rpc.gen";
import { createHistory } from "./history";

const settle = () => new Promise((done) => setTimeout(done));

function status(hasHadJobs: boolean): EngineStatus {
  return { version: "1", runningJobs: 0, queuedJobs: 0, pausedJobs: 0, hasHadJobs };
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
});
