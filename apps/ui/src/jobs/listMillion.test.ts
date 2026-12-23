// The job list's order at 1,000,000 jobs: reading it to the end and
// scrolling there costs one call a page and work in step with the ids read,
// and holds each id once and at most the most rows held (FEATURES §5 "Reading
// the list").

import { describe, expect, it } from "vitest";

import { ALL } from "../sidebar/views";
import { drained } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { SyntheticList } from "../testing/syntheticList";
import { listQuery } from "./listQuery";
import { PAGE } from "./listRead";
import { LIST_SIZES } from "./listSizes";
import { ListWindow } from "./listWindow";

const JOBS = 1_000_000;
const SCREEN = 30;

describe("the job list's order at 1,000,000 jobs", () => {
  it("reads to the end a page of ids a call, in work bounded by the ids read, holding each id once and bounded rows", async () => {
    const list = new SyntheticList(JOBS);
    const scheduler = new ManualScheduler();
    let steps = 0;
    const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined, meter: { count: (more) => (steps += more) } });
    const drain = () => drained(list, scheduler);
    window.setQuery(listQuery(null, { view: ALL, filters: {}, query: "", sort: null }));
    window.show(0, SCREEN);
    await drain();

    window.reach(JOBS - 1);
    await drain();
    window.show(JOBS - SCREEN, JOBS - 1);
    await drain();

    const pages = list.calls.filter((call) => call.ids === undefined);
    expect(pages.length).toBe(JOBS / PAGE + 1);
    expect(window.isComplete).toBe(true);
    expect(window.ids()).toHaveLength(JOBS);
    expect(new Set(window.ids()).size).toBe(JOBS);
    expect(window.ids()[JOBS - 1]).toBe(list.idAt(JOBS - 1));
    expect(window.row(list.idAt(JOBS - 1))).toBeDefined();
    expect(window.rows.size).toBeLessThanOrEqual(LIST_SIZES.maxRows);
    expect(steps).toBeLessThanOrEqual(2 * JOBS);
  });
});
