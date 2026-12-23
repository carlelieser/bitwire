// A failed check of the jobs events touched waits 1 s, then 2 s, doubling up
// to 30 s, before it is tried again, and events during the failing check or
// the wait join it without bringing it forward (FEATURES §5 "Reading the
// list"). The gate holds each check until the test has sent its events.

import { describe, expect, it } from "vitest";

import { RETRY_FIRST_MS } from "../detail/retry";
import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { GatedList } from "../testing/gatedList";
import { watched } from "../testing/watchedList";
import { EVENT_PAUSE_MS } from "./listEvents";
import { listQuery } from "./listQuery";

const busy = () => new EngineError({ code: -32010, message: "busy", data: { kind: "busy" } });

function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { name: `n${String(index + 1).padStart(5, "0")}.iso`, createdAt: index + 1 }));
}

/** How many checks have started: each names the jobs it checks. */
const checks = (list: GatedList) => list.calls.filter((call) => call.ids !== undefined).length;

/** Events come every `STEP_MS`, without end, while every read fails. */
const STEP_MS = 100;

describe("the list window's failed checks", () => {
  it("waits out the first delay though an event came while the check was failing", async () => {
    const list = new GatedList(jobs(5));
    const { scheduler, drain } = await watched(list);
    list.isShut = true;
    list.failures.push(busy());
    await list.engine.jobUpdate({ id: "j1", name: "n00009.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();
    expect(checks(list)).toBe(1);

    await list.engine.jobUpdate({ id: "j2", name: "n00008.iso" });
    list.answer();
    await drain();
    list.isShut = false;
    scheduler.advance(RETRY_FIRST_MS - 1);
    await drain();
    expect(checks(list)).toBe(1);
    scheduler.advance(1);
    await drain();

    expect(checks(list)).toBe(2);
    expect(list.calls.filter((call) => call.ids !== undefined).at(-1)?.ids?.slice(0, 2).sort()).toEqual(["j1", "j2"]);
  });

  it("starts the checks of a failing engine 1 s, 2 s, 4 s, doubling to 30 s apart under steady events", async () => {
    const list = new GatedList(jobs(5));
    const { scheduler, drain } = await watched(list);
    list.isShut = true;
    list.failures.push(...Array.from({ length: 50 }, busy));
    const starts: number[] = [];
    await list.engine.jobUpdate({ id: "j1", name: "n00000a.iso" });

    for (let now = STEP_MS, beat = 0; now <= 95_000; now += STEP_MS, beat += 1) {
      const before = checks(list);
      scheduler.advance(STEP_MS);
      await drain();
      if (checks(list) > before) {
        starts.push(now);
      }
      await list.engine.jobUpdate({ id: `j${(beat % 5) + 1}`, name: `n${String(beat).padStart(5, "0")}b.iso` });
      list.answer();
      await drain();
    }

    const gaps = starts.slice(1).map((start, at) => start - (starts[at] as number));
    expect(starts[0]).toBe(1_000);
    expect(gaps).toEqual([1_000, 2_000, 4_000, 8_000, 16_000, 30_000, 30_000]);
  });

  it("waits the first delay again after a failed check once the list is read again from the top", async () => {
    const list = new GatedList(jobs(5));
    const { window, scheduler, drain } = await watched(list);
    const failing = async (ms: number) => (list.failures.push(busy()), scheduler.advance(ms), await drain());
    await list.engine.jobUpdate({ id: "j1", name: "n00009.iso" });
    await failing(EVENT_PAUSE_MS);
    await failing(RETRY_FIRST_MS);
    expect(checks(list)).toBe(2);

    window.setQuery(listQuery(null, { view: ALL, filters: {}, query: "", sort: { key: "name", direction: "descending" } }));
    await drain();
    await list.engine.jobUpdate({ id: "j2", name: "n00008.iso" });
    await failing(EVENT_PAUSE_MS);
    expect(checks(list)).toBe(3);
    scheduler.advance(RETRY_FIRST_MS - 1);
    await drain();
    expect(checks(list)).toBe(3);
    scheduler.advance(1);
    await drain();

    expect(checks(list)).toBe(4);
  });
});
