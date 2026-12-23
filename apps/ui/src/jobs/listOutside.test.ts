// The row of a selected job the list no longer matches, kept on screen,
// marked: it is read by id alone, as the list's query no longer finds it,
// and once (FEATURES §5 "Sorting and order").

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { QUEUE_DEFAULT } from "../preview/queues";
import { job } from "../sidebar/fixtures";
import { GatedList } from "../testing/gatedList";
import { expectEngineOrder, watched } from "../testing/watchedList";
import { ALL } from "../sidebar/views";
import { listQuery } from "./listQuery";

function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { name: `n${String(index + 1).padStart(5, "0")}.iso`, createdAt: index + 1, state: "active", queue: QUEUE_DEFAULT }));
}

describe("the row of a selected job the list no longer matches", () => {
  it("is read once, by id alone, when it comes into view", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list, { view: { kind: "state", state: "downloading" } });
    window.reach(Number.MAX_SAFE_INTEGER);
    await drain();
    window.pin(new Set(window.ids()));
    await list.engine.jobPause({ ids: ["j2000"] });
    await settle();
    expect([window.rows.isOutside("j2000"), window.row("j2000")]).toEqual([true, undefined]);

    const before = list.calls.length;
    list.isShut = true;
    window.show(1_990, 2_010);
    for (let turn = 0; turn < 3; turn += 1) {
      await drain();
      list.answer();
    }
    await drain();

    expect(list.calls.slice(before).filter((call) => call.ids?.includes("j2000"))).toEqual([{ sort: { by: "name", direction: "ascending" }, ids: ["j2000"], limit: 1 }]);
    expect(window.row("j2000")?.job.state).toBe("paused");
  });

  it("leaves the list, read once, when its job is gone unheard", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list, { view: { kind: "state", state: "downloading" } });
    window.reach(Number.MAX_SAFE_INTEGER);
    await drain();
    window.pin(new Set(window.ids()));
    await list.engine.jobPause({ ids: ["j2000"] });
    await settle();
    const emit = list.engine.bus.emit;
    list.engine.bus.emit = () => undefined;
    await list.engine.jobRemove({ ids: ["j2000"] });
    list.engine.bus.emit = emit;

    const before = list.calls.length;
    list.isShut = true;
    window.show(1_990, 2_010);
    for (let turn = 0; turn < 3; turn += 1) {
      await drain();
      list.answer();
    }
    await drain();

    expect(list.calls.slice(before).filter((call) => call.ids?.includes("j2000"))).toHaveLength(1);
    expect([window.ids().includes("j2000"), window.rows.takeGone().has("j2000")]).toEqual([false, true]);
  });

  it("stays marked, at the top, when lost events read the list again", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list, { view: { kind: "state", state: "downloading" }, first: 150, last: 170 });
    window.pin(new Set(["j100"]));
    await list.engine.jobPause({ ids: ["j100"] });
    await settle();
    expect([window.rows.isOutside("j100"), window.ids().indexOf("j100")]).toEqual([true, 99]);

    list.engine.bus.emit("events.resync", {});
    await drain();

    expect([window.rows.isOutside("j100"), window.ids().indexOf("j100")]).toEqual([true, 0]);
  });

  it("joins the list again, for the page that brings it, when lost events hid that its job came to match again", async () => {
    const list = new GatedList(jobs(3_000).map((one) => ({ ...one, state: "paused" as const })));
    const { window, settle, drain, hearing } = await watched(list, { view: { kind: "state", state: "paused" }, first: 150, last: 170 });
    window.reach(Number.MAX_SAFE_INTEGER);
    await drain();
    window.pin(new Set(["j2000"]));
    await list.engine.jobResume({ ids: ["j2000"] });
    await settle();
    expect(window.rows.isOutside("j2000")).toBe(true);
    hearing.isDeaf = true;
    await list.engine.jobPause({ ids: ["j2000"] });
    hearing.isDeaf = false;

    list.engine.bus.emit("events.resync", {});
    await drain();
    await settle();
    expect(window.rows.isOutside("j2000"), "the read from the top did not reach it, so it was marked until checked").toBe(false);
    window.reach(Number.MAX_SAFE_INTEGER);

    await expectEngineOrder(list, window, drain);
  });

  it("is no longer marked under a new list that matches it", async () => {
    const list = new GatedList(jobs(300));
    const { window, settle, drain } = await watched(list, { view: { kind: "state", state: "downloading" } });
    window.pin(new Set(["j10"]));
    await list.engine.jobPause({ ids: ["j10"] });
    await settle();
    expect(window.rows.isOutside("j10")).toBe(true);

    window.setQuery(listQuery(null, { view: ALL, filters: {}, query: "", sort: null }));
    await drain();

    /** Newest first, j10 is past the first page: it shows where the page of ids after it puts it, unmarked. */
    expect([window.rows.isOutside("j10"), window.ids().indexOf("j10")]).toEqual([false, 290]);
  });
});
