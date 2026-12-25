import { afterEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import { EngineApi, type JobView } from "../engine/rpc.gen";
import type { EngineChange, EngineNotification, EngineTransport } from "../engine/transport";
import { JobSync } from "./sync";
import { JobTable } from "./table";

function job(id: string, state: JobView["state"] = "queued"): JobView {
  return { id, queue: "q", name: `${id}.iso`, input: "https://example.com", state, completedBytes: 0, createdAt: Number(id.slice(1)), position: 0, category: "disk_images", isCategoryChosen: false, conflict: "rename" };
}

/** An engine whose `job.list` answers when the test says so. */
class FakeEngine implements EngineTransport {
  listener: (notification: EngineNotification) => void = () => undefined;
  watcher: (change: EngineChange) => void = () => undefined;
  /** Each call's answer in turn: a page, or an error it fails with. */
  pages: ({ jobs: JobView[]; nextCursor?: string } | Error)[] = [];
  listCalls: unknown[] = [];
  private release: () => void = () => undefined;
  private gate: Promise<void> = Promise.resolve();

  hold(): void {
    this.gate = new Promise((resolve) => (this.release = resolve));
  }

  open(): void {
    this.release();
  }

  connect = () => Promise.resolve({ engine: "0", apiVersion: 1, dataDir: "/data", methods: [], generation: 1 });

  generation = () => 1;

  restart = this.connect;

  watch(watcher: (change: EngineChange) => void): () => void {
    this.watcher = watcher;
    return () => (this.watcher = () => undefined);
  }

  async call(method: string, params?: unknown): Promise<unknown> {
    expect(method).toBe("job.list");
    this.listCalls.push(params);
    await this.gate;
    const answer = this.pages[this.listCalls.length - 1] ?? { jobs: [] };
    if (answer instanceof Error) {
      throw answer;
    }
    return answer;
  }

  listen(listener: (notification: EngineNotification) => void): () => void {
    this.listener = listener;
    return () => (this.listener = () => undefined);
  }
}

describe("JobSync", () => {
  it("loads every page", async () => {
    const engine = new FakeEngine();
    engine.pages = [{ jobs: [job("j1")], nextCursor: "j1" }, { jobs: [job("j2")] }];
    const table = new JobTable();

    await new JobSync(new EngineApi(engine), table, { changed: () => undefined }).start(engine);

    expect(engine.listCalls).toEqual([{ limit: 1000 }, { limit: 1000, cursor: "j1" }]);
    expect(table.ids()).toEqual(["j2", "j1"]);
  });

  it("applies events that arrive during loading on top of the list", async () => {
    const engine = new FakeEngine();
    engine.pages = [{ jobs: [job("j1")] }];
    engine.hold();
    const table = new JobTable();
    const sync = new JobSync(new EngineApi(engine), table, { changed: () => undefined });

    const started = sync.start(engine);
    engine.listener({ method: "job.state", params: { seq: 1, id: "j1", previous: "queued", current: "active", job: job("j1", "active") } });
    engine.open();
    await started;

    expect(table.row("j1")?.job.state).toBe("active");
  });

  it("reloads after a resync", async () => {
    const engine = new FakeEngine();
    engine.pages = [{ jobs: [job("j1")] }, { jobs: [job("j1"), job("j2")] }];
    const table = new JobTable();
    await new JobSync(new EngineApi(engine), table, { changed: () => undefined }).start(engine);

    engine.listener({ method: "events.resync", params: { seq: 5 } });
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(table.size).toBe(2);
  });

  it("tells its listener each event with what it did to the table, a resync included, and nothing for progress of a job it lacks", async () => {
    const engine = new FakeEngine();
    engine.pages = [{ jobs: [job("j1")] }, { jobs: [job("j1")] }];
    const heard: [string, string | undefined][] = [];
    const sync = new JobSync(new EngineApi(engine), new JobTable(), { changed: (change, notification) => heard.push([change, notification?.method]) });
    await sync.start(engine);
    heard.length = 0;

    engine.listener({ method: "job.updated", params: { seq: 1, job: { ...job("j1"), name: "renamed.iso" } } });
    engine.listener({ method: "job.progress", params: { seq: 2, jobs: [{ id: "j9", completedBytes: 1, bytesPerSecond: 0, connections: 0 }] } });
    engine.listener({ method: "events.resync", params: { seq: 3 } });

    expect(heard).toEqual([["identity", "job.updated"], ["resync", "events.resync"]]);
  });

  it("tries a failed load again after 1 s, 2 s, and 4 s, says each failure, and clears it when one answers", async () => {
    const engine = new FakeEngine();
    engine.pages = [new Error("busy"), new Error("busy"), new Error("busy"), { jobs: [job("j1")] }];
    const waited: number[] = [];
    const failures: unknown[] = [];
    const table = new JobTable();
    const sync = new JobSync(new EngineApi(engine), table, {
      changed: () => undefined,
      failed: (error) => failures.push(error === null ? null : (error as Error).message),
      delay: (ms) => (waited.push(ms), Promise.resolve()),
    });

    await sync.start(engine);

    expect(waited).toEqual([1000, 2000, 4000]);
    expect(failures).toEqual(["busy", "busy", "busy", null]);
    expect(table.ids()).toEqual(["j1"]);
  });

  it("after a resync whose load fails, loads again and applies the events heard after that load began", async () => {
    const engine = new FakeEngine();
    engine.pages = [{ jobs: [job("j1")] }, new Error("busy"), { jobs: [job("j1"), job("j2")] }];
    let retry: () => void = () => undefined;
    const table = new JobTable();
    const sync = new JobSync(new EngineApi(engine), table, { changed: () => undefined, delay: () => new Promise((resolve) => (retry = resolve)) });
    await sync.start(engine);

    engine.listener({ method: "events.resync", params: { seq: 5 } });
    await settle();
    engine.hold();
    retry();
    await settle();
    engine.listener({ method: "job.state", params: { seq: 6, id: "j2", previous: "queued", job: job("j2", "active") } });
    engine.open();
    await settle();
    engine.listener({ method: "job.state", params: { seq: 7, id: "j1", previous: "queued", job: job("j1", "active") } });

    expect(engine.listCalls).toHaveLength(3);
    expect(table.row("j2")?.job.state).toBe("active");
    expect(table.row("j1")?.job.state).toBe("active");
  });

  it("tries a failed load again at once when the engine connection returns, and not after it stops", async () => {
    const engine = new FakeEngine();
    engine.pages = [new Error("gone"), new Error("gone"), { jobs: [job("j1")] }];
    const table = new JobTable();
    const sync = new JobSync(new EngineApi(engine), table, { changed: () => undefined, delay: () => new Promise(() => undefined) });

    const started = sync.start(engine);
    await settle();
    engine.watcher({ kind: "connected", info: { engine: "0", apiVersion: 1, dataDir: "/data", methods: [], generation: 2 } });
    await settle();
    expect(engine.listCalls).toHaveLength(2);
    sync.stop();
    await started;

    expect(engine.listCalls).toHaveLength(2);
    expect(table.size).toBe(0);
  });

  it("loads again at once, and reports nothing, when a load out on an older connection fails after the engine's return", async () => {
    const engine = new FakeEngine();
    engine.pages = [new LinkError({ kind: "closed", cause: "early eof" }, { generation: 1, isStale: true }), { jobs: [job("j1")] }];
    const failures: unknown[] = [];
    const table = new JobTable();
    const sync = new JobSync(new EngineApi(engine), table, { changed: () => undefined, failed: (error) => failures.push(error), delay: () => new Promise(() => undefined) });

    engine.hold();
    const started = sync.start(engine);
    await settle();
    engine.watcher({ kind: "connected", info: { engine: "0", apiVersion: 1, dataDir: "/data", methods: [], generation: 2 } });
    engine.open();
    await settle();

    expect(engine.listCalls).toHaveLength(2);
    expect(failures).toEqual([]);
    expect(table.size).toBe(1);
    sync.stop();
    await started;
  });
});

describe("JobSync after stop", () => {
  afterEach(() => void vi.useRealTimers());

  it("arms no timer when a load that was out fails after stop", async () => {
    vi.useFakeTimers();
    const engine = new FakeEngine();
    engine.pages = [new Error("gone")];
    engine.hold();
    const started = new JobSync(new EngineApi(engine), new JobTable(), { changed: () => undefined });
    const loading = started.start(engine);
    await vi.advanceTimersByTimeAsync(0);

    started.stop();
    engine.open();
    await vi.advanceTimersByTimeAsync(0);

    expect(vi.getTimerCount()).toBe(0);
    await loading;
  });
});

/** Lets every promise already settled run its callbacks. */
function settle(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}
