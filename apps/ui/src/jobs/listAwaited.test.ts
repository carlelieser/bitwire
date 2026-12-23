// A selected job that sorts past the rows read waits for the page that
// brings it (FEATURES §5 "Reading the list"); when the last row read moved
// too, the first id of the next page says whether one comes at all.

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { GatedList } from "../testing/gatedList";
import { BY_NAME, expectEngineOrder, watched } from "../testing/watchedList";
import { ALL } from "../sidebar/views";
import { listQuery } from "./listQuery";

const name = (index: number) => `n${String(index).padStart(5, "0")}.iso`;

function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { name: name(index + 1), createdAt: index + 1 }));
}

describe("a selected job moved past the rows read with the last of them", () => {
  it("stays in the list when it is let go, as no page is to bring it", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    const last = window.ids().at(-1) as string;
    /** Past the row before the last, which ends the rows read once the last moves, and before where the next page begins. */
    const between = name(Number(last.slice(1)) - 1).replace(".iso", "z.iso");
    window.pin(new Set(["j5"]));
    await list.engine.jobUpdate({ id: last, name: "zz-moved.iso" });
    await list.engine.jobUpdate({ id: "j5", name: between });
    await settle();
    expect(window.ids().at(-1), "it goes after the rows read, where the engine has it").toBe("j5");

    window.pin(new Set());
    await drain();

    expect(window.ids()).toContain("j5");
    await expectEngineOrder(list, window, drain);
  });

  it("stays in the list when it is let go after it came back among the rows read", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    window.pin(new Set(["j5"]));
    await list.engine.jobUpdate({ id: "j5", name: "zz-past.iso" });
    await settle();
    expect(window.ids().indexOf("j5"), "it waits where it was for its page").toBe(4);
    await list.engine.jobUpdate({ id: "j5", name: name(10).replace(".iso", "a.iso") });
    await settle();
    expect(window.ids().indexOf("j5"), "it goes after j10, where the engine has it").toBe(window.ids().indexOf("j10") + 1);

    window.pin(new Set());
    await drain();

    expect(window.ids()).toContain("j5");
    await expectEngineOrder(list, window, drain);
  });

  it("leaves for its page when it is let go while it waits for it, as the page brings it", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    window.pin(new Set(["j5"]));
    await list.engine.jobUpdate({ id: "j5", name: "zz-past.iso" });
    await settle();
    expect(window.ids().indexOf("j5"), "it waits where it was for its page").toBe(4);

    window.pin(new Set());

    expect(window.ids(), "it leaves at once, as no row waits out of place").not.toContain("j5");
    await expectEngineOrder(list, window, drain);
  });

  it("keeps the place a live sort gave it when its page comes", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    window.pin(new Set(["j5"]));
    await list.engine.jobUpdate({ id: "j5", name: "zz-past.iso" });
    await settle();
    const byName = listQuery(null, { view: ALL, filters: {}, query: "", sort: BY_NAME });
    window.setQuery(listQuery(byName, { view: ALL, filters: {}, query: "", sort: { key: "speed", direction: "descending" } }));
    await drain();
    const at = window.ids().indexOf("j5");

    window.reach(Number.MAX_SAFE_INTEGER);
    await drain();

    expect(window.ids().indexOf("j5"), "no row moves under a live sort").toBe(at);
  });

  it("leaves a job that sorts past the rows read for its page, though a waiting one sorts after it", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    window.pin(new Set(["j5"]));
    await list.engine.jobUpdate({ id: "j5", name: "zz-past.iso" });
    await settle();
    const read = window.ids().length;
    expect(window.ids().indexOf("j5"), "it waits where it was for its page").toBe(4);

    await list.engine.jobUpdate({ id: "j2500", name: name(read + 100).replace(".iso", "a.iso") });
    await settle();

    expect(window.ids(), "its page brings it").not.toContain("j2500");
    await expectEngineOrder(list, window, drain);
  });

  it("keeps the place a live sort gave it when its page comes", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list);
    window.pin(new Set(["j5"]));
    await list.engine.jobUpdate({ id: "j5", name: "zz-past.iso" });
    await settle();
    const byName = listQuery(null, { view: ALL, filters: {}, query: "", sort: BY_NAME });
    window.setQuery(listQuery(byName, { view: ALL, filters: {}, query: "", sort: { key: "speed", direction: "descending" } }));
    await drain();
    const at = window.ids().indexOf("j5");

    window.reach(Number.MAX_SAFE_INTEGER);
    await drain();

    expect(window.ids().indexOf("j5"), "no row moves under a live sort").toBe(at);
  });
});
