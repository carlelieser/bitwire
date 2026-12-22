import { describe, expect, it } from "vitest";

import { EngineApi, type JobView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { JobSync } from "./sync";
import { JobTable } from "./table";

function job(id: string, state: JobView["state"] = "queued"): JobView {
  return { id, queue: "q", name: `${id}.iso`, input: "https://example.com", state, completedBytes: 0, createdAt: Number(id.slice(1)), position: 0, conflict: "rename" };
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
    expect(table.ids()).toEqual(["j2", "j1"]);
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

    expect(table.size).toBe(2);
  });
});
