// A read from the top of the same list, as lost events or a refused cursor
// bring, made before a new list's first page has come: the rows shown are
// an older list's, and they still go when that page comes (FEATURES §5
// "Reading the list"), not once the view's rows are read.

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { listQuery, type QueryInput } from "./listQuery";
import { ListWindow } from "./listWindow";

/** 300 jobs, every other one paused. */
const JOBS: JobView[] = Array.from({ length: 300 }, (_, index) => job(`j${index + 1}`, { createdAt: index + 1, name: `${index % 2 === 0 ? "alpha" : "beta"}-${index}.iso`, state: index % 2 === 0 ? "paused" : "queued" }));

const input = (change: Partial<QueryInput>): QueryInput => ({ view: ALL, filters: {}, query: "", sort: null, ...change });

/** The list read through row 20, then the gate shut, so each read waits until answered. */
async function shown() {
  const list = new GatedList(JOBS);
  const scheduler = new ManualScheduler();
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined });
  const drain = () => drained(list, scheduler);
  window.setQuery(listQuery(null, input({})));
  window.show(0, 20);
  await drain();
  list.isShut = true;
  return { list, window, drain };
}

const isPaused = (id: string) => JOBS.find((each) => each.id === id)?.state === "paused";

describe("a read again before a new list's first page", () => {
  it("drops the older list's rows when the new list's first page comes", async () => {
    const { list, window, drain } = await shown();

    window.setQuery(listQuery(null, input({ filters: { states: ["paused"] } })));
    window.rebuild();
    list.answer();
    await drain();

    expect(window.ids().length).toBeGreaterThan(0);
    expect(window.ids().filter((id) => !isPaused(id))).toEqual([]);
  });

  it("shows a new search's first page when it comes, though nothing showed to keep", async () => {
    const { list, window, drain } = await shown();

    window.setQuery(listQuery(null, input({ query: "alpha" })));
    window.rebuild();
    list.answer();
    await drain();

    expect(window.ids().length).toBeGreaterThan(0);
    expect(window.ids().filter((id) => !isPaused(id))).toEqual([]);
  });
});
