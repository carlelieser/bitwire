import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { LinkError } from "../engine/errors";
import type { CountsResult } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { ManualScheduler } from "../testing/manualScheduler";
import { createLiveCounts } from "./liveCounts";

const flush = async () => {
  for (let turn = 0; turn < 4; turn += 1) {
    await Promise.resolve();
  }
};

const ADDED: EngineNotification = { method: "job.added", params: {} };
const PROGRESS: EngineNotification = { method: "job.progress", params: {} };

function answer(all: number): CountsResult {
  return { all, states: [], queues: [], categories: [] };
}

interface Held {
  resolve: (all: number) => void;
  reject: (error: Error) => void;
}

/** The engine answers at once, or fails every read, or holds each read until the test settles it. */
function start(isConnectedAtStart = true, initial: Partial<{ isFailing: boolean; isHolding: boolean }> = {}) {
  const listeners = new Set<(notification: EngineNotification) => void>();
  const transport = { listen: (listener: (notification: EngineNotification) => void) => (listeners.add(listener), () => void listeners.delete(listener)) } as unknown as EngineTransport;
  const scheduler = new ManualScheduler();
  const [isConnected, setConnected] = createSignal(isConnectedAtStart);
  const reads: number[] = [];
  const held: Held[] = [];
  const failures: unknown[] = [];
  const recoveries: string[] = [];
  const engine = { total: 0, isFailing: false, isHolding: false, ...initial };
  const api = {
    jobCounts: () => {
      reads.push(engine.total);
      if (engine.isHolding) {
        return new Promise<CountsResult>((resolve, reject) => held.push({ resolve: (all) => resolve(answer(all)), reject }));
      }
      return engine.isFailing ? Promise.reject(new Error("engine gone")) : Promise.resolve(answer(engine.total));
    },
  };
  let counts: ReturnType<typeof createLiveCounts> = () => null;
  const dispose = createRoot((stop) => {
    counts = createLiveCounts(api, transport, { isConnected, scheduler }, { failed: (error) => failures.push(error), recovered: () => recoveries.push("answered") });
    return stop;
  });
  return {
    counts: () => counts(),
    scheduler,
    reads,
    held,
    failures,
    recoveries,
    engine,
    dispose,
    setConnected,
    emit: (notification: EngineNotification) => listeners.forEach((listener) => listener(notification)),
    /** Moves time on and lets each answer land. */
    pass: async (ms: number) => {
      scheduler.advance(ms);
      await flush();
    },
  };
}

async function started(isConnectedAtStart = true) {
  const live = start(isConnectedAtStart);
  await flush();
  live.reads.length = 0;
  return live;
}

describe("createLiveCounts", () => {
  it("shows nothing until the engine answers, then the engine's number", async () => {
    const live = start();
    expect(live.counts()).toBeNull();

    await flush();

    expect(live.counts()?.all).toBe(0);
  });

  it("reads 150 ms after a single event, and not before", async () => {
    const live = await started();

    live.emit(ADDED);
    await live.pass(149);
    expect(live.reads).toEqual([]);
    await live.pass(1);

    expect(live.reads).toEqual([0]);
  });

  it("reads 150 ms after the engine asks for a fresh read, as it does when the connection returns", async () => {
    const live = await started();

    live.emit({ method: "events.resync", params: { seq: 1 } });
    await live.pass(149);
    expect(live.reads).toEqual([]);
    await live.pass(1);

    expect(live.reads).toEqual([0]);
  });

  it("answers a burst of 1,000 events at one instant with one read, 150 ms after the last", async () => {
    const live = await started();
    live.engine.total = 1000;

    for (let event = 0; event < 1000; event += 1) {
      live.emit(ADDED);
    }
    await live.pass(149);
    expect(live.reads).toEqual([]);
    await live.pass(1);

    expect(live.reads).toEqual([1000]);
    expect(live.counts()?.all).toBe(1000);
  });

  it("waits another 150 ms for each event that follows within it", async () => {
    const live = await started();

    live.emit(ADDED);
    await live.pass(100);
    live.emit(ADDED);
    await live.pass(149);
    expect(live.reads).toEqual([]);
    await live.pass(1);

    expect(live.reads).toEqual([0]);
  });

  it("reads at about each second while events keep coming every 50 ms for 3 s", async () => {
    const live = await started();
    const readAt: number[] = [];

    for (let step = 0; step < 60; step += 1) {
      const before = live.reads.length;
      live.emit(ADDED);
      await live.pass(50);
      readAt.push(...live.reads.slice(before).map(() => (step + 1) * 50));
    }

    expect(readAt).toEqual([1000, 2000, 3000]);
  });

  it("reads the numbers as they stand when the wait ends, so the last change is never missed", async () => {
    const live = await started();
    live.emit(ADDED);
    await live.pass(148);
    live.engine.total = 7;
    live.emit(ADDED);
    await live.pass(149);
    expect(live.reads).toEqual([]);
    await live.pass(1);

    expect(live.reads).toEqual([7]);
    expect(live.counts()?.all).toBe(7);
  });

  it("reads nothing for an event that changes no count", async () => {
    const live = await started();

    live.emit(PROGRESS);
    await live.pass(5000);

    expect(live.reads).toEqual([]);
  });

  it("reads nothing while the engine is away, not even for an event heard before it left", async () => {
    const live = await started();
    live.emit(ADDED);
    live.setConnected(false);
    live.emit(ADDED);
    await live.pass(5000);

    expect(live.reads).toEqual([]);
  });

  it("reads once when the engine is back, whatever it missed", async () => {
    const live = await started();
    live.setConnected(false);
    live.engine.total = 3;

    live.setConnected(true);
    await live.pass(5000);

    expect(live.reads).toEqual([3]);
    expect(live.counts()?.all).toBe(3);
  });

  it("reads nothing at the start while the engine is away", async () => {
    const live = start(false);
    live.emit(ADDED);
    await live.pass(5000);

    expect(live.reads).toEqual([]);
    expect(live.counts()).toBeNull();
  });
});

describe("createLiveCounts when a read fails", () => {
  it("keeps the last numbers and reports it", async () => {
    const live = await started();
    live.engine.total = 5;
    live.emit(ADDED);
    await live.pass(150);
    live.engine.isFailing = true;
    live.emit(ADDED);
    await live.pass(150);

    expect(live.counts()?.all).toBe(5);
    expect(live.failures).toEqual([new Error("engine gone")]);
  });

  it("tries again after 1 s, then 2 s, then 4 s", async () => {
    const live = start(true, { isFailing: true });
    await flush();
    expect(live.reads.length).toBe(1);

    await live.pass(999);
    expect(live.reads.length).toBe(1);
    await live.pass(1);
    expect(live.reads.length).toBe(2);
    await live.pass(1999);
    expect(live.reads.length).toBe(2);
    await live.pass(1);
    expect(live.reads.length).toBe(3);
    await live.pass(3999);
    expect(live.reads.length).toBe(3);
    await live.pass(1);
    expect(live.reads.length).toBe(4);
  });

  it("doubles up to 30 s and stays there", async () => {
    const live = start(true, { isFailing: true });
    await flush();
    for (const delay of [1000, 2000, 4000, 8000, 16000, 30000, 30000]) {
      const before = live.reads.length;
      await live.pass(delay - 1);
      expect(live.reads.length).toBe(before);
      await live.pass(1);
      expect(live.reads.length).toBe(before + 1);
    }
  });

  it("shows the engine's numbers once a retry answers, and starts again at 1 s after the next failure", async () => {
    const live = start(true, { isFailing: true });
    await flush();
    await live.pass(1000);
    await live.pass(2000);
    expect(live.recoveries).toEqual([]);
    live.engine.isFailing = false;
    live.engine.total = 9;
    await live.pass(4000);
    expect(live.counts()?.all).toBe(9);
    expect(live.recoveries).toEqual(["answered"]);

    live.engine.isFailing = true;
    live.emit(ADDED);
    await live.pass(150);
    const before = live.reads.length;
    await live.pass(999);
    expect(live.reads.length).toBe(before);
    await live.pass(1);
    expect(live.reads.length).toBe(before + 1);
  });

  it("ignores an event heard while the retry waits, so a steady stream cannot defeat the backoff", async () => {
    const live = start(true, { isFailing: true });
    await flush();
    await live.pass(500);

    live.emit(ADDED);
    expect(live.scheduler.pending).toBe(1);
    await live.pass(499);
    expect(live.reads.length).toBe(1);
    await live.pass(1);

    expect(live.reads.length).toBe(2);
  });

  it("does not try again while the engine is away, and reads once when it is back", async () => {
    const live = start(true, { isFailing: true });
    await flush();
    live.setConnected(false);
    live.reads.length = 0;

    await live.pass(120_000);
    expect(live.reads).toEqual([]);
    live.engine.isFailing = false;
    live.setConnected(true);
    await live.pass(0);

    expect(live.reads.length).toBe(1);
    expect(live.counts()?.all).toBe(0);
  });
});

describe("createLiveCounts when the engine drops during a read", () => {
  it("drops the read's failure silently and reads once when the engine is back", async () => {
    const live = await started();
    live.engine.isHolding = true;
    live.emit(ADDED);
    await live.pass(150);
    live.setConnected(false);
    live.held[0]?.reject(new Error("connection lost"));
    await live.pass(120_000);

    expect(live.failures).toEqual([]);
    expect(live.reads.length).toBe(1);
    live.setConnected(true);
    await live.pass(0);

    expect(live.reads.length).toBe(2);
  });

  it("keeps the newer answer when the older read answers last", async () => {
    const live = await started();
    live.engine.isHolding = true;
    live.emit(ADDED);
    await live.pass(150);
    live.setConnected(false);
    live.setConnected(true);
    await live.pass(0);
    expect(live.held.length).toBe(2);

    live.held[1]?.resolve(2);
    await flush();
    live.held[0]?.resolve(1);
    await flush();

    expect(live.counts()?.all).toBe(2);
  });

  it("shows nothing from a read that answers after the window is gone", async () => {
    const live = start(false, { isHolding: true });
    live.setConnected(true);
    await live.pass(0);
    expect(live.held.length).toBe(1);

    live.dispose();
    live.held[0]?.resolve(4);
    await flush();

    expect(live.counts()).toBeNull();
  });
});

describe("createLiveCounts when the engine is lost mid-read, whichever the shell reports first", () => {
  async function heldRead() {
    const live = await started();
    live.engine.isHolding = true;
    live.emit(ADDED);
    await live.pass(150);
    expect(live.held.length).toBe(1);
    return live;
  }

  it.each([
    ["closed", new LinkError({ kind: "closed", cause: "the engine exited" })],
    ["notConnected", new LinkError({ kind: "notConnected" })],
  ])("is silent and not tried again when the %s rejection comes before the connection change", async (_name, error) => {
    const live = await heldRead();

    live.held[0]?.reject(error);
    await live.pass(120_000);
    expect(live.failures).toEqual([]);
    expect(live.reads.length).toBe(1);
    expect(live.scheduler.pending).toBe(0);
    live.setConnected(false);
    live.setConnected(true);
    await live.pass(0);

    expect(live.reads.length).toBe(2);
  });

  it("is silent when the rejection comes after the connection change", async () => {
    const live = await heldRead();

    live.setConnected(false);
    live.held[0]?.reject(new LinkError({ kind: "closed", cause: "the engine exited" }));
    await live.pass(120_000);

    expect(live.failures).toEqual([]);
    expect(live.reads.length).toBe(1);
  });

  it("reports a reply that made no sense, and tries again", async () => {
    const live = await heldRead();

    live.held[0]?.reject(new LinkError({ kind: "badReply", cause: "not JSON" }));
    await flush();

    expect(live.failures.length).toBe(1);
    expect(live.scheduler.pending).toBe(1);
  });

  it("lets the cut-off read's late rejection change nothing once a newer read is out", async () => {
    const live = await heldRead();
    live.setConnected(false);
    live.setConnected(true);
    await live.pass(0);
    expect(live.held.length).toBe(2);

    live.held[0]?.reject(new Error("connection lost"));
    await flush();
    expect(live.failures).toEqual([]);
    expect(live.scheduler.pending).toBe(0);
    live.emit(ADDED);
    await live.pass(5000);

    expect(live.held.length).toBe(2);
  });
});

describe("createLiveCounts reads one at a time", () => {
  it("makes exactly one more read for any number of events during a read", async () => {
    const live = await started();
    live.engine.isHolding = true;
    live.emit(ADDED);
    await live.pass(150);
    expect(live.held.length).toBe(1);

    for (let event = 0; event < 5; event += 1) {
      live.emit(ADDED);
      await live.pass(400);
    }
    expect(live.held.length).toBe(1);
    live.held[0]?.resolve(1);
    await flush();
    expect(live.held.length).toBe(2);

    live.held[1]?.resolve(2);
    await live.pass(10_000);

    expect(live.held.length).toBe(2);
    expect(live.counts()?.all).toBe(2);
  });
});
