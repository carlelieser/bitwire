// The list window's event checks against reads and events that land while
// a check waits for its answers: the gate holds every call until the test
// lets it through, so the order the answers come in is the test's.

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { BY_NAME, expectEngineOrder, watched } from "../testing/watchedList";
import { GatedList } from "../testing/gatedList";
import { EVENT_PAUSE_MS } from "./listEvents";
import { listQuery } from "./listQuery";

const name = (index: number) => `n${String(index).padStart(5, "0")}.iso`;

function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { name: name(index + 1), createdAt: index + 1 }));
}

describe("the list window's checks against what lands meanwhile", () => {
  it("keeps a page of ids that answers while a check waits", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, scheduler, drain } = await watched(list);
    list.isShut = true;
    await list.engine.jobUpdate({ id: "j5", name: "n00500x.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();
    const checking = list.held;

    window.show(1_150, 1_170);
    await drain();
    list.answerLast();
    await drain();
    list.answer(checking);
    await drain();

    await expectEngineOrder(list, window, drain);
  });

  it("applies both of two bursts of events whose checks would overlap, whichever answers first", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, scheduler, drain } = await watched(list);
    list.isShut = true;
    await list.engine.jobUpdate({ id: "j5", name: "n00300x.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();
    await list.engine.jobUpdate({ id: "j7", name: "n00002x.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();

    while (list.held > 0) {
      list.answerLast();
      await drain();
    }

    await expectEngineOrder(list, window, drain);
    expect(window.ids().indexOf("j7")).toBe(2);
  });

  it("does not put back or count twice a job removed while a check waits", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, scheduler, drain } = await watched(list);
    list.isShut = true;
    await list.engine.jobUpdate({ id: "j5", name: "n00009x.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();

    await list.engine.jobRemove({ ids: ["j10"] });
    list.answer();
    await drain();
    list.answer();
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();

    expect(window.ids()).not.toContain("j10");
    await expectEngineOrder(list, window, drain);
  });

  it("checks nothing while a new read keeps the rows from before, and checks what events touched against its first page", async () => {
    const list = new GatedList(jobs(10).map((each, at) => (at % 3 === 1 ? { ...each, state: "paused" } : each)));
    const { window, scheduler, drain } = await watched(list, { filters: { states: ["paused"] } });
    expect(window.ids()).toEqual(["j2", "j5", "j8"]);
    list.isShut = true;
    window.setQuery(listQuery(null, { view: ALL, filters: {}, query: "", sort: BY_NAME }));
    await drain();

    await list.engine.jobUpdate({ id: "j8", name: "n00003x.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();
    list.answerLast();
    await drain();
    list.isShut = false;
    list.answer();
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();

    expect(window.ids()).toEqual(["j1", "j2", "j3", "j8", "j4", "j5", "j6", "j7", "j9", "j10"]);
    await expectEngineOrder(list, window, drain);
  });

  it("drops a check's places when a live sort orders the rows while it waits", async () => {
    const list = new GatedList(jobs(30).map((each, at) => ({ ...each, totalBytes: 100, completedBytes: at })));
    const { window, scheduler, drain } = await watched(list);
    list.isShut = true;
    await list.engine.jobUpdate({ id: "j2", name: "n00010x.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();

    const byName = [...window.ids()];
    const stored = listQuery(null, { view: ALL, filters: {}, query: "", sort: BY_NAME });
    window.setQuery(listQuery(stored, { view: ALL, filters: {}, query: "", sort: { key: "progress", direction: "descending" } }));
    const shown = [...window.ids()];
    list.isShut = false;
    list.answer();
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();

    expect(shown).not.toEqual(byName);
    expect(window.ids()).toEqual(shown);
  });

  it("does not put back a touched job removed after its check found its place", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, scheduler, drain } = await watched(list, { first: 2_400, last: 2_420 });
    list.isShut = true;
    await list.engine.jobUpdate({ id: "j2000", name: "n02500x.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();
    while (list.calls.at(-1)?.ids !== undefined) {
      list.answer(1);
      await drain();
    }

    await list.engine.jobRemove({ ids: ["j2000"] });
    list.isShut = false;
    list.answer();
    await drain();

    expect(window.ids()).not.toContain("j2000");
    expect(window.total).toBe(2_999);
    await expectEngineOrder(list, window, drain);
  });

  it("places a touched job again when the job it was to follow is removed after its check found the place", async () => {
    const list = new GatedList(jobs(30));
    const { window, scheduler, drain } = await watched(list);
    list.isShut = true;
    await list.engine.jobUpdate({ id: "j5", name: "n00009x.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();
    list.answer(1);
    await drain();

    await list.engine.jobRemove({ ids: ["j9"] });
    list.isShut = false;
    list.answer();
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();

    expect(window.ids().slice(0, 9)).toEqual(["j1", "j2", "j3", "j4", "j6", "j7", "j8", "j5", "j10"]);
    await expectEngineOrder(list, window, drain);
  });
});
