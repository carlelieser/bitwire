// The list window's event checks against reads and events that land while
// a check waits for its answers: the gate holds every call until the test
// lets it through, so the order the answers come in is the test's.

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { expectEngineOrder, watched } from "../testing/watchedList";
import { GatedList } from "../testing/gatedList";
import { EVENT_PAUSE_MS } from "./listEvents";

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
});
