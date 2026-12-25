import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { heldEngine } from "../testing/heldEngine";
import { createQueues } from "./live";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

function open() {
  const engine = heldEngine();
  const events: string[] = [];
  const report = { failed: () => events.push("failed"), recovered: () => events.push("recovered") };
  const dispose = createRoot((stop) => (createQueues(new EngineApi(engine.transport), engine.transport, report), stop));
  return { engine, events, dispose };
}

describe("the queues after a failed read", () => {
  it("are read again after 1 s, then 2 s, doubling, until a read answers, and not after", async () => {
    const { engine, events } = open();
    await engine.fail("queue.list", "gone", 0);
    await vi.advanceTimersByTimeAsync(999);
    expect(engine.reads("queue.list")).toBe(1);

    await vi.advanceTimersByTimeAsync(1);
    expect(engine.reads("queue.list")).toBe(2);
    await engine.fail("queue.list", "gone", 1);
    await vi.advanceTimersByTimeAsync(1999);
    expect(engine.reads("queue.list")).toBe(2);

    await vi.advanceTimersByTimeAsync(1);
    await engine.answer("queue.list", 2);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads("queue.list")).toBe(3);
    expect(events).toEqual(["failed", "failed", "recovered"]);
  });

  it("are read again after 1 s when a read fails after one answered", async () => {
    const { engine } = open();
    await engine.fail("queue.list", "gone", 0);
    await vi.advanceTimersByTimeAsync(1000);
    await engine.fail("queue.list", "gone", 1);
    await vi.advanceTimersByTimeAsync(2000);
    await engine.answer("queue.list", 2);

    await engine.send("queue.changed", { seq: 1 });
    await engine.fail("queue.list", "gone", 3);
    await vi.advanceTimersByTimeAsync(1000);

    expect(engine.reads("queue.list")).toBe(5);
  });

  it("are read when the engine asks for a fresh read, as it does after the connection returns", async () => {
    const { engine } = open();
    await engine.answer("queue.list", 0);

    await engine.send("events.resync", { seq: 1 });

    expect(engine.reads("queue.list")).toBe(2);
  });

  it("are not read again, and no timer is left, once the window goes", async () => {
    const { engine, dispose } = open();
    await engine.fail("queue.list", "gone", 0);

    dispose();
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads("queue.list")).toBe(1);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("report nothing from a read that fails or answers after the window went", async () => {
    const { engine, events, dispose } = open();
    await engine.send("queue.changed", { seq: 1 });

    dispose();
    await engine.fail("queue.list", "late", 0);
    await engine.answer("queue.list", 1);

    expect(events).toEqual([]);
    expect(vi.getTimerCount()).toBe(0);
  });
});
