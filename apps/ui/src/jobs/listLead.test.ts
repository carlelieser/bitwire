// The first page read again after lost events leads the order: a job it
// moves, or that a check moved before, no longer stands where its page put
// it, so a later read again around the view never begins after it
// (FEATURES §5 "Reading the list").

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { BY_NAME, expectEngineOrder } from "../testing/watchedList";
import { EVENT_PAUSE_MS, ListEvents } from "./listEvents";
import { listQuery } from "./listQuery";
import { ListWindow } from "./listWindow";

const name = (index: number) => `n${String(index).padStart(5, "0")}.iso`;

function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { name: name(index + 1), createdAt: index + 1 }));
}

/** By name, scrolled to row 2,150, in the fourth page of ids; j1100 ends the second page, so the third began after it. */
async function opened() {
  const list = new GatedList(jobs(3_500));
  const scheduler = new ManualScheduler();
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined });
  const events = new ListEvents({ api: list.api, scheduler, window, onRows: () => undefined, onAnchor: () => undefined });
  const hearing = { isDeaf: false };
  list.engine.bus.listen((notification) => (hearing.isDeaf ? undefined : events.receive(notification)));
  window.setQuery(listQuery(null, { view: ALL, filters: {}, query: "", sort: BY_NAME }));
  window.show(2_150, 2_170);
  const drain = () => drained(list, scheduler);
  await drain();
  const settle = async () => (scheduler.advance(EVENT_PAUSE_MS), await drain());
  const resync = async () => (list.engine.bus.emit("events.resync", {}), await drain(), await settle());
  return { list, window, hearing, drain, settle, resync };
}

describe("the list window read again twice after lost events", () => {
  it("keeps every job when the first page read again holds the job a page began after, moved there by a check", async () => {
    const { list, window, drain, settle, resync } = await opened();
    await list.engine.jobUpdate({ id: "j1100", name: "n00050x.iso" });
    await settle();
    expect(window.ids().indexOf("j1100")).toBe(50);

    await resync();
    window.show(200, 220);
    await drain();
    await resync();

    await expectEngineOrder(list, window, drain);
  });

  it("keeps every job when the first page read again moves the job a page began after, changed unseen", async () => {
    const { list, window, hearing, drain, resync } = await opened();
    hearing.isDeaf = true;
    await list.engine.jobUpdate({ id: "j1100", name: "n00050x.iso" });
    hearing.isDeaf = false;

    await resync();
    expect(window.ids().indexOf("j1100")).toBe(50);
    window.show(200, 220);
    await drain();
    await resync();

    await expectEngineOrder(list, window, drain);
  });
});
