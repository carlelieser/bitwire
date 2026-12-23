// The job list over many jobs: what it holds and how many reads and steps of
// work each step costs grow with the pages of ids, never with the list for
// each row. Run at two sizes with the page size made small, each count is
// exact, and a count that doubles with the jobs is linear in them; so at
// 100,000 jobs and FEATURES' sizes it is what the same rule gives. No count
// here is a time.

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { EVENT_PAUSE_MS, ListEvents } from "./listEvents";
import { listQuery } from "./listQuery";
import type { ListSizes } from "./listSizes";
import { ListWindow } from "./listWindow";
import type { Sort } from "./tableOrder";

const SIZES: ListSizes = { firstRows: 20, page: 100, lookahead: 40, margin: 10, maxRows: 400, anchorSearch: 1_000 };
const SCREEN = 30;

function many(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { name: `n${String(index).padStart(6, "0")}.iso`, createdAt: index + 1, totalBytes: (index * 7919) % 100_003 }));
}

const queryFor = (sort: Sort | null) => listQuery(null, { view: ALL, filters: {}, query: "", sort });

function scaled(count: number) {
  const list = new GatedList(many(count));
  const scheduler = new ManualScheduler();
  const work = { steps: 0 };
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined, meter: { count: (steps) => (work.steps += steps) }, sizes: SIZES });
  const events = new ListEvents({ api: list.api, scheduler, window, onRows: () => undefined, onAnchor: () => undefined });
  list.engine.bus.listen((notification) => events.receive(notification));
  /** Calls `step` makes, and the work it does on the order, in ids visited. */
  const cost = async (step: () => void | Promise<void>) => {
    const [calls, steps] = [list.calls.length, work.steps];
    await step();
    await drained(list, scheduler);
    return { calls: list.calls.length - calls, steps: work.steps - steps };
  };
  return { list, window, scheduler, cost };
}

/** What a visit of the whole list costs at `count` jobs: opening, scrolling to the end, a new sort, reading every id for select-all, and one job's event. */
async function visit(count: number) {
  const { list, window, scheduler, cost } = scaled(count);
  const open = await cost(() => (window.setQuery(queryFor(null)), window.show(0, SCREEN)));
  const toEnd = await cost(async () => {
    for (let top = 0; top <= count - SCREEN; top += SIZES.page / 2) {
      window.show(top, top + SCREEN);
      await drained(list, scheduler);
    }
    window.show(count - SCREEN, count - 1);
  });
  const isLastRead = window.row(window.ids()[count - 1] ?? "")?.job.id === "j1";
  const heldAtEnd = window.rows.size;
  const sorted = await cost(() => (window.setQuery(queryFor({ key: "size", direction: "descending" })), window.show(0, SCREEN)));
  const selectAll = await cost(() => window.reach(count - 1));
  /** Every job selected: the selection holds ids, and scrolling through them still lets rows go far from view. */
  window.pin(new Set(window.ids()));
  const scrollSelected = await cost(async () => {
    for (let top = 0; top <= count - SCREEN; top += SIZES.page) {
      window.show(top, top + SCREEN);
      await drained(list, scheduler);
    }
  });
  const heldSelected = window.rows.size;
  window.pin(new Set());
  const event = await cost(async () => {
    await list.engine.jobUpdate({ id: `j${count / 2}`, name: "renamed.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
  });
  return { open, toEnd, isLastRead, heldAtEnd, sorted, selectAll, scrollSelected, heldSelected, isComplete: window.ids().length === count, held: window.rows.size, event };
}

/** Pages of ids in the whole order: the first read's, then one for each page after it. */
const idPages = (count: number) => 1 + Math.ceil((count - SIZES.firstRows) / SIZES.page);

describe("the job list over many jobs", () => {
  it.each([2_000, 4_000])("visits %i jobs in reads and work linear in the pages of ids, holding bounded rows", async (count) => {
    const cost = await visit(count);

    expect(cost.open.calls, "opening reads the first page and the rows in view").toBe(3);
    /** Every page of ids once, and the rows of each half page the scroll moves by. */
    expect(cost.toEnd.calls).toBe(idPages(count) - 1 + (2 * count) / SIZES.page - 1);
    expect(cost.toEnd.steps).toBe({ 2_000: 5_826, 4_000: 11_812 }[count]);
    expect([cost.isLastRead, cost.heldAtEnd <= SIZES.maxRows]).toEqual([true, true]);
    expect(cost.sorted.calls, "a new sort reads its first page and the rows in view").toBe(3);
    expect(cost.selectAll.calls, "select-all reads once every page of ids the sort's first read and lookahead did not").toBe(idPages(count) - 2);
    expect([cost.isComplete, cost.held <= SIZES.maxRows]).toEqual([true, true]);
    expect(cost.scrollSelected.calls, "scrolling every selected job reads the rows of each page it lands on but the first").toBe(count / SIZES.page - 1);
    expect(cost.heldSelected <= SIZES.maxRows, "selected rows far from view are let go too").toBe(true);
    expect(cost.event.calls, "one job's event: a check that places it among samples, its exact place, and the count").toBe(3);
  });

  it("does work on the order that doubles with the jobs, not with the jobs for each row", async () => {
    const [small, large] = [await visit(2_000), await visit(4_000)];

    expect(large.toEnd.steps - 2 * small.toEnd.steps).toBe(160);
  });

  it.each([2_000, 4_000])("takes a tenth of %i jobs removed in work in step with the list", async (count) => {
    const { list, window, scheduler, cost } = scaled(count);
    window.setQuery(queryFor(null));
    window.reach(count - 1);
    await drained(list, scheduler);
    const gone = window.ids().slice(0, count / 10);

    const work = await cost(async () => {
      for (let start = 0; start < gone.length; start += SIZES.page) {
        await list.engine.jobRemove({ ids: gone.slice(start, start + SIZES.page) });
      }
      scheduler.advance(EVENT_PAUSE_MS);
    });

    expect([window.ids().length, window.total]).toEqual([count - gone.length, count - gone.length]);
    /** Each removal's run is let go of in one sweep of the order a page of removals ends with, three passes over it in all. */
    expect(work.steps).toBe(3 * count);
  });
});
