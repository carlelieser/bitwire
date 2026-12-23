// The rows of an action on the selection: those the list holds at hand, the
// rest read by id, 1,000 a read; a failed read refuses the action.

import { afterEach, describe, expect, it } from "vitest";

import { toasts } from "../components";
import type { JobListParams, JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { GatedList } from "../testing/gatedList";
import { settleReads } from "../testing/user";
import { readRow } from "./rowUpdates";
import { createWithRows } from "./selectedRows";
import type { Row } from "./tableOrder";

function jobs(count: number): JobView[] {
  return Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { createdAt: index + 1 }));
}

/** Each read answers, and the next starts, until no more are asked. */
async function answered(list: GatedList) {
  for (let before = -1; before !== list.calls.length; ) {
    before = list.calls.length;
    await settleReads();
  }
}

afterEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

describe("the rows of an action on the selection", () => {
  it("takes the rows the list holds and reads the rest by id, 1,000 a read, in the selection's order", async () => {
    const list = new GatedList(jobs(3_000));
    const held = new Map(jobs(3_000).slice(0, 500).map((each) => [each.id, readRow(each, undefined)]));
    const ran: Row[][] = [];
    const ids = jobs(3_000).map((each) => each.id).reverse();

    createWithRows(list.api, (id) => held.get(id))(ids, (rows) => ran.push(rows));
    await answered(list);

    expect(ran.map((rows) => rows.map((row) => row.job.id))).toEqual([ids]);
    const named = list.calls.map((call: JobListParams) => call.ids?.length);
    expect(named).toEqual([1_000, 1_000, 500]);
    expect(list.calls.flatMap((call) => call.ids ?? [])).not.toContain("j1");
  });

  it("acts on every row held when it was given, though the list lets them go while the rest are read", async () => {
    const list = new GatedList(jobs(3_000));
    const held = new Map(jobs(3_000).slice(0, 500).map((each) => [each.id, readRow(each, undefined)]));
    const ran: Row[][] = [];
    const ids = jobs(3_000).map((each) => each.id);
    list.isShut = true;

    createWithRows(list.api, (id) => held.get(id))(ids, (rows) => ran.push(rows));
    held.clear();
    list.isShut = false;
    list.answer();
    await answered(list);

    expect(ran.map((rows) => rows.length)).toEqual([3_000]);
    expect(list.calls.flatMap((call) => call.ids ?? [])).not.toContain("j1");
  });

  it("refuses the action, saying why, when a read fails", async () => {
    const list = new GatedList(jobs(3_000));
    list.failures.push(new Error("the engine is busy"));
    const ran: Row[][] = [];

    createWithRows(list.api, () => undefined)(["j1", "j2"], (rows) => ran.push(rows));
    await answered(list);

    expect(ran).toEqual([]);
    expect(toasts.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't read the selected downloads: the engine is busy"]);
  });

  it("is reading while rows are read, so the grid is busy, and no longer once they come or fail", async () => {
    const list = new GatedList(jobs(3_000));
    const withRows = createWithRows(list.api, () => undefined);
    list.isShut = true;

    withRows(["j1", "j2"], () => undefined);
    expect(withRows.isReading()).toBe(true);
    list.isShut = false;
    list.answer();
    await answered(list);
    expect(withRows.isReading()).toBe(false);

    list.failures.push(new Error("gone"));
    withRows(["j3"], () => undefined);
    expect(withRows.isReading()).toBe(true);
    await answered(list);
    expect(withRows.isReading()).toBe(false);
  });
});
