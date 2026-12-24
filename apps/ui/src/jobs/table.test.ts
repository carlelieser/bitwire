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
  it("shows the newest job first by default", () => {
    const table = new JobTable();
    table.load([job("j1"), job("j3"), job("j2")]);

    expect(table.ids()).toEqual(["j3", "j2", "j1"]);
  });

  it("adds, updates, and removes jobs from events", () => {
    const table = new JobTable();
    table.load([job("j1")]);

    expect(table.apply({ method: "job.added", params: { seq: 1, job: job("j2") } })).toBe("membership");
    expect(table.apply({ method: "job.state", params: { seq: 2, id: "j1", previous: "queued", current: "active", view: job("j1", { state: "active" }) } })).toBe("rows");
    expect(table.apply({ method: "job.removed", params: { seq: 3, id: "j2" } })).toBe("membership");

    expect(table.ids()).toEqual(["j1"]);
    expect(table.row("j1")?.job.state).toBe("active");
  });

  it("reports a job whose name or input is not what it had as an identity change, from updates and state events alike", () => {
    const table = new JobTable();
    table.load([job("j1"), job("j2")]);
    const state = (id: string, changes: Partial<JobView>) => ({ method: "job.state", params: { seq: 2, id, previous: "queued", current: "active", view: job(id, { state: "active", ...changes }) } });

    expect(table.apply({ method: "job.updated", params: { seq: 1, job: job("j1", { name: "renamed.iso" }) } })).toBe("identity");
    expect(table.apply({ method: "job.updated", params: { seq: 2, job: job("j1", { name: "renamed.iso", input: "https://example.com/other" }) } })).toBe("identity");
    expect(table.apply({ method: "job.updated", params: { seq: 3, job: job("j1", { name: "renamed.iso", input: "https://example.com/other", completedBytes: 5 }) } })).toBe("rows");
    expect(table.apply(state("j2", { name: "found-out.iso" }))).toBe("identity");
    expect(table.apply(state("j2", { name: "found-out.iso", state: "paused" }))).toBe("rows");
  });

  it("takes bytes and speed from progress and drops speed when a job stops", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" })]);

    table.apply(progress("j1", 40, 1000));
    expect(table.row("j1")).toMatchObject({ speed: 1000, job: { completedBytes: 40, totalBytes: 100 } });

    table.apply({ method: "job.state", params: { seq: 2, id: "j1", previous: "active", current: "paused", view: job("j1", { state: "paused" }) } });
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

    table.apply({ method: "job.state", params: { seq: 3, id: "j1", previous: "active", current: "paused", view: job("j1", { state: "paused" }) } });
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
    table.apply({ method: "job.state", params: { seq: 3, id: "j1", previous: "verifying", current: "complete", view: job("j1", { state: "complete" }) } });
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

    table.apply({ method: "job.state", params: { seq: 2, id: "j1", previous: "active", current: "paused", view: job("j1", { state: "paused" }) } });
    expect(table.row("j1")?.connections).toBe(0);
  });

  it("sorts by a live column once and does not move rows as values change", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" }), job("j2", { state: "active" })]);
    table.apply(progress("j1", 10, 500));
    table.apply(progress("j2", 10, 100));

    table.setSort({ key: "speed", direction: "descending" });
    expect(table.ids()).toEqual(["j1", "j2"]);

    table.apply(progress("j2", 20, 9000));
    expect(table.ids()).toEqual(["j1", "j2"]);
  });

  it("sorts names naturally and puts unknown sizes last", () => {
    const table = new JobTable();
    table.load([job("j1", { name: "part10.zip", totalBytes: 5 }), job("j2", { name: "part9.zip" }), job("j3", { name: "Part1.zip", totalBytes: 9 })]);

    table.setSort({ key: "name", direction: "ascending" });
    expect(table.ids()).toEqual(["j3", "j2", "j1"]);

    table.setSort({ key: "size", direction: "descending" });
    expect(table.ids()).toEqual(["j3", "j1", "j2"]);
  });

  it("sorts checksum mismatches first and jobs without a checksum last", () => {
    const sum = (status: "verified" | "mismatch") => [{ algorithm: "sha256", expected: "00", isWeak: false, origin: "user" as const, status }];
    const table = new JobTable();
    table.load([job("j1", { checksums: sum("verified") }), job("j2"), job("j3", { checksums: sum("mismatch") })]);

    table.setSort({ key: "checksum", direction: "ascending" });
    expect(table.ids()).toEqual(["j3", "j1", "j2"]);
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

describe("JobTable filter", () => {
  const isFailed = (entry: JobView) => entry.state === "failed";
  const isSized = (entry: JobView) => entry.totalBytes !== undefined;
  const state = (id: string, to: JobView["state"]) => ({ method: "job.state", params: { seq: 2, id, previous: "queued", current: to, view: job(id, { state: to }) } });

  it("shows only the jobs that pass, and all again when it ends", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "failed" }), job("j2"), job("j3", { state: "failed" })]);

    expect(table.setFilter(() => isFailed)).toBe(true);
    expect([table.ids(), table.members]).toEqual([["j3", "j1"], 2]);
    expect(table.setFilter(null)).toBe(true);
    expect(table.ids()).toEqual(["j3", "j2", "j1"]);
  });

  it("lets a job in or out as its state changes, with no help from a read", () => {
    const table = new JobTable();
    table.load([job("j1"), job("j2", { state: "failed" })]);
    table.setFilter(() => isFailed);

    expect(table.apply(state("j1", "failed"))).toBe("membership");
    expect(table.ids()).toEqual(["j2", "j1"]);
    expect(table.apply(state("j2", "paused"))).toBe("membership");
    expect(table.ids()).toEqual(["j1"]);
  });

  it("lets a job in when its total size becomes known, and out when progress changes it", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" })]);
    table.setFilter(() => isSized);

    expect(table.ids()).toEqual([]);
    expect(table.apply(progress("j1", 1, 1))).toBe("membership");
    expect(table.ids()).toEqual(["j1"]);
    expect(table.apply(progress("j1", 2, 1))).toBe("rows");
    table.setFilter(() => (entry) => entry.totalBytes === 100);
    expect(table.apply({ method: "job.progress", params: { seq: 3, jobs: [{ id: "j1", completedBytes: 3, totalBytes: 200, bytesPerSecond: 1, connections: 1 }] } })).toBe("membership");
    expect(table.ids()).toEqual([]);
  });

  it("lists only what the filter, the view, and the search's matches all let through", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "failed" }), job("j2", { state: "failed" }), job("j3")]);
    table.setFilter(() => isFailed);
    table.setMatches(new Set(["j1", "j3"]));

    expect(table.ids()).toEqual(["j1"]);
    expect(table.isMember("j3")).toBe(false);
    table.setView({ kind: "state", state: "paused" });
    expect(table.ids()).toEqual([]);
  });

  it("asks its source again at each event, so a filter that depends on the clock or the zone is current", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "failed" }), job("j2", { state: "failed" })]);
    let filter: (entry: JobView) => boolean = () => true;
    table.setFilter(() => filter);
    expect(table.ids()).toEqual(["j2", "j1"]);

    filter = (entry) => entry.id === "j1";
    table.apply({ method: "job.progress", params: { seq: 1, jobs: [] } });

    expect(table.ids()).toEqual(["j1"]);
  });
});
