// The list window read again from the top after lost events, once checks,
// removals, or changes it never heard of have moved the order under the
// pages it read: the order must be the engine's, every job once, as many as
// the count.

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { GatedList } from "../testing/gatedList";
import { expectEngineOrder, watched } from "../testing/watchedList";

const name = (index: number) => `n${String(index).padStart(5, "0")}.iso`;

/** j1 the oldest and the first by name, so the default order lists j3000 first and a sort by name j1. */
function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { name: name(index + 1), createdAt: index + 1 }));
}

/** Scrolled to row 1,500 of 3,000: the first page, then pages of ids that began after rows 99 and 1,099. */
const MIDDLE = { first: 1_500, last: 1_520 };

describe("the list window read again after lost events", () => {
  it("keeps every job when jobs added since were placed above the view's page", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list, { sort: null, ...MIDDLE });
    await list.engine.jobAdd({ inputs: [1, 2, 3, 4, 5].map((at) => ({ input: `https://example.com/new-${at}.iso` })) });
    await settle();
    expect([...window.ids().slice(0, 5)].sort()).toEqual(["j3001", "j3002", "j3003", "j3004", "j3005"]);

    list.engine.bus.emit("events.resync", {});
    await drain();

    await expectEngineOrder(list, window, drain);
    expect(window.total).toBe(3_005);
    expect(window.ids().at(-1)).toBe("j1");
  });

  it("keeps every job when a rename moved one up across where the view's page began", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list, MIDDLE);
    await list.engine.jobUpdate({ id: "j1700", name: "n00050x.iso" });
    await settle();
    expect(window.ids().indexOf("j1700")).toBe(50);

    list.engine.bus.emit("events.resync", {});
    await drain();

    await expectEngineOrder(list, window, drain);
    expect(window.ids().at(-1)).toBe("j3000");
  });

  it("keeps every job when a check moved the job the view's page began after", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list, MIDDLE);
    await list.engine.jobUpdate({ id: "j1100", name: "n00050x.iso" });
    await settle();
    expect(window.ids().indexOf("j1100")).toBe(50);

    list.engine.bus.emit("events.resync", {});
    await drain();

    await expectEngineOrder(list, window, drain);
  });

  // The reviewer's reproductions (ghost.ts, between.ts, rename.ts): a job
  // changed while events are lost, with the view deep past the first page.
  it.each([
    ["removed in the first page", 50],
    ["removed between the first page and the view", 600],
  ])("lets go of a job %s while events were lost", async (_, at) => {
    const list = new GatedList(jobs(3_000));
    const { window, drain, hearing } = await watched(list, MIDDLE);
    const gone = window.ids()[at] as string;
    hearing.isDeaf = true;
    await list.engine.jobRemove({ ids: [gone] });
    hearing.isDeaf = false;

    list.engine.bus.emit("events.resync", {});
    await drain();

    expect(window.ids().indexOf(gone)).toBe(-1);
    expect(window.total).toBe(2_999);
    await expectEngineOrder(list, window, drain);
  });

  it("moves a job renamed to the end while events were lost", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, drain, hearing } = await watched(list, MIDDLE);
    const renamed = window.ids()[50] as string;
    hearing.isDeaf = true;
    await list.engine.jobUpdate({ id: renamed, name: "z-renamed.iso" });
    hearing.isDeaf = false;

    list.engine.bus.emit("events.resync", {});
    await drain();

    expect(window.ids().slice(0, 1_521).indexOf(renamed)).toBe(-1);
    await expectEngineOrder(list, window, drain);
    expect(window.ids().at(-1)).toBe(renamed);
  });

  it("reads from the top when the job its page began after goes while the page is read again", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list, MIDDLE);
    list.isShut = true;
    list.engine.bus.emit("events.resync", {});
    await drain();

    await list.engine.jobRemove({ ids: ["j1100"] });
    list.answer();
    await settle();

    await expectEngineOrder(list, window, drain);
    expect(window.total).toBe(2_999);
  });

  it("checks a job touched before lost events once the list is read again, though its row stays as read", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list, MIDDLE);

    await list.engine.jobUpdate({ id: "j500", name: "n01050x.iso" });
    list.engine.bus.emit("events.resync", {});
    await drain();
    await settle();

    expect(window.ids().indexOf("j500")).toBe(1_049);
    await expectEngineOrder(list, window, drain);
  });

  it("checks again the jobs of a check that lost events cut short", async () => {
    const list = new GatedList(jobs(3_000));
    const { window, settle, drain } = await watched(list, MIDDLE);
    list.isShut = true;
    await list.engine.jobUpdate({ id: "j500", name: "n01050x.iso" });
    await settle();
    expect(list.held).toBe(1);

    list.engine.bus.emit("events.resync", {});
    list.isShut = false;
    list.answer();
    await drain();
    await settle();

    expect(window.ids().indexOf("j500")).toBe(1_049);
    await expectEngineOrder(list, window, drain);
  });

  it("reads again only through the view and its lookahead when too many jobs changed to check, though the whole order was read", async () => {
    const list = new GatedList(jobs(20_000));
    const { window, settle, drain } = await watched(list, MIDDLE);
    window.reach(19_999);
    await drain();
    expect(window.isComplete).toBe(true);
    const inView = window.ids()[MIDDLE.first] ?? "";
    const before = list.calls.length;

    await list.engine.jobUpdate({ id: inView, name: "zzzzz.iso" });
    for (let at = 1; at <= 500; at += 1) {
      await list.engine.jobUpdate({ id: `j${at}`, name: `${name(at)}.renamed` });
    }
    await settle();

    const pages = list.calls.slice(before).filter((call) => call.cursor !== undefined);
    expect(pages).toHaveLength(2);
    await expectEngineOrder(list, window, drain);
  });

  it("shows no speed for a job read again that stopped downloading while events were lost", async () => {
    const list = new GatedList(jobs(30).map((each) => (each.id === "j1" ? { ...each, state: "active", totalBytes: 100_000_000, completedBytes: 0 } : each)));
    const { window, drain, hearing } = await watched(list);
    list.engine.tick(1_800_000_001);
    await drain();
    expect(window.row("j1")?.speed).toBeGreaterThan(0);

    hearing.isDeaf = true;
    await list.engine.jobPause({ ids: ["j1"] });
    hearing.isDeaf = false;
    list.engine.bus.emit("events.resync", {});
    await drain();

    expect([window.row("j1")?.job.state, window.row("j1")?.speed, window.row("j1")?.connections]).toEqual(["paused", 0, 0]);
  });
});
