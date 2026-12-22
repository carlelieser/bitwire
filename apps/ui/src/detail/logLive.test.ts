import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineApi, type JobView } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { logJobs } from "../preview/logJobs";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { RETRY_FIRST_MS } from "./logFeed";
import { createLog } from "./logLive";

const NOW = 1_800_000_000;
const RUNNING = "log-gaining-entries.iso";
const PAUSED = "log-long.iso";
const EVERY_KIND = "log-every-kind.iso";
const EMPTY = "log-empty.iso";

/** The log scenario's engine, which goes away at the first timer and returns at the next connect. */
async function harness(first: string, isUp = true) {
  const sample = logJobs(NOW);
  const engine = new FakeEngine(SCENARIOS.log, NOW);
  const pending: (() => void)[] = [];
  const transport = new FakeTransport(engine, { kind: "drops", afterMs: 1, recoversOn: 1 }, { after: (run) => void pending.push(run) });
  const reads: unknown[] = [];
  const api = new EngineApi({ call: (method, params) => (reads.push(params), transport.call(method, params)) });
  const jobNamed = (name: string) => sample.jobs.find((each) => each.name === name) as JobView;
  if (isUp) {
    await transport.connect();
  }
  return createRoot((dispose) => {
    const [job, setJob] = createSignal(jobNamed(first));
    const [isVisible, setVisible] = createSignal(true);
    const [isConnected, setConnected] = createSignal(true);
    const live = createLog(api, job, { isVisible, isConnected });
    return {
      live,
      reads,
      engine,
      dispose,
      select: (name: string) => setJob(jobNamed(name)),
      setState: (state: JobView["state"]) => setJob({ ...job(), state }),
      setVisible,
      setConnected,
      connect: () => transport.connect(),
      goAway: () => pending.splice(0).forEach((run) => run()),
      lastSeq: () => live.log().entries.at(-1)?.seq,
    };
  });
}

const settle = () => vi.advanceTimersByTimeAsync(0);

describe("createLog", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("shows nothing of the job before it when another is selected, until its first reply", async () => {
    const fake = await harness(RUNNING);
    await settle();
    fake.engine.tick(NOW + 1);
    await vi.advanceTimersByTimeAsync(250);
    expect(fake.live.isLoaded()).toBe(true);
    expect(fake.live.added()).not.toEqual([]);

    fake.select(EMPTY);

    expect(fake.live.isLoaded()).toBe(false);
    expect(fake.live.log().entries).toEqual([]);
    expect(fake.live.added()).toEqual([]);
    await settle();
    expect(fake.live.isLoaded()).toBe(true);
    fake.dispose();
  });

  it("drops the failure of the job before it when another is selected", async () => {
    const fake = await harness(PAUSED, false);
    await settle();
    expect(fake.live.failure()).toBeDefined();

    fake.select(EMPTY);

    expect(fake.live.failure()).toBeUndefined();
    fake.dispose();
  });

  it("reads again from the held log when only the state changes", async () => {
    const fake = await harness(EVERY_KIND);
    await settle();
    const held = fake.lastSeq();
    expect(held).toBeGreaterThan(0);

    fake.setState("paused");
    await settle();

    expect(fake.reads.at(-1)).toEqual({ id: expect.any(String), include: ["log"], logAfter: held });
    fake.dispose();
  });

  it("polls at 4 Hz only while the job downloads", async () => {
    const fake = await harness(PAUSED);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(fake.reads).toHaveLength(1);

    fake.setState("active");
    await vi.advanceTimersByTimeAsync(1_000);
    expect(fake.reads).toHaveLength(6);

    fake.setState("paused");
    await vi.advanceTimersByTimeAsync(2_000);
    expect(fake.reads).toHaveLength(7);
    fake.dispose();
  });

  it("stops polling when the window hides without a read of its own, and reads again when it shows", async () => {
    const fake = await harness(RUNNING);
    await vi.advanceTimersByTimeAsync(500);
    const before = fake.reads.length;

    fake.setVisible(false);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(fake.reads).toHaveLength(before);

    fake.setVisible(true);
    await settle();
    expect(fake.reads).toHaveLength(before + 1);
    await vi.advanceTimersByTimeAsync(250);
    expect(fake.reads).toHaveLength(before + 2);
    fake.dispose();
  });

  it("reads nothing once its owner is gone, as when another tab is selected", async () => {
    const fake = await harness(RUNNING);
    await vi.advanceTimersByTimeAsync(500);
    const before = fake.reads.length;

    fake.dispose();
    await vi.advanceTimersByTimeAsync(5_000);

    expect(fake.reads).toHaveLength(before);
  });

  it("reads nothing while the engine is away, and at once when it returns, clearing the alert", async () => {
    const fake = await harness(PAUSED, false);
    await settle();
    expect(fake.live.failure()).toBeDefined();
    fake.setConnected(false);
    const away = fake.reads.length;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(fake.reads).toHaveLength(away);
    expect(fake.live.failure()).toBeDefined();

    await fake.connect();
    fake.setConnected(true);
    await settle();

    expect(fake.reads).toHaveLength(away + 1);
    expect(fake.live.failure()).toBeUndefined();
    expect(fake.live.isLoaded()).toBe(true);
    fake.dispose();
  });

  it("retries a failed read of a job nothing polls, without waiting for the connection signal", async () => {
    const fake = await harness(PAUSED, false);
    await settle();
    expect(fake.live.failure()).toBeDefined();

    await fake.connect();
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);

    expect(fake.live.failure()).toBeUndefined();
    expect(fake.live.isLoaded()).toBe(true);
    fake.dispose();
  });

  it("reads again from the held log after the engine went away and returned", async () => {
    const fake = await harness(PAUSED);
    await settle();
    const held = fake.lastSeq();
    fake.goAway();
    fake.setConnected(false);
    await vi.advanceTimersByTimeAsync(10_000);

    await fake.connect();
    fake.setConnected(true);
    await settle();

    expect(fake.reads.at(-1)).toEqual({ id: expect.any(String), include: ["log"], logAfter: held });
    fake.dispose();
  });
});
