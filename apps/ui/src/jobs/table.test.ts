import { describe, expect, it } from "vitest";

import { EngineApi, type JobView } from "../engine/rpc.gen";
import { nextSort, send, spaceActions } from "./commands";
import { JobTable } from "./table";

function job(id: string, overrides: Partial<JobView> = {}): JobView {
  return { id, queue: "q", name: `${id}.iso`, input: `https://example.com/${id}.iso`, state: "queued", completedBytes: 0, createdAt: Number(id.slice(1)), position: 0, category: "disk_images", isCategoryChosen: false, conflict: "rename", ...overrides };
}

function progress(id: string, completedBytes: number, bytesPerSecond: number, connections = 1) {
  return { method: "job.progress", params: { seq: 1, jobs: [{ id, completedBytes, totalBytes: 100, bytesPerSecond, connections }] } };
}

describe("JobTable", () => {
  it("adds, updates, and removes jobs from events", () => {
    const table = new JobTable();
    table.load([job("j1")]);

    expect(table.apply({ method: "job.added", params: { seq: 1, job: job("j2") } })).toBe("rows");
    expect(table.apply({ method: "job.state", params: { seq: 2, id: "j1", previous: "queued", job: job("j1", { state: "active" }) } })).toBe("rows");
    expect(table.apply({ method: "job.removed", params: { seq: 3, id: "j2" } })).toBe("rows");
    expect(table.apply({ method: "job.removed", params: { seq: 4, id: "j2" } })).toBe("none");

    expect([...table.jobs()].map((each) => each.id)).toEqual(["j1"]);
    expect(table.row("j1")?.job.state).toBe("active");
  });

  it("takes bytes and speed from progress and drops speed when a job stops", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" })]);

    table.apply(progress("j1", 40, 1000));
    expect(table.row("j1")).toMatchObject({ speed: 1000, job: { completedBytes: 40, totalBytes: 100 } });

    table.apply({ method: "job.state", params: { seq: 2, id: "j1", previous: "active", job: job("j1", { state: "paused" }) } });
    expect(table.row("j1")?.speed).toBe(0);
  });

  it("counts a job's added, updated, and state events in its revision, and not its progress", () => {
    const table = new JobTable();
    const running = job("j1", { state: "active" });
    table.apply({ method: "job.added", params: { seq: 1, job: running } });
    const added = table.row("j1")?.revision;

    table.apply(progress("j1", 40, 1000));
    table.apply(progress("j1", 50, 1000));
    expect(table.row("j1")?.revision).toBe(added);

    table.apply({ method: "job.updated", params: { seq: 2, job: running } });
    expect(table.row("j1")?.revision).toBe((added ?? 0) + 1);

    table.apply({ method: "job.state", params: { seq: 3, id: "j1", previous: "active", job: job("j1", { state: "paused" }) } });
    expect(table.row("j1")?.revision).toBe((added ?? 0) + 2);
  });

  it("counts on across a reload, so a job read before it is read again", () => {
    const table = new JobTable();
    table.load([job("j1")]);
    const before = table.row("j1")?.revision ?? 0;

    table.load([job("j1")]);

    expect(table.row("j1")?.revision).toBe(before + 1);
  });

  it("keeps the bytes hashed while a job verifies and drops them when it leaves that state", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "verifying", completedBytes: 100 })]);
    const hashed = (verifiedBytes: number) => ({ method: "job.progress", params: { seq: 1, jobs: [{ id: "j1", completedBytes: 100, bytesPerSecond: 0, connections: 0, verifiedBytes }] } });

    table.apply(hashed(63));
    table.apply({ method: "job.updated", params: { seq: 2, job: job("j1", { state: "verifying", completedBytes: 100, name: "renamed.iso" }) } });
    expect(table.row("j1")?.verifiedBytes).toBe(63);

    table.apply(progress("j1", 100, 0));
    expect(table.row("j1")?.verifiedBytes).toBeUndefined();

    table.apply(hashed(80));
    table.apply({ method: "job.state", params: { seq: 3, id: "j1", previous: "verifying", job: job("j1", { state: "complete" }) } });
    expect(table.row("j1")?.verifiedBytes).toBeUndefined();
  });

  it("starts a later verification of the same job with nothing hashed", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "verifying", completedBytes: 100 })]);
    table.apply({ method: "job.progress", params: { seq: 1, jobs: [{ id: "j1", completedBytes: 100, bytesPerSecond: 0, connections: 0, verifiedBytes: 100 }] } });

    table.apply({ method: "job.updated", params: { seq: 2, job: job("j1", { state: "starting", completedBytes: 0 }) } });
    table.apply({ method: "job.updated", params: { seq: 3, job: job("j1", { state: "verifying", completedBytes: 100 }) } });

    expect(table.row("j1")?.verifiedBytes).toBeUndefined();
  });

  it("takes the connection count from progress and drops it when a job stops", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" })]);

    table.apply(progress("j1", 40, 1000, 6));
    expect(table.row("j1")?.connections).toBe(6);

    table.apply({ method: "job.state", params: { seq: 2, id: "j1", previous: "active", job: job("j1", { state: "paused" }) } });
    expect(table.row("j1")?.connections).toBe(0);
  });

  it("finds the job an input was added with, however the URL is typed", () => {
    const table = new JobTable();
    table.load([job("j1")]);

    expect(table.withInput("HTTPS://EXAMPLE.com/j1.iso")?.job.id).toBe("j1");
    expect(table.withInput("https://example.com/J1.iso")).toBeUndefined();
  });

  it("finds the job for a link that holds a login, which the job keeps apart from its link", () => {
    const table = new JobTable();
    table.load([job("j1")]);

    expect(table.withInput("https://ann:pw@example.com/j1.iso")?.job.id).toBe("j1");
    expect(table.withInput("https://ann@example.com/j1.iso")?.job.id).toBe("j1");
    expect(table.withInput("https://ann:pw@example.com/J1.iso")).toBeUndefined();
  });

  it("finds a job by its link as jobs come, change their link, and go", () => {
    const table = new JobTable();
    table.load([job("j1")]);
    expect(table.withInput("https://example.com/j2.iso")).toBeUndefined();

    table.apply({ method: "job.added", params: { seq: 1, job: job("j2") } });
    expect(table.withInput("https://example.com/j2.iso")?.job.id).toBe("j2");
    table.apply({ method: "job.updated", params: { seq: 2, job: job("j1", { input: "https://example.com/moved.iso" }) } });
    expect(table.withInput("https://example.com/j1.iso")).toBeUndefined();
    expect(table.withInput("https://example.com/moved.iso")?.job.id).toBe("j1");
    table.apply({ method: "job.removed", params: { seq: 3, id: "j2" } });
    expect(table.withInput("https://example.com/j2.iso")).toBeUndefined();
  });

  it("asks for a reload on resync", () => {
    expect(new JobTable().apply({ method: "events.resync", params: { seq: 9 } })).toBe("resync");
  });
});

describe("list commands", () => {
  it("cycles a header through ascending, descending, and the default order", () => {
    const ascending = nextSort(null, "size");
    const descending = nextSort(ascending, "size");

    expect(ascending).toEqual({ key: "size", direction: "ascending" });
    expect(descending).toEqual({ key: "size", direction: "descending" });
    expect(nextSort(descending, "size")).toBeNull();
    expect(nextSort(descending, "name")).toEqual({ key: "name", direction: "ascending" });
  });

  it("pauses with Space when anything can pause, and resumes or retries otherwise", () => {
    const row = (id: string, state: JobView["state"]) => ({ job: job(id, { state }), speed: 0, connections: 0, revision: 0 });

    expect(spaceActions([row("j1", "active"), row("j2", "paused"), row("j3", "complete")])).toEqual([{ command: "pause", ids: ["j1"] }]);
    expect(spaceActions([row("j2", "paused"), row("j4", "failed")])).toEqual([
      { command: "resume", ids: ["j2"] },
      { command: "retry", ids: ["j4"] },
    ]);
    expect(spaceActions([row("j3", "complete")])).toEqual([]);
  });

  it("retries through job.retry, since the engine resumes only paused jobs", async () => {
    const calls: unknown[] = [];
    const api = new EngineApi({ call: (method, params) => Promise.resolve(calls.push([method, params])) });

    await send(api, { command: "retry", ids: ["j1"] });
    await send(api, { command: "restart", ids: ["j1"] });

    expect(calls).toEqual([
      ["job.retry", { ids: ["j1"] }],
      ["job.retry", { ids: ["j1"], isRestart: true }],
    ]);
  });
});
