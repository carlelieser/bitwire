// An action given while a new query is yet to say which selected jobs it no
// longer matches waits for it; when that answer is not to come, the action
// is let go and never runs (FEATURES §5 "Sorting and order"): the read is
// refused or fails, a new query begins, the engine goes away, or the person
// presses a key or clicks in the list. The list is no longer busy, and it
// says so once.

import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL } from "../sidebar/views";
import { drained, GatedList } from "../testing/gatedList";
import { ManualScheduler } from "../testing/manualScheduler";
import { listQuery, type ListQuery } from "./listQuery";
import { ListWindow } from "./listWindow";

const refusal = () => new EngineError({ code: -32602, message: "refused", data: { kind: "invalid_params", field: "sort" } });
const busy = () => new EngineError({ code: -32010, message: "busy", data: { kind: "busy" } });

function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { createdAt: index + 1, totalBytes: index % 2 === 0 ? 1_000 : 10 }));
}

const query = (before: ListQuery | null, minSize?: number) => listQuery(before, { view: ALL, filters: minSize === undefined ? {} : { minSize }, query: "", sort: null });

/** A list of 300 jobs with j1 and j2 selected, then a filter that leaves j2 out, its reads held until `answer`. */
async function waiting() {
  const list = new GatedList(jobs(300));
  const scheduler = new ManualScheduler();
  let letGo = 0;
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor: () => undefined, onLetGo: () => (letGo += 1) });
  const all = query(null);
  window.setQuery(all);
  window.show(0, 20);
  await drained(list, scheduler);
  window.pin(new Set(["j1", "j2"]));
  list.isShut = true;
  const filtered = query(all, 100);
  window.setQuery(filtered);
  const ran: string[] = [];
  window.whenPlaced(() => ran.push("action"));
  const answer = async () => ((list.isShut = false), list.answer(), await drained(list, scheduler), scheduler.advance(120_000), await drained(list, scheduler));
  return { list, window, ran, filtered, letGoCount: () => letGo, answer, drain: () => drained(list, scheduler) };
}

describe("an action that waits for a new query to place the selected jobs", () => {
  it("runs once they are placed", async () => {
    const { window, ran, letGoCount, answer } = await waiting();
    expect([window.isPlacing, window.isHolding]).toEqual([true, true]);

    await answer();

    expect([ran, window.isPlacing, window.isHolding, letGoCount()]).toEqual([["action"], false, false, 0]);
  });

  it("is let go when the first page is refused, and never runs after", async () => {
    const { list, window, ran, filtered, letGoCount, answer } = await waiting();
    list.failures.push(refusal());
    await answer();
    expect([window.phase, window.isPlacing, window.isHolding, letGoCount()]).toEqual(["refused", false, false, 1]);

    window.setQuery(query(filtered, 500));
    await answer();

    expect([ran, letGoCount()]).toEqual([[], 1]);
  });

  it("is let go when the first page fails, though a later try reads it", async () => {
    const { list, window, ran, letGoCount, answer } = await waiting();
    list.failures.push(busy());
    await answer();

    expect([window.phase, ran, window.isPlacing, letGoCount()]).toEqual(["ready", [], false, 1]);
    expect(window.rows.isOutside("j2"), "the retry still places the selected jobs").toBe(true);
  });

  it("is let go when the read of the selected jobs fails", async () => {
    const { list, window, ran, letGoCount, answer, drain } = await waiting();
    list.answer();
    await drain();
    /** Of the reads now waiting, those of rows go first; the read of the selected jobs by id is left. */
    const isCheck = (at: number) => list.calls[list.calls.length - list.held + at]?.ids !== undefined;
    for (let at = list.held - 1; at >= 0; at -= 1) {
      if (!isCheck(at)) {
        list.answerAt(at);
      }
    }
    await drain();
    expect([list.held, isCheck(0)], "the read of the selected jobs waits").toEqual([1, true]);
    list.failures.push(busy());
    await answer();

    expect([ran, window.isPlacing, window.isHolding, letGoCount()]).toEqual([[], false, false, 1]);
  });

  it("is let go when a new query begins, and does not run once that one places them", async () => {
    const { window, ran, filtered, letGoCount, answer } = await waiting();
    window.setQuery(query(filtered, 500));
    expect([window.isHolding, letGoCount()]).toEqual([false, 1]);

    await answer();

    expect([ran, window.isPlacing]).toEqual([[], false]);
  });

  it("is let go when the engine goes away", async () => {
    const { window, ran, letGoCount, answer } = await waiting();
    window.pause();
    await answer();

    expect([ran, window.isPlacing, window.isHolding, letGoCount()]).toEqual([[], false, false, 1]);
  });

  it("is let go by a key or a click in the list", async () => {
    const { window, ran, letGoCount, answer } = await waiting();
    window.letGo();
    window.letGo();
    await answer();

    expect([ran, window.isHolding, letGoCount()]).toEqual([[], false, 1]);
  });

  it("runs at once on a query that lists nothing, as nothing is to place the selected jobs", async () => {
    const { list, window, ran, drain } = await waiting();
    const nothing = listQuery(null, { view: { kind: "queue", id: "q1" }, filters: { queue: "q2" }, query: "", sort: null });
    window.setQuery(nothing);
    window.whenPlaced(() => ran.push("second"));
    list.isShut = false;
    await drain();

    expect([ran, window.isPlacing, window.isHolding]).toEqual([["second"], false, false]);
  });
});
