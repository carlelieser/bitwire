import { describe, expect, it } from "vitest";

import type { EngineNotification } from "../engine/transport";
import { FakeEngine } from "./engine";
import { RETRYING_NAMES } from "./jobs";
import { QUEUE_NIGHT, QUEUE_WORK } from "./queues";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

function start() {
  const engine = new FakeEngine(SCENARIOS.all, NOW);
  const events: EngineNotification[] = [];
  engine.bus.listen((notification) => events.push(notification));
  const find = async (name: string) => (await engine.jobList()).jobs.find((entry) => entry.name === name);
  return { engine, events, find };
}

describe("jobs", () => {
  it("downloads a plugin's release asset, whose id is not one letter and digits, at a speed", async () => {
    const engine = new FakeEngine(SCENARIOS.plugins, NOW);
    await engine.jobResume({ ids: ["gh2"] });
    engine.tick(NOW + 1);
    engine.tick(NOW + 2);
    const resumed = await engine.jobGet({ id: "gh2" });
    expect(resumed.completedBytes).toBeGreaterThan(20_000_000);
  });

  it("pauses a running job and says so", async () => {
    const { engine, events, find } = start();
    const running = await find("ubuntu-26.04-desktop-amd64.iso");

    await engine.jobPause({ ids: [running?.id ?? ""] });

    expect((await find("ubuntu-26.04-desktop-amd64.iso"))?.pausedReason).toBe("user");
    expect(events.map((event) => event.method)).toEqual(["job.state"]);
  });

  it("keeps a resumed job paused while its queue is paused", async () => {
    const { engine, find } = start();
    const held = await find("paused-queue.bin");

    await engine.jobResume({ ids: [held?.id ?? ""] });

    expect((await find("paused-queue.bin"))?.state).toBe("paused");
  });

  it("retries a failed job and clears its error", async () => {
    const { engine, find } = start();
    const failed = await find("failed-network.bin");

    await engine.jobRetry({ ids: [failed?.id ?? ""] });

    expect(await find("failed-network.bin")).toMatchObject({ state: "queued", error: undefined });
  });

  it("moves a job to the top and the bottom of the one order every job holds", async () => {
    const { engine } = start();
    const [first, second] = (await engine.jobList()).jobs.filter((entry) => entry.queue === QUEUE_WORK).map((entry) => entry.id);
    const positions = async () => (await engine.jobList({ sort: { by: "position", direction: "ascending" } })).jobs.map((entry) => entry.position);
    const last = (await engine.jobList()).jobs.length - 1;

    await engine.jobMove({ ids: [second ?? ""], to: "top" });
    expect((await engine.jobGet({ id: second ?? "" })).position).toBe(0);
    await engine.jobMove({ ids: [second ?? ""], to: "bottom" });

    expect((await engine.jobGet({ id: second ?? "" })).position).toBe(last);
    expect((await engine.jobGet({ id: first ?? "" })).position).toBeLessThan(last);
    expect(await positions()).toEqual(Array.from({ length: last + 1 }, (_, index) => index));
  });

  it("refuses a duplicate unless told otherwise", async () => {
    const { engine } = start();
    const input = "https://downloads.example.com/queued-example.zip";

    await expect(engine.jobAdd({ inputs: [input] })).rejects.toMatchObject({ code: 1103, data: { kind: "duplicate" } });
    expect((await engine.jobAdd({ inputs: [input], onDuplicate: "skip" })).skipped).toHaveLength(1);
  });

  it("adds every link of a call, those a probe would refuse too, as the engine adds without probing", async () => {
    const { engine } = start();
    const inputs = ["https://files.example/a-broken.tar", "https://files.example/b-small.zip"];

    const { jobs } = await engine.jobAdd({ inputs });

    expect(jobs.map((job) => job.input)).toEqual(inputs);
  });

  it("starts an added job on the next tick", async () => {
    const { engine } = start();
    const [added] = (await engine.jobAdd({ inputs: ["https://example.com/small-file.bin"] })).jobs;

    engine.tick(NOW + 1);

    expect((await engine.jobGet({ id: added?.id ?? "" })).state).toBe("active");
  });
});

describe("tick", () => {
  it("finishes a download that reaches its size", async () => {
    const { engine, events, find } = start();

    for (let second = 1; second <= 30; second += 1) {
      engine.tick(NOW + second);
    }

    expect((await find("finishing-in-a-few-seconds.zip"))?.state).toBe("complete");
    expect(events.some((event) => event.method === "job.progress")).toBe(true);
  });

  it("retries a waiting job when its time comes, then waits again", async () => {
    const { engine, find } = start();
    const name = RETRYING_NAMES[0] ?? "";

    engine.tick(NOW + 8);
    expect((await find(name))?.state).toBe("active");
    engine.tick(NOW + 16);

    expect(await find(name)).toMatchObject({ state: "waiting", retryAt: NOW + 46 });
  });

  it("leaves a waiting job whose retry time passed alone", async () => {
    const { engine, find } = start();

    engine.tick(NOW + 1);

    expect((await find("waiting-retry-time-passed.iso"))?.state).toBe("waiting");
  });
});

describe("queues", () => {
  it("holds a queue's running and queued jobs when it pauses and releases them on resume", async () => {
    const { engine, find } = start();

    await engine.queuePause({ id: QUEUE_WORK });
    expect((await find("queued-example.zip"))?.pausedReason).toBe("queue");
    await engine.queueResume({ id: QUEUE_WORK });

    expect((await find("queued-example.zip"))?.state).toBe("queued");
  });

  it("moves a removed queue's jobs to the default queue", async () => {
    const { engine, find } = start();

    await engine.queueRemove({ id: QUEUE_NIGHT });

    expect((await find("paused-queue.bin"))?.queue).toBe("q-default");
    expect((await engine.queueList()).queues.map((queue) => queue.id)).not.toContain(QUEUE_NIGHT);
  });

  it("refuses to remove the default queue", async () => {
    await expect(start().engine.queueRemove({ id: "q-default" })).rejects.toThrow(/default queue/);
  });
});

describe("free space", () => {
  it("answers the scenario's room, or fails when it cannot be read", async () => {
    expect((await new FakeEngine(SCENARIOS["low-space"], NOW).fsFreeSpace()).freeBytes).toBe(2_000_000_000);
    await expect(new FakeEngine(SCENARIOS["space-unreadable"], NOW).fsFreeSpace()).rejects.toThrow(/could not be read/);
  });
});

describe("history", () => {
  it("tells a first run from a cleared history, and remembers an added download", async () => {
    const first = new FakeEngine(SCENARIOS.empty, NOW);
    const cleared = new FakeEngine(SCENARIOS["empty-cleared"], NOW);

    expect((await first.engineStatus()).hasHadJobs).toBe(false);
    expect((await cleared.engineStatus()).hasHadJobs).toBe(true);
    const added = await first.jobAdd({ inputs: ["https://example.com/small-file.bin"] });
    await first.jobRemove({ ids: added.jobs.map((entry) => entry.id) });

    expect((await first.engineStatus()).hasHadJobs).toBe(true);
  });
});

describe("undo", () => {
  it("puts removed jobs back where they were", async () => {
    const { engine } = start();
    const before = (await engine.jobList()).jobs.map((entry) => entry.id);
    const removed = await engine.jobRemove({ ids: before.slice(0, 2), deleteData: false });

    const restored = await engine.jobRestore({ undo: removed.undo ?? "" });

    expect((await engine.jobList()).jobs.map((entry) => entry.id)).toEqual(before);
    expect(restored.filesNotRestored).toEqual([]);
  });

  it("brings back rows whose files the Trash no longer holds", async () => {
    const engine = new FakeEngine(SCENARIOS["undo-files-gone"], NOW);
    const removed = await engine.jobRemove({ filter: { state: "complete" }, deleteData: true });

    const restored = await engine.jobRestore({ undo: removed.undo ?? "" });

    expect(restored.filesNotRestored).toEqual(removed.removed);
  });

  it("refuses an undo that comes too late as the engine does", async () => {
    const engine = new FakeEngine(SCENARIOS["undo-expired"], NOW);
    const removed = await engine.jobRemove({ filter: { state: "complete" } });

    const restored = engine.jobRestore({ undo: removed.undo ?? "" });

    await expect(restored).rejects.toMatchObject({ code: 1101, message: "that removal is final now", data: { kind: "not_found" } });
  });

  it("cannot bring back a cancelled download", async () => {
    const { engine, find } = start();
    const running = await find("ubuntu-26.04-desktop-amd64.iso");

    expect((await engine.jobRemove({ ids: [running?.id ?? ""] })).undo).toBeUndefined();
  });

  it("keeps a cancelled download's partial data when the disk refuses it, and brings the download back", async () => {
    const engine = new FakeEngine(SCENARIOS["data-kept"], NOW);
    const running = (await engine.jobList()).jobs.find((entry) => entry.name === "ubuntu-26.04-desktop-amd64.iso");
    const removed = await engine.jobRemove({ ids: [running?.id ?? ""] });

    expect(removed.dataKept).toEqual([{ id: running?.id, storage: "permission_denied" }]);
    const restored = await engine.jobRestore({ undo: removed.undo ?? "" });
    expect(restored.jobs.map((entry) => entry.id)).toEqual([running?.id]);
  });
});

describe("engine.setLimits", () => {
  const limitsOf = (events: { method: string; params?: unknown }[]) => events.filter((event) => event.method === "engine.limits").map((event) => (event.params as { download?: number }).download);

  it("sets the limit, leaves it when absent, lifts it with null, and tells of each change", async () => {
    const { engine, events } = start();

    await engine.engineSetLimits({ download: 5_000_000 });
    const left = await engine.engineSetLimits({});
    await engine.engineSetLimits({ download: null });

    expect(left).toEqual({ download: 5_000_000 });
    expect((await engine.settingsGet())["limits.download"]).toBeUndefined();
    expect(limitsOf(events)).toEqual([5_000_000, undefined]);
  });

  it.each([999, 100_000_000_001])("refuses %i with its field and rule", async (rate) => {
    const { engine } = start();

    await expect(engine.engineSetLimits({ download: rate })).rejects.toMatchObject({
      data: { kind: "invalid_input", field: "download", rule: { name: "outOfRange", min: 1_000, max: 100_000_000_000 } },
    });
  });

  it("refuses a change while a variable fixes the limit", async () => {
    const engine = new FakeEngine(SCENARIOS["limit-fixed"], NOW);

    await expect(engine.engineSetLimits({ download: 5_000_000 })).rejects.toMatchObject({ data: { kind: "invalid_input" } });
  });
});
