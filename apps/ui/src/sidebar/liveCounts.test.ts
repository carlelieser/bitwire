import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { CountsResult } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { ManualScheduler } from "../testing/manualScheduler";
import { COUNTS_WINDOW_MS, createLiveCounts } from "./liveCounts";

const flush = async () => {
  await Promise.resolve();
  await Promise.resolve();
};

const ADDED: EngineNotification = { method: "job.added", params: {} };
const PROGRESS: EngineNotification = { method: "job.progress", params: {} };

function answer(all: number): CountsResult {
  return { all, states: [], queues: [], categories: [] };
}

function start(isConnectedAtStart = true) {
  const listeners = new Set<(notification: EngineNotification) => void>();
  const transport = { listen: (listener: (notification: EngineNotification) => void) => (listeners.add(listener), () => void listeners.delete(listener)) } as unknown as EngineTransport;
  const scheduler = new ManualScheduler();
  const [isConnected, setConnected] = createSignal(isConnectedAtStart);
  const reads: number[] = [];
  const failures: unknown[] = [];
  let total = 0;
  const api = { jobCounts: () => (reads.push(total), total === -1 ? Promise.reject(new Error("engine gone")) : Promise.resolve(answer(total))) };
  const counts = createRoot(() => createLiveCounts(api, transport, { isConnected, scheduler }, (error) => failures.push(error)));
  return {
    counts,
    scheduler,
    reads,
    failures,
    setConnected,
    setTotal: (value: number) => void (total = value),
    emit: (notification: EngineNotification) => listeners.forEach((listener) => listener(notification)),
  };
}

describe("createLiveCounts", () => {
  it("shows nothing until the engine answers, then the engine's number", async () => {
    const live = start();
    live.setTotal(0);
    expect(live.counts()).toBeNull();

    await flush();

    expect(live.counts()?.all).toBe(0);
  });

  it("answers a burst of 1,000 events with one read, when its window ends", async () => {
    const live = start();
    await flush();
    live.reads.length = 0;
    live.setTotal(1000);

    for (let event = 0; event < 1000; event += 1) {
      live.emit(ADDED);
      live.scheduler.advance(0);
    }
    live.scheduler.advance(COUNTS_WINDOW_MS - 1);
    expect(live.reads).toEqual([]);
    live.scheduler.advance(1);
    await flush();

    expect(live.reads).toEqual([1000]);
    expect(live.counts()?.all).toBe(1000);
  });

  it("reads the numbers as they stand when the window ends, so the last change is never missed", async () => {
    const live = start();
    await flush();
    live.reads.length = 0;
    live.emit(ADDED);
    live.scheduler.advance(COUNTS_WINDOW_MS - 1);
    live.setTotal(7);
    live.emit(ADDED);
    live.scheduler.advance(1);
    await flush();

    expect(live.reads).toEqual([7]);
    expect(live.counts()?.all).toBe(7);
  });

  it("reads nothing for an event that changes no count", async () => {
    const live = start();
    await flush();
    live.reads.length = 0;

    live.emit(PROGRESS);
    live.scheduler.advance(COUNTS_WINDOW_MS * 4);

    expect(live.reads).toEqual([]);
  });

  it("reads nothing while the engine is away, not even for an event heard before it left", async () => {
    const live = start();
    await flush();
    live.reads.length = 0;
    live.emit(ADDED);
    live.setConnected(false);
    live.emit(ADDED);
    live.scheduler.advance(COUNTS_WINDOW_MS * 4);

    expect(live.reads).toEqual([]);
  });

  it("reads once when the engine is back, whatever it missed", async () => {
    const live = start();
    await flush();
    live.setConnected(false);
    live.reads.length = 0;
    live.setTotal(3);

    live.setConnected(true);
    live.scheduler.advance(COUNTS_WINDOW_MS * 4);
    await flush();

    expect(live.reads).toEqual([3]);
    expect(live.counts()?.all).toBe(3);
  });

  it("reads nothing at the start while the engine is away", async () => {
    const live = start(false);
    live.emit(ADDED);
    live.scheduler.advance(COUNTS_WINDOW_MS);
    await flush();

    expect(live.reads).toEqual([]);
    expect(live.counts()).toBeNull();
  });

  it("keeps the last numbers and reports a read that fails", async () => {
    const live = start();
    live.setTotal(5);
    live.setConnected(false);
    live.setConnected(true);
    await flush();
    live.setTotal(-1);
    live.emit(ADDED);
    live.scheduler.advance(COUNTS_WINDOW_MS);
    await flush();

    expect(live.counts()?.all).toBe(5);
    expect(live.failures).toEqual([new Error("engine gone")]);
  });
});
