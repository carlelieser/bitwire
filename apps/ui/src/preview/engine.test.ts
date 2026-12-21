import { describe, expect, it } from "vitest";

import type { EngineNotification } from "../engine/transport";
import { FakeEngine } from "./engine";
import { RETRYING_NAMES } from "./jobs";
import { QUEUE_NIGHT, QUEUE_WORK } from "./queues";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const MB = 1_000_000;

function start() {
  const engine = new FakeEngine(SCENARIOS.all, NOW);
  const events: EngineNotification[] = [];
  engine.bus.listen((notification) => events.push(notification));
  const find = async (name: string) => (await engine.jobList()).jobs.find((entry) => entry.name === name);
  return { engine, events, find };
}

describe("jobs", () => {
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

  it("moves a job to the top and the bottom of its queue", async () => {
    const { engine, find } = start();
    const [first, second] = (await engine.jobList()).jobs.filter((entry) => entry.queue === QUEUE_WORK).map((entry) => entry.id);

    await engine.jobMove({ ids: [second ?? ""], to: "top" });
    expect((await engine.jobGet({ id: second ?? "" })).position).toBe(0);
    await engine.jobMove({ ids: [second ?? ""], to: "bottom" });

    expect((await engine.jobGet({ id: first ?? "" })).position).toBe(0);
    expect(await find("queued-third-example.zip")).toMatchObject({ position: 1 });
  });

  it("refuses a duplicate unless told otherwise", async () => {
    const { engine } = start();
    const input = "https://downloads.example.com/queued-example.zip";

    await expect(engine.jobAdd({ inputs: [input] })).rejects.toMatchObject({ code: 1103, data: { kind: "duplicate" } });
    expect((await engine.jobAdd({ inputs: [input], onDuplicate: "skip" })).skipped).toHaveLength(1);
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

describe("checksums", () => {
  const SMALL = "https://example.com/small-file.bin";
  const SUM = "ab".repeat(32);
  const startWith = () => {
    const engine = new FakeEngine(SCENARIOS.integrity, NOW);
    const events: EngineNotification[] = [];
    engine.bus.listen((notification) => events.push(notification));
    const add = async (checksum: string) => (await engine.jobAdd({ inputs: [{ input: SMALL, name: "mine.bin", checksum }] })).jobs[0];
    const run = (seconds: number) => {
      for (let second = 1; second <= seconds; second += 1) {
        engine.tick(NOW + second);
      }
    };
    return { engine, events, add, run };
  };

  it("keeps the name and the user's checksum an entry came with", async () => {
    const added = await startWith().add(`SHA-256:${SUM.toUpperCase()}`);

    expect(added).toMatchObject({ name: "mine.bin", checksums: [{ algorithm: "sha256", expected: SUM, origin: "user", status: "unverified", isWeak: false }] });
  });

  it("finds a published checksum only while discovery is on", async () => {
    const off = new FakeEngine(SCENARIOS.integrity, NOW);
    const on = new FakeEngine(SCENARIOS["published-checksums"], NOW);
    const input = "https://downloads.example.com/published.iso?token=1";

    expect((await off.jobProbe({ input })).publishedChecksum).toBeUndefined();
    expect((await on.jobProbe({ input })).publishedChecksum?.url).toBe("https://downloads.example.com/published.iso.sha256");
    expect((await on.jobProbe({ input: "https://downloads.example.com/plain.iso" })).publishedChecksum).toBeUndefined();
  });

  it("keeps a published checksum with its sidecar file as the origin", async () => {
    const engine = new FakeEngine(SCENARIOS.integrity, NOW);

    const { jobs } = await engine.jobAdd({ inputs: [{ input: "https://downloads.example.com/x.iso", checksum: `md5:${"c".repeat(32)}`, publishedChecksum: `sha256:${SUM}` }] });

    expect(jobs[0]?.checksums?.map((entry) => entry.origin)).toEqual(["user", "sidecar"]);
  });

  it("shows failed blocks as not written until the job downloads again", async () => {
    const engine = new FakeEngine(SCENARIOS.integrity, NOW);
    const failed = (await engine.jobList()).jobs.find((entry) => entry.name === "failed-blocks-in-segment-map.iso");
    const id = failed?.id ?? "";

    const before = (await engine.jobGet({ id, include: ["segments"] })).segments;
    await engine.jobRetry({ ids: [id], isRestart: true });
    const after = (await engine.jobGet({ id, include: ["segments"] })).segments;

    expect(before?.failed).toEqual([[300 * MB, 340 * MB], [720 * MB, 728 * MB]]);
    expect(before?.complete).toEqual([[0, 300 * MB], [340 * MB, 640 * MB]]);
    expect(after?.failed).toBeUndefined();
  });

  it("refuses a checksum nothing recognizes, as the engine does", async () => {
    await expect(startWith().add("abc")).rejects.toMatchObject({ code: 1104, message: '"abc" is not a recognized checksum', data: { kind: "invalid_input" } });
  });

  it("replaces and removes the user's checksum and keeps the others", async () => {
    const { engine } = startWith();
    const two = (await engine.jobList()).jobs.find((entry) => entry.name === "unsupported-plugin-algorithm.iso");

    await engine.jobUpdate({ id: two?.id ?? "", checksum: `md5:${"c".repeat(32)}` });
    expect((await engine.jobGet({ id: two?.id ?? "" })).checksums?.map((entry) => [entry.algorithm, entry.origin])).toEqual([["md5", "user"], ["xxh3", "plugin"], ["sha256", "sidecar"]]);
    await engine.jobUpdate({ id: two?.id ?? "", checksum: null });

    expect((await engine.jobGet({ id: two?.id ?? "" })).checksums?.map((entry) => entry.origin)).toEqual(["plugin", "sidecar"]);
  });

  it("verifies a finished download, reporting the bytes hashed, and completes it", async () => {
    const { engine, events, add, run } = startWith();
    const added = await add(`sha256:${SUM}`);

    run(30);

    const hashed = events.flatMap((event) => (event.method === "job.progress" ? (event.params as { jobs: { id: string; verifiedBytes?: number }[] }).jobs : [])).filter((progress) => progress.id === added?.id && progress.verifiedBytes !== undefined);
    expect(hashed.length).toBeGreaterThan(1);
    expect(hashed.map((progress) => progress.verifiedBytes)).toEqual([...hashed.map((progress) => progress.verifiedBytes)].sort((left, right) => (left ?? 0) - (right ?? 0)));
    expect(Math.max(...hashed.map((progress) => progress.verifiedBytes ?? 0))).toBeLessThan(added?.totalBytes ?? 0);
    expect(await engine.jobGet({ id: added?.id ?? "" })).toMatchObject({ state: "complete", checksums: [{ status: "verified", actual: SUM }] });
  });

  it("fails a download whose digest ends in dead, with the digest it computed", async () => {
    const { engine, add, run } = startWith();
    const added = await add(`sha256:${SUM.slice(0, -4)}dead`);

    run(30);

    expect(await engine.jobGet({ id: added?.id ?? "" })).toMatchObject({ state: "failed", error: { kind: "checksum_mismatch" }, checksums: [{ status: "mismatch", actual: `${SUM.slice(0, -4)}beef` }] });
  });

  it("completes a download whose only checksum no verifier handles, unenforced", async () => {
    const { engine, add, run } = startWith();
    const added = await add("xxh3:2d06800538d394c2");

    run(30);

    expect(await engine.jobGet({ id: added?.id ?? "" })).toMatchObject({ state: "complete", checksums: [{ algorithm: "xxh3", status: "unsupported" }] });
  });

  it("holds the job set part-way through verifying at the same share", async () => {
    const { events, run } = startWith();

    run(3);

    const shares = events.flatMap((event) => (event.method === "job.progress" ? (event.params as { jobs: { completedBytes: number; verifiedBytes?: number }[] }).jobs : [])).filter((progress) => progress.verifiedBytes === 630_000_000);
    expect(shares.map((progress) => progress.completedBytes)).toEqual([1_000_000_000, 1_000_000_000, 1_000_000_000]);
  });

  it("clears what verifying found when a failed job downloads again", async () => {
    const { engine, add, run } = startWith();
    const added = await add(`sha256:${SUM.slice(0, -4)}dead`);
    run(30);

    await engine.jobRetry({ ids: [added?.id ?? ""], isRestart: true });

    expect((await engine.jobGet({ id: added?.id ?? "" })).checksums).toEqual([expect.objectContaining({ status: "unverified" })]);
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

describe("refusals", () => {
  it("fails a probe as the HTTP adapter does, with the status or detail in the data", async () => {
    const { engine } = start();
    const probe = (input: string) => engine.jobProbe({ input });

    await expect(probe("https://files.example.org/broken.zip")).rejects.toMatchObject({
      code: 1104,
      message: "files.example.org answered 404 Not Found",
      data: { kind: "invalid_input", error: { kind: "no_source", status: 404 } },
    });
    await expect(probe("https://unresolvable.example/a.zip")).rejects.toMatchObject({ data: { error: { kind: "network", detail: "unresolved_host" } } });
    await expect(probe("https://untrusted.example/a.zip")).rejects.toMatchObject({ data: { error: { kind: "tls", detail: "untrusted_certificate" } } });
  });

  it("refuses a name another download has, naming it in the data", async () => {
    const { engine, find } = start();
    const running = await find("ubuntu-26.04-desktop-amd64.iso");

    const renamed = engine.jobUpdate({ id: running?.id ?? "", name: "finishing-in-a-few-seconds.zip" });

    await expect(renamed).rejects.toMatchObject({ code: 1104, data: { kind: "invalid_input", takenName: "finishing-in-a-few-seconds.zip" } });
  });

  it("refuses a read-only folder as the disk would", async () => {
    const { engine, find } = start();
    const running = await find("ubuntu-26.04-desktop-amd64.iso");

    const moved = engine.jobUpdate({ id: running?.id ?? "", directory: "/Volumes/read-only" });

    await expect(moved).rejects.toMatchObject({ code: 1301, message: "check_folder failed for /Volumes/read-only: PermissionDenied", data: { kind: "storage", storage: "permission_denied" } });
  });

  it("refuses renaming a download that sits in a read-only folder", async () => {
    const { engine, find } = start();
    const paused = await find("paused-all.bin");

    const renamed = engine.jobUpdate({ id: paused?.id ?? "", name: "renamed.bin" });

    await expect(renamed).rejects.toMatchObject({ code: 1301, data: { kind: "storage", storage: "permission_denied" } });
  });

  it("refuses a link no adapter downloads, and a missing download folder", async () => {
    const { engine } = start();

    await expect(engine.jobAdd({ inputs: ["https://a.example/unsupported.bin"] })).rejects.toMatchObject({ code: 1201, message: "no adapter downloads https://a.example/unsupported.bin" });
    await expect(engine.settingsPatch({ "storage.default_dir": "/Users/preview/missing" })).rejects.toMatchObject({
      message: "storage.default_dir is not an existing folder",
    });
  });
});

describe("settings", () => {
  it("refuses a value an environment variable fixes", async () => {
    await expect(start().engine.settingsPatch({ "connections.per_host": 2 })).rejects.toMatchObject({
      code: 1104,
      message: "connections.per_host is set by BITWIRE_CONNECTIONS_PER_HOST, which takes precedence",
    });
  });

  it("stores a patch and tells listeners", async () => {
    const { engine, events } = start();

    const view = await engine.settingsPatch({ "connections.per_job": 3 });

    expect(view["connections.per_job"]).toBe(3);
    expect(view.sources["connections.per_job"]).toEqual({ layer: "stored" });
    expect(events.map((event) => event.method)).toEqual(["settings.changed"]);
  });

  it("resets everything except what a variable or flag fixes", async () => {
    const view = await start().engine.settingsReset({});

    expect(view["connections.per_job"]).toBe(12);
    expect(view["retry.max_attempts"]).toBe(10);
    expect(view["connections.per_host"]).toBe(4);
    expect(view["connections.global"]).toBe(128);
  });

  it("keeps insecure hosts as the engine does and refuses one that is not a host", async () => {
    const { engine } = start();

    const view = await engine.settingsPatch({ "tls.insecure_hosts": ["NAS.local", "10.0.0.2", "nas.local"] });

    expect(view["tls.insecure_hosts"]).toEqual(["10.0.0.2", "nas.local"]);
    await expect(engine.settingsPatch({ "tls.insecure_hosts": ["bad!host"] })).rejects.toMatchObject({ code: 1104, message: 'tls.insecure_hosts "bad!host" is not a host name or IP address', data: { kind: "invalid_input" } });
    await expect(engine.settingsPatch({ "tls.insecure_hosts": ["999.1.1.1"] })).rejects.toThrow('tls.insecure_hosts "999.1.1.1" is not a host name or IP address');
    await expect(new FakeEngine(SCENARIOS["insecure-hosts-variable"], NOW).settingsPatch({ "tls.insecure_hosts": [] })).rejects.toMatchObject({ message: "tls.insecure_hosts is set by BITWIRE_TLS_INSECURE_HOSTS, which takes precedence", data: { kind: "invalid_input" } });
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
});
