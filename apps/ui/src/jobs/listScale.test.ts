// The job list over 100,000 jobs: what it holds and how many reads each step
// costs stay bounded by the rows on screen and the pages of ids, never by
// the length of the list.

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { EVENT_PAUSE_MS, ListEvents } from "./listEvents";
import { listQuery } from "./listQuery";
import { PAGE } from "./listRead";
import { MAX_ROWS } from "./listRows";
import { ListWindow } from "./listWindow";
import type { Sort } from "./tableOrder";

const JOBS = 100_000;
/** The id pages that hold the whole order, and one more for the first read's short page. */
const ID_PAGES = JOBS / PAGE + 1;
const SCREEN = 30;

function many(): JobView[] {
  return Array.from({ length: JOBS }, (_, index) => job(`j${index + 1}`, { name: `n${String(index).padStart(6, "0")}.iso`, createdAt: index + 1, totalBytes: (index * 7919) % 100_003 }));
}

const queryFor = (sort: Sort | null) => listQuery(null, { view: ALL, filters: {}, query: "", sort });

function scaled() {
  const list = new GatedList(many());
  const scheduler = new ManualScheduler();
  const work = { steps: 0 };
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined, meter: { count: (steps) => (work.steps += steps) } });
  const events = new ListEvents({ api: list.api, scheduler, window, onRows: () => undefined, onAnchor: () => undefined });
  list.engine.bus.listen((notification) => events.receive(notification));
  /** Calls made by `step`. */
  const cost = async (step: () => void | Promise<void>) => {
    const before = list.calls.length;
    await step();
    await drained(list, scheduler);
    return list.calls.length - before;
  };
  /** Work `step` did on the order, in ids visited. */
  const steps = async (step: () => void | Promise<void>) => {
    const before = work.steps;
    await cost(step);
    return work.steps - before;
  };
  return { list, window, scheduler, cost, steps };
}

/** The tests assert counts of work, not time; building and reading 100,000 jobs takes some seconds of it on a loaded machine. */
const SLOW = { timeout: 60_000 };

describe("the job list over 100,000 jobs", SLOW, () => {
  it("opens, scrolls to the end, sorts, selects all and scrolls, and takes one job's event in bounded reads, holding bounded rows", async () => {
    const { list, window, scheduler, cost, steps } = scaled();

    const open = await cost(() => (window.setQuery(queryFor(null)), window.show(0, SCREEN)));
    expect(open).toBeLessThanOrEqual(2);
    expect(window.total).toBe(JOBS);

    let toEnd = 0;
    const toEndWork = await steps(async () => {
      toEnd = await cost(async () => {
        for (let top = 0; top <= JOBS - SCREEN; top += PAGE / 2) {
          window.show(top, top + SCREEN);
          await drained(list, scheduler);
        }
        window.show(JOBS - SCREEN, JOBS - 1);
      });
    });
    expect(toEnd).toBeLessThanOrEqual(ID_PAGES + (2 * JOBS) / PAGE + 2);
    /** Each id pushed once, and each step of the scroll looks over the rows held and those it keeps. */
    expect(toEndWork).toBeLessThanOrEqual(JOBS + ((2 * JOBS) / PAGE) * 2 * MAX_ROWS);
    expect(window.row(window.ids()[JOBS - 1] ?? "")?.job.id).toBe("j1");
    expect(window.rows.size).toBeLessThanOrEqual(MAX_ROWS);

    const sorted = await cost(() => (window.setQuery(queryFor({ key: "size", direction: "descending" })), window.show(0, SCREEN)));
    expect(sorted).toBeLessThanOrEqual(2);

    const selectAll = await cost(async () => {
      for (let pages = 0; pages <= ID_PAGES && !window.isComplete; pages += 1) {
        window.reach(JOBS - 1);
        await drained(list, scheduler);
      }
    });
    expect(selectAll).toBeLessThanOrEqual(ID_PAGES);
    expect(window.ids()).toHaveLength(JOBS);
    expect(window.rows.size).toBeLessThanOrEqual(MAX_ROWS);

    /** Every job selected: the selection holds ids, and scrolling through them still lets rows go far from view. */
    window.pin(new Set(window.ids()));
    const scrollSelected = await cost(async () => {
      for (let top = 0; top <= JOBS - SCREEN; top += PAGE) {
        window.show(top, top + SCREEN);
        await drained(list, scheduler);
      }
    });
    expect(scrollSelected).toBeLessThanOrEqual(2 * (JOBS / PAGE) + 2);
    expect(window.rows.size).toBeLessThanOrEqual(MAX_ROWS);
    window.pin(new Set());

    const event = await cost(async () => {
      await list.engine.jobUpdate({ id: "j50000", name: "renamed.iso" });
      scheduler.advance(EVENT_PAUSE_MS);
    });
    expect(event).toBeLessThanOrEqual(4);
  });

  it("takes 10,000 removals in work in step with the list, not with the list for each removal", async () => {
    const { list, window, scheduler, steps } = scaled();
    window.setQuery(queryFor(null));
    window.reach(JOBS - 1);
    await drained(list, scheduler);
    const gone = window.ids().slice(0, 10_000);

    const work = await steps(async () => {
      for (let start = 0; start < gone.length; start += PAGE) {
        await list.engine.jobRemove({ ids: gone.slice(start, start + PAGE) });
      }
      scheduler.advance(EVENT_PAUSE_MS);
    });

    expect(window.ids()).toHaveLength(JOBS - gone.length);
    expect(window.total).toBe(JOBS - gone.length);
    expect(work).toBeLessThanOrEqual(gone.length + 3 * JOBS);
  });
});
