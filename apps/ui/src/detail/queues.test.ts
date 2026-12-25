import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import { EngineApi } from "../engine/rpc.gen";
import { heldEngine } from "../testing/heldEngine";
import { createQueues } from "./live";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

function open() {
  const engine = heldEngine();
  const events: string[] = [];
  const report = { failed: () => events.push("failed"), recovered: () => events.push("recovered") };
  const { queues, dispose } = createRoot((stop) => ({ queues: createQueues(new EngineApi(engine.transport), engine.transport, report), dispose: stop }));
  return { engine, events, dispose, queues };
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

  it("leave no timer when two reads that overlap both fail and the window goes between", async () => {
    const { engine, dispose } = open();
    await engine.send("events.resync", { seq: 1 });
    await engine.fail("queue.list", "gone", 0);
    await engine.fail("queue.list", "gone", 1);

    dispose();
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads("queue.list")).toBe(2);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("read once more, not twice, when a read answers while another's retry waits", async () => {
    const { engine } = open();
    await engine.send("events.resync", { seq: 1 });
    await engine.fail("queue.list", "gone", 0);

    await engine.answer("queue.list", 1);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads("queue.list")).toBe(2);
  });

  it("read once when the engine asks for a fresh read while a retry waits, and the retry is gone", async () => {
    const { engine } = open();
    await engine.fail("queue.list", "gone", 0);

    await engine.send("events.resync", { seq: 1 });
    await engine.answer("queue.list", 1);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads("queue.list")).toBe(2);
  });

  it("do not wait out the retry as well when the engine asks for a fresh read that is still in flight", async () => {
    const { engine } = open();
    await engine.fail("queue.list", "gone", 0);

    await engine.send("events.resync", { seq: 1 });
    await vi.advanceTimersByTimeAsync(60_000);

    expect(engine.reads("queue.list")).toBe(2);
  });

  it("start a second read when the engine asks for one while a read is in flight, and use the newer reply", async () => {
    const { engine, events } = open();

    await engine.send("events.resync", { seq: 1 });
    expect(engine.reads("queue.list")).toBe(2);
    await engine.answer("queue.list", 1);
    await engine.fail("queue.list", "older", 0);

    expect(events).toEqual(["recovered"]);
  });

  it("keep their value, the failure and the retry when an older read answers after a newer one failed", async () => {
    const { engine, events, queues } = open();
    await engine.send("events.resync", { seq: 1 });
    await engine.fail("queue.list", "gone", 1);

    await engine.answer("queue.list", 0);

    expect(queues()).toBeNull();
    expect(events).toEqual(["failed"]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(engine.reads("queue.list")).toBe(3);
  });

  it("use an older read's answer while a newer read is in flight, and the newer answer replaces it", async () => {
    const { engine, queues } = open();
    await engine.send("events.resync", { seq: 1 });
    const older = { id: "older" };
    const newer = { id: "newer" };

    await engine.answer("queue.list", 0, { queues: [older] });
    expect(queues()).toEqual([older]);

    await engine.answer("queue.list", 1, { queues: [newer] });
    expect(queues()).toEqual([newer]);
  });

  it("wait at most 30 s between reads", async () => {
    const { engine } = open();
    for (const wait of [1000, 2000, 4000, 8000, 16_000, 30_000]) {
      await engine.fail("queue.list", "gone", engine.reads("queue.list") - 1);
      await vi.advanceTimersByTimeAsync(wait);
    }
    await engine.fail("queue.list", "gone", engine.reads("queue.list") - 1);
    await vi.advanceTimersByTimeAsync(29_999);
    expect(engine.reads("queue.list")).toBe(7);

    await vi.advanceTimersByTimeAsync(1);

    expect(engine.reads("queue.list")).toBe(8);
  });
});

describe("the queues after the connection returns (#438)", () => {
  const lostWithTheOld = () => new LinkError({ kind: "closed", cause: "early eof" }, { generation: 1, isStale: true });

  it("show no failure of a read sent on the older connection that fails after the new read answered", async () => {
    const { engine, events } = open();
    await engine.send("events.resync", { seq: 0 });
    await engine.answer("queue.list", 1);

    await engine.failWith("queue.list", lostWithTheOld(), 0);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(events).toEqual(["recovered"]);
    expect(engine.reads("queue.list")).toBe(2);
  });

  it("show no failure of a read sent on the older connection that fails before the new read answers", async () => {
    const { engine, events } = open();
    await engine.send("events.resync", { seq: 0 });

    await engine.failWith("queue.list", lostWithTheOld(), 0);
    expect(events).toEqual([]);
    await engine.answer("queue.list", 1);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(events).toEqual(["recovered"]);
    expect(engine.reads("queue.list")).toBe(2);
  });

  it("show the failure of a read on the current connection", async () => {
    const { engine, events } = open();

    await engine.failWith("queue.list", new LinkError({ kind: "closed", cause: "early eof" }, { generation: 2, isStale: false }), 0);

    expect(events).toEqual(["failed"]);
  });
});
