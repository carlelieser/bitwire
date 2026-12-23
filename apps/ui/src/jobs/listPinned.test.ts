// Selected jobs a new filter no longer matches stay on screen, marked, at
// the top, and are read by id alone; those it still matches come with their
// pages (FEATURES §5 "Sorting and order").

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { watched } from "../testing/watchedList";
import { listQuery } from "./listQuery";
import { ListWindow } from "./listWindow";

/** `count` jobs, j1 the oldest; even ones are 10 bytes, odd ones 1,000. */
function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { createdAt: index + 1, totalBytes: index % 2 === 0 ? 1_000 : 10 }));
}

const big = (before: ReturnType<typeof listQuery> | null) => listQuery(before, { view: ALL, filters: { minSize: 100 }, query: "", sort: null });

async function selectedThenFiltered(count: number, selected: string[]) {
  const list = new GatedList(jobs(count));
  const scheduler = new ManualScheduler();
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined });
  const all = listQuery(null, { view: ALL, filters: {}, query: "", sort: null });
  window.setQuery(all);
  window.show(0, 20);
  await drained(list, scheduler);
  window.pin(new Set(selected));
  window.setQuery(big(all));
  await drained(list, scheduler);
  return { list, window, drain: () => drained(list, scheduler) };
}

describe("selected jobs a new filter hides", () => {
  it("stay at the top, marked and not counted, read by id alone, while those still matching come with their pages", async () => {
    const { list, window, drain } = await selectedThenFiltered(3_000, ["j2", "j2998", "j1"]);

    expect(window.ids().slice(0, 2).sort()).toEqual(["j2", "j2998"]);
    expect(window.rows.isOutside("j2")).toBe(true);
    expect(window.rows.isOutside("j2998")).toBe(true);
    expect(window.rows.isOutside("j1")).toBe(false);
    expect(window.total).toBe(1_500);
    expect(window.ids()).not.toContain("j1");
    /** Once under the filter, then those it does not match with no filter, to tell a gone job from one that no longer matches. */
    const named = list.calls.filter((call) => call.ids?.includes("j2") && call.fields === "ids");
    expect(named.map((call) => [call.minSize !== undefined, call.ids?.sort()])).toEqual([
      [true, ["j1", "j2", "j2998"]],
      [false, ["j2", "j2998"]],
    ]);
    expect(window.row("j2")?.job.totalBytes).toBe(10);

    window.reach(1_501);
    await drain();
    expect(window.ids().filter((id) => id === "j1")).toHaveLength(1);
    expect(window.ids()).toHaveLength(1_502);
  });

  it("counts the marked rows in the rows the list has, so the end of the list is past them", async () => {
    const small = Array.from({ length: 1_500 }, (_, at) => `j${2 * at + 2}`);
    const { window, drain } = await selectedThenFiltered(3_000, small);

    expect(window.total).toBe(1_500);
    expect(window.extent).toBe(3_000);
    window.reach(window.extent - 1);
    await drain();

    expect(window.isComplete).toBe(true);
    expect(window.ids()).toHaveLength(window.extent);
    expect(window.ids().at(-1)).toBe("j1");
  });

  it("checks a marked row again when progress makes its size known under a size filter", async () => {
    const list = new GatedList(jobs(30).map((each) => (each.id === "j3" ? { ...each, totalBytes: undefined } : each)));
    const { window, events, settle } = await watched(list, { sort: null });
    window.pin(new Set(["j3"]));
    window.setQuery(big(listQuery(null, { view: ALL, filters: {}, query: "", sort: null })));
    await settle(0);
    expect(window.rows.isOutside("j3")).toBe(true);
    const before = list.calls.length;

    events.receive({ method: "job.progress", params: { jobs: [{ id: "j3", completedBytes: 1, totalBytes: 5_000, bytesPerSecond: 1, connections: 1 }] } });
    await settle();

    expect(list.calls.slice(before).filter((call) => call.ids?.includes("j3"))).toHaveLength(1);
  });
});
