import { describe, expect, it } from "vitest";

import { EngineApi, type JobView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { JobSync } from "./sync";
import { JobTable } from "./table";

function job(id: string, state: JobView["state"] = "queued"): JobView {
  return { id, queue: "q", name: `${id}.iso`, input: "https://example.com", state, completedBytes: 0, createdAt: Number(id.slice(1)), position: 0, category: "disk_images", isCategoryChosen: false, conflict: "rename" };
}

/** An engine whose `job.list` answers when the test says so. */
class FakeEngine implements EngineTransport {
  listener: (notification: EngineNotification) => void = () => undefined;
  pages: { jobs: JobView[]; nextCursor?: string }[] = [];
  listCalls: unknown[] = [];
  private release: () => void = () => undefined;
  private gate: Promise<void> = Promise.resolve();

  hold(): void {
    this.gate = new Promise((resolve) => (this.release = resolve));
  }

  open(): void {
    this.release();
  }

  connect = () => Promise.resolve({ engine: "0", apiVersion: 1, dataDir: "/data" });

  restart = this.connect;

  watch = () => () => undefined;

  async call(method: string, params?: unknown): Promise<unknown> {
    expect(method).toBe("job.list");
    this.listCalls.push(params);
    await this.gate;
    return this.pages[this.listCalls.length - 1] ?? { jobs: [] };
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

    await new JobSync(new EngineApi(engine), table, () => undefined).start(engine);

    expect(engine.listCalls).toEqual([{ limit: 1000 }, { limit: 1000, cursor: "j1" }]);
    expect([...table.jobs()].map((each) => each.id)).toEqual(["j1", "j2"]);
  });

  it("applies events that arrive during loading on top of the list", async () => {
    const engine = new FakeEngine();
    engine.pages = [{ jobs: [job("j1")] }];
    engine.hold();
    const table = new JobTable();
    const sync = new JobSync(new EngineApi(engine), table, () => undefined);

    const started = sync.start(engine);
    engine.listener({ method: "job.state", params: { seq: 1, id: "j1", previous: "queued", job: job("j1", "active") } });
    engine.open();
    await started;

    expect(table.row("j1")?.job.state).toBe("active");
  });

  it("reloads after a resync", async () => {
    const engine = new FakeEngine();
    engine.pages = [{ jobs: [job("j1")] }, { jobs: [job("j1"), job("j2")] }];
    const table = new JobTable();
    await new JobSync(new EngineApi(engine), table, () => undefined).start(engine);

    engine.listener({ method: "events.resync", params: { seq: 5 } });
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect([...table.jobs()]).toHaveLength(2);
  });

  it("tells its listener each event with what it did to the table, a resync included, and nothing for progress of a job it lacks", async () => {
    const engine = new FakeEngine();
    engine.pages = [{ jobs: [job("j1")] }, { jobs: [job("j1")] }];
    const heard: [string, string | undefined][] = [];
    const sync = new JobSync(new EngineApi(engine), new JobTable(), (change, notification) => heard.push([change, notification?.method]));
    await sync.start(engine);
    heard.length = 0;

    engine.listener({ method: "job.updated", params: { seq: 1, job: { ...job("j1"), name: "renamed.iso" } } });
    engine.listener({ method: "job.progress", params: { seq: 2, jobs: [{ id: "j9", completedBytes: 1, bytesPerSecond: 0, connections: 0 }] } });
    engine.listener({ method: "events.resync", params: { seq: 3 } });

    expect(heard).toEqual([["rows", "job.updated"], ["resync", "events.resync"]]);
  });
});
