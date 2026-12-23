import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { RETRY_FIRST_MS } from "../detail/retry";
import { listQuery } from "./listQuery";
import { FIRST_ROWS, PAGE } from "./listRead";
import { LIST_SIZES } from "./listSizes";
import { ListWindow } from "./listWindow";
import type { Sort } from "./tableOrder";

/** `count` jobs, j1 the oldest, so the default order lists the highest number first. */
function jobs(count: number, change: (index: number) => Partial<JobView> = () => ({})): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { createdAt: index + 1, ...change(index) }));
}

const query = (input: { query?: string; sort?: Sort | null } = {}) => listQuery(null, { view: ALL, filters: {}, query: input.query ?? "", sort: input.sort ?? null });

function opened(list: GatedList) {
  const scheduler = new ManualScheduler();
  const anchors: number[] = [];
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: (index) => anchors.push(index) });
  return { window, scheduler, anchors, drain: () => drained(list, scheduler) };
}

/** Every id the fake engine lists in its default order, read past the window. */
async function engineOrder(list: GatedList): Promise<string[]> {
  const ids: string[] = [];
  for (let cursor: string | undefined, isFirst = true; isFirst || cursor !== undefined; isFirst = false) {
    const page = await list.engine.jobList({ sort: { by: "added", direction: "descending" }, fields: "ids", limit: PAGE, ...(cursor === undefined ? {} : { cursor }) });
    ids.push(...(page.ids ?? []));
    cursor = page.nextCursor ?? undefined;
  }
  return ids;
}

const refusal = (field?: "cursor" | "query") => new EngineError({ code: -32602, message: "no", data: { kind: "invalid_params", ...(field === undefined ? {} : { field }) } });
const busy = () => new EngineError({ code: -32010, message: "busy", data: { kind: "busy" } });

describe("the list window", () => {
  it("opens with one read of the first rows and the count, then reads ids ahead a page at a time", async () => {
    const list = new GatedList(jobs(2_500));
    const { window, drain } = opened(list);

    window.setQuery(query());
    window.show(0, 20);
    await drain();

    expect(list.calls[0]).toEqual({ sort: { by: "added", direction: "descending" }, limit: FIRST_ROWS });
    expect(list.calls.slice(1).every((call) => call.fields === "ids" && call.limit === PAGE && call.cursor !== undefined)).toBe(true);
    expect(list.calls).toHaveLength(2);
    expect(window.total).toBe(2_500);
    expect(window.ids().slice(0, 3)).toEqual(["j2500", "j2499", "j2498"]);
    expect(window.row("j2500")?.job.name).toBe("j2500.iso");
  });

  it("reads the rows scrolled into view by their ids, under the list's query, and holds a bounded number", async () => {
    const list = new GatedList(jobs(30_000));
    const { window, drain } = opened(list);
    window.setQuery(query());
    await drain();

    for (let last = 200; last < 30_000; last += 900) {
      window.show(last - 20, last);
      await drain();
    }

    const reads = list.calls.filter((call) => call.ids !== undefined);
    expect(reads.length).toBeGreaterThan(0);
    expect(reads.every((call) => call.sort?.by === "added" && (call.ids?.length ?? 0) <= PAGE)).toBe(true);
    expect(window.row(window.ids()[29_000 - 10] ?? "")).toBeDefined();
    expect(window.rows.size).toBeLessThanOrEqual(LIST_SIZES.maxRows);
  });

  it("never applies an answer to an earlier query, whichever order the answers come in", async () => {
    const list = new GatedList(jobs(5, (index) => ({ name: index < 2 ? `alpha-${index}.iso` : `beta-${index}.iso` })));
    const { window, drain } = opened(list);
    list.isShut = true;

    window.setQuery(query({ query: "alpha" }));
    window.setQuery(query({ query: "beta" }));
    list.answerLast();
    await drain();
    list.answer();
    await drain();

    expect(window.ids().map((id) => window.row(id)?.job.name)).toEqual(["beta-4.iso", "beta-3.iso", "beta-2.iso"]);
    expect(window.total).toBe(3);
  });

  it("orders the rows it holds by a live value once, with no read, and the rows read later in the order before", async () => {
    const list = new GatedList(jobs(3, (index) => ({ state: "active", completedBytes: [50, 10, 90][index], totalBytes: 100 })));
    const { window, drain } = opened(list);
    const before = query();
    window.setQuery(before);
    await drain();
    const reads = list.calls.length;

    window.setQuery(listQuery(before, { view: ALL, filters: {}, query: "", sort: { key: "progress", direction: "descending" } }));

    expect(window.ids()).toEqual(["j3", "j1", "j2"]);
    expect(list.calls).toHaveLength(reads);
  });

  it("reads the stored order again from the top when a live sort gives way to it, keeping the rows shown until the answer", async () => {
    const list = new GatedList(jobs(3, (index) => ({ name: `n${index}.iso`, state: "active", completedBytes: [50, 10, 90][index], totalBytes: 100 })));
    const { window, drain } = opened(list);
    const input = (sort: Sort | null) => ({ view: ALL, filters: {}, query: "", sort });
    const byName = listQuery(null, input({ key: "name", direction: "ascending" }));
    window.setQuery(byName);
    await drain();
    const byProgress = listQuery(byName, input({ key: "progress", direction: "descending" }));
    window.setQuery(byProgress);
    expect(window.ids()).toEqual(["j3", "j1", "j2"]);
    list.isShut = true;

    window.setQuery(listQuery(byProgress, input({ key: "name", direction: "ascending" })));
    expect(window.ids()).toEqual(["j3", "j1", "j2"]);
    list.answer();
    await drain();
    expect(window.ids()).toEqual(["j1", "j2", "j3"]);

    window.setQuery(listQuery(null, input({ key: "progress", direction: "ascending" })));
    window.setQuery(listQuery(null, input(null)));
    list.answer();
    await drain();
    expect(window.ids()).toEqual(["j3", "j2", "j1"]);
  });

  it("stops and says so when the engine refuses the list, and tries a failure again after a delay that grows", async () => {
    const list = new GatedList(jobs(3));
    const { window, scheduler, drain } = opened(list);
    list.failures.push(refusal());

    window.setQuery(query({ sort: { key: "name", direction: "ascending" } }));
    await drain();
    expect([window.phase, scheduler.pending]).toEqual(["refused", 0]);

    list.failures.push(busy(), busy());
    window.setQuery(query());
    await drain();
    expect(window.phase).toBe("failed");
    scheduler.advance(RETRY_FIRST_MS);
    await drain();
    expect(window.phase).toBe("failed");
    scheduler.advance(RETRY_FIRST_MS);
    await drain();
    expect(window.phase).toBe("failed");
    scheduler.advance(RETRY_FIRST_MS);
    await drain();

    expect(window.phase).toBe("ready");
    expect(window.total).toBe(3);
  });

  it("reads from the top again when the engine no longer takes its cursor, and goes back to the row it was on", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, anchors, drain } = opened(list);
    window.setQuery(query());
    window.show(0, 10);
    await drain();
    window.show(500, 510);
    await drain();
    const top = window.ids()[500];

    list.failures.push(refusal("cursor"));
    window.reach(2_000);
    await drain();

    expect(list.calls.filter((call) => call.cursor === undefined && call.ids === undefined)).toHaveLength(2);
    expect(anchors).toEqual([500]);
    expect(window.ids()[500]).toBe(top);
    expect(window.lastFailure).toBeNull();
  });

  it("reads again around the view after lost events, not every page before it, with the top read afresh", async () => {
    const list = new GatedList(jobs(30_000));
    const { window, anchors, drain } = opened(list);
    window.setQuery(query());
    window.reach(29_999);
    window.show(29_970, 29_999);
    await drain();
    const top = window.ids()[29_970];
    const before = list.calls.length;
    await list.engine.jobAdd({ inputs: [{ input: "https://example.com/lost-event.iso" }] });

    window.reload();
    await drain();

    const reads = list.calls.slice(before).filter((call) => call.ids === undefined);
    expect(reads.filter((call) => call.cursor === undefined)).toHaveLength(1);
    expect(reads.filter((call) => call.cursor !== undefined)).toHaveLength(1);
    expect(window.total).toBe(30_001);
    expect(window.ids()).toHaveLength(30_001);
    expect(window.row(window.ids()[0] ?? "")?.job.name).toBe("lost-event.iso");
    expect(window.ids().indexOf(top ?? "")).toBe(29_971);
    expect(anchors.at(-1)).toBe(29_971);
    expect(window.row(window.ids()[30_000] ?? "")?.job.id).toBe("j1");
  });

  it("reads the view's page of ids again after lost events, though more of the order is read below it", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, drain } = opened(list);
    window.setQuery(query());
    window.show(1_500, 1_520);
    await drain();
    await list.engine.jobAdd({ inputs: [1, 2, 3, 4, 5].map((at) => ({ input: `https://example.com/new-${at}.iso` })) });

    window.reload();
    await drain();

    expect(window.ids()).toEqual((await engineOrder(list)).slice(0, 2_105));
    expect(window.total).toBe(3_005);
  });

  it("reads again from where the view's page began, though rows came above it since that page was read", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, drain } = opened(list);
    window.setQuery(query());
    window.show(1_500, 1_520);
    await drain();
    await list.engine.jobAdd({ inputs: [1, 2, 3, 4, 5].map((at) => ({ input: `https://example.com/new-${at}.iso` })) });
    window.reload();
    await drain();

    window.reload();
    await drain();
    window.reach(window.total ?? 0);
    await drain();

    expect(window.ids()).toEqual(await engineOrder(list));
    expect(window.total).toBe(3_005);
    expect(window.ids().at(-1)).toBe("j1");
  });

  it("reads the order through an index a key goes to, though no row there is in view", async () => {
    const list = new GatedList(jobs(5_000));
    const { window, drain } = opened(list);
    window.setQuery(query());
    window.show(0, 10);
    await drain();

    window.reach(4_999);
    await drain();

    expect(window.ids()).toHaveLength(5_000);
    expect(window.isComplete).toBe(true);
    expect(window.ids()[4_999]).toBe("j1");
  });

  it("opens a list built again at the job it was on", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, anchors, drain } = opened(list);

    window.openAt(query(), "j1500");
    await drain();

    expect(anchors).toEqual([1_500]);
  });

  it("keeps the rows of selected jobs when it reads from the top again", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, drain } = opened(list);
    window.setQuery(query());
    window.show(0, 10);
    await drain();
    window.pin(new Set(["j3000"]));
    list.isShut = true;

    window.setQuery(query({ query: "j2" }));

    expect(window.ids()).toEqual([]);
    expect(window.row("j3000")).toBeDefined();
  });

  it("lists nothing and reads nothing for a queue filter in another queue's view", () => {
    const list = new GatedList(jobs(3));
    const { window } = opened(list);

    window.setQuery(listQuery(null, { view: { kind: "queue", id: "q1" }, filters: { queue: "q2" }, query: "", sort: null }));

    expect([window.total, window.ids(), list.calls]).toEqual([0, [], []]);
  });
});
