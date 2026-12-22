// While the engine is away the list reads nothing: no scroll, event, or
// retry reaches it; on its return the list is read again around the view.

import { describe, expect, it } from "vitest";

import { RETRY_LAST_MS } from "../detail/retry";
import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { EVENT_MAX_WAIT_MS, EVENT_PAUSE_MS, ListEvents } from "./listEvents";
import { listQuery } from "./listQuery";
import { ListWindow } from "./listWindow";

function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { createdAt: index + 1 }));
}

const busy = () => new EngineError({ code: -32010, message: "busy", data: { kind: "busy" } });

async function watched(list: GatedList) {
  const scheduler = new ManualScheduler();
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined });
  const events = new ListEvents({ api: list.api, scheduler, window, onRows: () => undefined, onAnchor: () => undefined });
  list.engine.bus.listen((notification) => events.receive(notification));
  window.setQuery(listQuery(null, { view: ALL, filters: {}, query: "", sort: null }));
  window.show(0, 20);
  await drained(list, scheduler);
  const away = () => (window.pause(), events.pause());
  const back = () => (window.resume(), events.resume());
  return { window, scheduler, away, back, drain: () => drained(list, scheduler) };
}

describe("the list while the engine is away", () => {
  it("reads nothing for a scroll, an event, or a retry that falls due, and reads around the view on its return", async () => {
    const list = new GatedList(jobs(5_000));
    const { window, scheduler, away, back, drain } = await watched(list);
    list.failures.push(busy());
    window.show(1_500, 1_520);
    await drain();
    const before = list.calls.length;

    away();
    window.show(3_000, 3_020);
    await list.engine.jobUpdate({ id: "j4990", name: "renamed.iso" });
    scheduler.advance(RETRY_LAST_MS + EVENT_MAX_WAIT_MS);
    await drain();
    expect(list.calls.slice(before)).toEqual([]);

    back();
    await drain();
    scheduler.advance(EVENT_MAX_WAIT_MS);
    await drain();
    const after = list.calls.slice(before);
    expect(after.some((call) => call.ids?.includes("j4990"))).toBe(true);
    expect(window.row(window.ids()[3_000] ?? "")).toBeDefined();
    expect(window.row("j4990")?.job.name).toBe("renamed.iso");
  });

  it("gives up a check under way when the engine goes away, reading nothing more for it", async () => {
    const list = new GatedList(jobs(5_000));
    const { window, scheduler, away, drain } = await watched(list);
    list.isShut = true;
    await list.engine.jobUpdate({ id: "j10", name: "renamed.iso" });
    scheduler.advance(EVENT_PAUSE_MS);
    await drain();
    expect(list.held).toBe(1);
    const before = list.calls.length;

    away();
    list.isShut = false;
    list.answer();
    await drain();
    scheduler.advance(RETRY_LAST_MS);
    await drain();

    expect(list.calls.slice(before)).toEqual([]);
    expect(window.lastFailure).toBeNull();
  });
});
