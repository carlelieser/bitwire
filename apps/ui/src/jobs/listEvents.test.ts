import { describe, expect, it } from "vitest";

import { RETRY_FIRST_MS, RETRY_LAST_MS } from "../detail/retry";
import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { EVENT_MAX_WAIT_MS, EVENT_PAUSE_MS, ListEvents, MOST_CHECKED } from "./listEvents";
import { listQuery } from "./listQuery";
import { PAGE } from "./listRead";
import { ListWindow } from "./listWindow";
import type { Sort } from "./tableOrder";

/** Named n001, n002, … so a sort by name lists them in number order. */
function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { name: `n${String(index + 1).padStart(5, "0")}.iso`, createdAt: index + 1, state: "queued" }));
}

const BY_NAME: Sort = { key: "name", direction: "ascending" };

/** A window over the fake engine, its events fed to ListEvents as the engine sends them. */
async function watched(list: GatedList, input: { sort?: Sort | null; query?: string } = {}) {
  const scheduler = new ManualScheduler();
  const anchors: number[] = [];
  const onAnchor = (index: number) => anchors.push(index);
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor });
  const events = new ListEvents({ api: list.api, scheduler, window, onRows: () => undefined, onAnchor });
  list.engine.bus.listen((notification) => events.receive(notification));
  window.setQuery(listQuery(null, { view: ALL, filters: {}, query: input.query ?? "", sort: input.sort === undefined ? BY_NAME : input.sort }));
  window.show(0, 20);
  const drain = () => drained(list, scheduler);
  await drain();
  const settle = async (ms = EVENT_PAUSE_MS) => (scheduler.advance(ms), await drain());
  return { window, events, scheduler, anchors, settle, drain };
}

const names = (window: ListWindow) => window.ids().map((id) => window.row(id)?.job.name);

describe("the list window under events", () => {
  it("checks the jobs events touched together, once events pause, and at the latest after the longest wait", async () => {
    const list = new GatedList(jobs(10));
    const { settle } = await watched(list);
    const before = list.calls.length;

    for (let beat = 0; beat < 9; beat += 1) {
      await list.engine.jobUpdate({ id: `j${beat + 1}`, name: `n${String(beat + 1).padStart(5, "0")}-b.iso` });
      await settle(EVENT_PAUSE_MS - 1);
    }
    const checks = list.calls.slice(before);

    expect(checks.length).toBeGreaterThan(0);
    expect(checks[0]?.ids?.slice(0, 7)).toEqual(["j1", "j2", "j3", "j4", "j5", "j6", "j7"]);
  });

  it("puts a renamed job where the engine's order now has it, and keeps the count", async () => {
    const list = new GatedList(jobs(30));
    const { window, settle } = await watched(list);

    await list.engine.jobUpdate({ id: "j2", name: "n00010x.iso" });
    await settle();

    expect(window.ids().slice(0, 11)).toEqual(["j1", "j3", "j4", "j5", "j6", "j7", "j8", "j9", "j10", "j2", "j11"]);
    expect(window.total).toBe(30);
  });

  it("lists and counts a new job that matches, and leaves out one that does not", async () => {
    const list = new GatedList(jobs(5));
    const { window, settle } = await watched(list, { query: "n0" });

    await list.engine.jobAdd({ inputs: [{ input: "https://example.com/n00003x.iso" }, { input: "https://example.com/other.iso" }] });
    await settle();

    expect(names(window)).toEqual(["n00001.iso", "n00002.iso", "n00003.iso", "n00003x.iso", "n00004.iso", "n00005.iso"]);
    expect(window.total).toBe(6);
  });

  it("drops a job that stops matching from the list and the count, but keeps a selected one on screen, marked and uncounted", async () => {
    const list = new GatedList(jobs(5));
    const { window, settle } = await watched(list, { query: "n0" });
    window.pin(new Set(["j2"]));

    await list.engine.jobUpdate({ id: "j1", name: "gone.iso" });
    await list.engine.jobUpdate({ id: "j2", name: "away.iso" });
    await settle();

    expect(window.ids()).toEqual(["j2", "j3", "j4", "j5"]);
    expect([window.rows.isOutside("j2"), window.total]).toEqual([true, 3]);
    window.pin(new Set());
    expect(window.ids()).toEqual(["j3", "j4", "j5"]);
  });

  it("leaves a job that sorts after every row read to the page that brings it", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle } = await watched(list);
    const read = window.ids().length;

    await list.engine.jobUpdate({ id: "j1", name: "zzz.iso" });
    await settle();

    expect(window.ids()).toHaveLength(read - 1);
    expect(window.ids()).not.toContain("j1");
    expect(window.total).toBe(3_000);
  });

  it("reads the list again from the top for more touched jobs than it checks at once, and after lost events", async () => {
    const list = new GatedList(jobs(MOST_CHECKED + 10));
    const { window, events, settle, drain } = await watched(list);
    const fromTop = () => list.calls.filter((call) => call.cursor === undefined && call.ids === undefined && call.limit !== 1).length;

    await list.engine.jobPause({ ids: window.ids().slice(0, MOST_CHECKED + 1) as string[] });
    await settle(EVENT_MAX_WAIT_MS);
    expect(fromTop()).toBe(2);

    events.receive({ method: "events.resync", params: { seq: 9 } });
    await drain();
    expect(fromTop()).toBe(3);
  });

  it("keeps the rows shown when a check fails, and checks the same jobs again later, events not bringing it forward", async () => {
    const list = new GatedList(jobs(5));
    const { window, settle } = await watched(list);
    list.failures.push(new EngineError({ code: -32010, message: "busy", data: { kind: "busy" } }));

    await list.engine.jobUpdate({ id: "j1", name: "n00009.iso" });
    await settle();
    expect(window.lastFailure?.kind).toBe("failed");
    expect(names(window)[0]).toBe("n00009.iso");
    const failed = list.calls.length;
    await list.engine.jobUpdate({ id: "j2", name: "n00008.iso" });
    await settle(RETRY_FIRST_MS - 1);
    expect(list.calls).toHaveLength(failed);
    await settle(1);

    expect(names(window)).toEqual(["n00003.iso", "n00004.iso", "n00005.iso", "n00008.iso", "n00009.iso"]);
    expect(window.lastFailure).toBeNull();
  });

  it("does not move rows under a live sort, and lists a job that comes to match first", async () => {
    const list = new GatedList(jobs(4));
    const { window, settle } = await watched(list, { query: "n0" });
    const byName = listQuery(null, { view: ALL, filters: {}, query: "n0", sort: BY_NAME });
    window.setQuery(listQuery(byName, { view: ALL, filters: {}, query: "n0", sort: { key: "speed", direction: "descending" } }));
    const order = window.ids();
    expect(order).toEqual(["j1", "j2", "j3", "j4"]);

    await list.engine.jobUpdate({ id: "j1", name: "n00099.iso" });
    await list.engine.jobAdd({ inputs: [{ input: "https://example.com/n00000.iso" }] });
    await settle();

    expect(window.ids().slice(1)).toEqual(order);
    expect(window.row(window.ids()[0] ?? "")?.job.name).toBe("n00000.iso");
  });

  it("keeps the first row in view on screen when jobs above it come or go", async () => {
    const list = new GatedList(jobs(100));
    const { window, anchors, settle, drain } = await watched(list);
    window.show(40, 60);
    await drain();
    const top = window.ids()[40];

    await list.engine.jobUpdate({ id: "j1", name: "n00050x.iso" });
    await list.engine.jobUpdate({ id: "j2", name: "n00050y.iso" });
    await settle();

    expect(anchors).toEqual([38]);
    expect(window.ids()[38]).toBe(top);
  });

  it("finds the places of many touched jobs in a few reads of at most a page of ids each, not one read a job", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    window.reach(2_999);
    await drain();
    const before = list.calls.length;

    for (let at = 1; at <= 40; at += 1) {
      await list.engine.jobUpdate({ id: `j${at * 70}`, name: `n${String(at * 37).padStart(5, "0")}x.iso` });
    }
    await settle();

    const checks = list.calls.slice(before);
    expect(checks.length).toBeLessThanOrEqual(4);
    expect(checks.every((call) => (call.ids?.length ?? call.limit ?? 0) <= PAGE)).toBe(true);
    const { ids } = await list.engine.jobList({ sort: { by: "name", direction: "ascending" }, fields: "ids", limit: PAGE });
    expect(window.ids().slice(0, PAGE)).toEqual(ids);
  });

  it("forgets a failed check's wait when the list is read again, so events after it are checked at the pause", async () => {
    const list = new GatedList(jobs(5));
    const { window, scheduler, settle } = await watched(list);
    const busy = () => new EngineError({ code: -32010, message: "busy", data: { kind: "busy" } });
    list.failures.push(busy(), busy(), busy(), busy(), busy(), busy());
    await list.engine.jobUpdate({ id: "j1", name: "n00009.iso" });
    await settle();
    for (let wait = RETRY_FIRST_MS; wait < RETRY_LAST_MS; wait *= 2) {
      await settle(wait);
    }
    list.failures.splice(0);

    window.setQuery(listQuery(null, { view: ALL, filters: {}, query: "n0", sort: BY_NAME }));
    await settle(0);
    const before = list.calls.length;
    await list.engine.jobUpdate({ id: "j2", name: "n00008.iso" });
    await settle();

    expect(list.calls.slice(before).some((call) => call.ids?.includes("j2"))).toBe(true);
    expect(names(window)).toEqual(["n00003.iso", "n00004.iso", "n00005.iso", "n00008.iso", "n00009.iso"]);
    expect(scheduler.pending).toBe(0);
  });

  it("leaves a job that comes to match under a live sort to its page when it sorts past the rows read", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle } = await watched(list);
    const byName = listQuery(null, { view: ALL, filters: {}, query: "", sort: BY_NAME });
    window.setQuery(listQuery(byName, { view: ALL, filters: {}, query: "", sort: { key: "speed", direction: "descending" } }));

    await list.engine.jobAdd({ inputs: [{ input: "https://example.com/zzz.iso" }, { input: "https://example.com/a-first.iso" }] });
    await settle();

    expect(names(window).slice(0, 2)).toEqual(["a-first.iso", "n00001.iso"]);
    expect(names(window)).not.toContain("zzz.iso");
    expect(window.total).toBe(3_002);
  });

  it("keeps a selected job that sorts past the rows read unmarked where it was, until its page brings it to its place", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    window.pin(new Set(["j5"]));

    await list.engine.jobUpdate({ id: "j5", name: "zzz.iso" });
    await settle();
    expect(window.ids().indexOf("j5")).toBe(4);
    expect(window.rows.isOutside("j5")).toBe(false);

    window.reach(2_999);
    await drain();
    expect(window.ids().indexOf("j5")).toBe(2_999);
    expect(window.ids()).toHaveLength(3_000);
    expect(window.rows.isOutside("j5")).toBe(false);
  });

  it("checks a job again when progress makes its size known under a size filter, whether its row is held or not", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, events, settle } = await watched(list);
    window.setQuery(listQuery(null, { view: ALL, filters: { minSize: 1 }, query: "", sort: BY_NAME }));
    await settle(0);
    const before = list.calls.length;
    const progress = { method: "job.progress", params: { jobs: [{ id: "j2900", completedBytes: 1, totalBytes: 10, bytesPerSecond: 1, connections: 1 }] } };

    events.receive(progress);
    await settle();
    expect(list.calls.slice(before).filter((call) => call.ids?.includes("j2900"))).toHaveLength(1);
    events.receive(progress);
    await settle();
    expect(list.calls.slice(before).filter((call) => call.ids?.includes("j2900"))).toHaveLength(1);
  });

  it("checks a held row again when progress makes its size known under the Size sort", async () => {
    const list = new GatedList(jobs(30).map((each) => (each.id === "j5" ? each : { ...each, totalBytes: 1_000 })));
    const { window, events, settle } = await watched(list, { sort: { key: "size", direction: "ascending" } });
    expect(window.ids()[0]).toBe("j5");
    expect(window.row("j5")?.job.totalBytes).toBeUndefined();
    const before = list.calls.length;

    events.receive({ method: "job.progress", params: { jobs: [{ id: "j5", completedBytes: 1, totalBytes: 10, bytesPerSecond: 1, connections: 1 }] } });
    await settle();

    expect(window.row("j5")?.job.totalBytes).toBe(10);
    expect(list.calls.slice(before).filter((call) => call.ids?.includes("j5"))).toHaveLength(1);
  });

  it("keeps the first row in view on screen when a job above it is removed, and moves nothing for one below", async () => {
    const list = new GatedList(jobs(100));
    const { window, anchors, settle, drain } = await watched(list);
    window.show(40, 60);
    await drain();
    const top = window.ids()[40];

    await list.engine.jobRemove({ ids: ["j3"] });
    await list.engine.jobRemove({ ids: ["j90"] });
    await settle();

    expect(anchors).toEqual([39]);
    expect(window.ids()[39]).toBe(top);
  });
});
