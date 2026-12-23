// The list window read again around the view (`reload`) after a live sort
// ordered the rows it holds: no page of ids may be read again from a place
// the live sort moved, so the order keeps every job once, as many as the
// count (FEATURES §5 "Reading the list").

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { listQuery } from "./listQuery";
import { ListWindow } from "./listWindow";
import type { Sort } from "./tableOrder";

/** j1 the oldest; progress spread so a sort by it moves nearly every row held. */
function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { createdAt: index + 1, state: "active", completedBytes: (index * 7_919) % 1_000, totalBytes: 1_000 }));
}

const input = (sort: Sort | null) => ({ view: ALL, filters: {}, query: "", sort });

/** 5,000 jobs scrolled to row 2,110, so the rows held span row 2,099, which the view's page of ids began after. */
async function scrolled() {
  const list = new GatedList(jobs(5_000));
  const scheduler = new ManualScheduler();
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined });
  const drain = () => drained(list, scheduler);
  const stored = listQuery(null, input(null));
  window.setQuery(stored);
  window.show(2_110, 2_130);
  await drain();
  const byProgress = () => window.setQuery(listQuery(stored, input({ key: "progress", direction: "descending" })));
  return { list, window, drain, byProgress };
}

async function expectEvery(window: ListWindow, drain: () => Promise<void>): Promise<void> {
  window.reach(Number.MAX_SAFE_INTEGER);
  await drain();
  const ids = window.ids();
  expect(window.total).toBe(5_000);
  expect(ids).toHaveLength(5_000);
  expect(new Set(ids).size).toBe(5_000);
  expect(window.isComplete).toBe(true);
}

describe("the list window read again under a live sort", () => {
  it("keeps every job when the view's rows held a page's first id before the live sort moved them", async () => {
    const { window, drain, byProgress } = await scrolled();
    byProgress();

    window.reload();
    await drain();

    await expectEvery(window, drain);
  });

  it("reads the rows the live sort brings into view, the view not moving", async () => {
    const { window, drain, byProgress } = await scrolled();
    byProgress();
    await drain();

    expect(window.ids().slice(2_110, 2_131).filter((id) => window.row(id) === undefined)).toEqual([]);
  });

  it("keeps every job when a live sort moves the id a read again began after, before that read answers", async () => {
    const { list, window, drain, byProgress } = await scrolled();
    list.isShut = true;
    window.reload();
    await drain();

    byProgress();
    list.isShut = false;
    list.answer();
    await drain();

    await expectEvery(window, drain);
  });
});
