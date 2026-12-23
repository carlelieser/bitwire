// A check of jobs at the very end of the order read, where the next page of
// ids begins after the last of them: they may sort before that page or in
// it, so they stay until a page brings them, and none is lost (FEATURES §5
// "Reading the list").

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { QUEUE_DEFAULT } from "../preview/queues";
import { job } from "../sidebar/fixtures";
import { GatedList } from "../testing/gatedList";
import { expectEngineOrder, watched } from "../testing/watchedList";

const name = (index: number) => `n${String(index).padStart(5, "0")}.iso`;

function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { name: name(index + 1), createdAt: index + 1, state: "active", queue: QUEUE_DEFAULT }));
}

describe("the list window checking the jobs that end the order read", () => {
  it("keeps the last job read when an event touches it, though no page after it brings it", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    expect(window.ids()).toHaveLength(1_100);

    await list.engine.jobPause({ ids: ["j1099", "j1100"] });
    await settle();

    expect(window.ids().slice(-2)).toEqual(["j1099", "j1100"]);
    await expectEngineOrder(list, window, drain);
  });

  it("places a job by the rows whose places still hold, though an event moved one of them while the check waited", async () => {
    const list = new GatedList(jobs(900));
    const { window, settle, drain } = await watched(list);
    window.reach(Number.MAX_SAFE_INTEGER);
    await drain();
    list.isShut = true;

    await list.engine.jobUpdate({ id: "j50", name: "n00500x.iso" });
    await settle();
    expect(list.held).toBe(1);
    await list.engine.jobUpdate({ id: "j601", name: "n00500w.iso" });
    list.isShut = false;
    list.answer();
    await settle();

    expect(window.ids().slice(498, 502)).toEqual(["j500", "j601", "j50", "j501"]);
    await expectEngineOrder(list, window, drain);
  });

  it("puts a job last that sorts after every row read but before where the next page begins, the last one read being gone", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    await list.engine.jobRemove({ ids: ["j1100"] });
    await settle();

    await list.engine.jobUpdate({ id: "j50", name: "n01099x.iso" });
    await settle();

    expect(window.ids().at(-1)).toBe("j50");
    await expectEngineOrder(list, window, drain);
  });
});
