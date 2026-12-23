// A list window over the gated fake engine, its events fed to ListEvents as
// the engine sends them, and the engine's own order to hold it against, for
// tests of the window under events.

import { expect } from "vitest";

import type { JobListParams } from "../engine/rpc.gen";
import { EVENT_PAUSE_MS, ListEvents } from "../jobs/listEvents";
import { listQuery, type QueryInput } from "../jobs/listQuery";
import { PAGE } from "../jobs/listRead";
import { ListWindow } from "../jobs/listWindow";
import { ALL } from "../sidebar/views";
import { drained, type GatedList } from "./gatedList";
import { ManualScheduler } from "./manualScheduler";

export const BY_NAME: QueryInput["sort"] = { key: "name", direction: "ascending" };

/** The view, filters, search, and sort to open with, and the rows in view; by name, the first 21 rows, by default. */
export type WatchInput = Partial<QueryInput> & { first?: number; last?: number };

export async function watched(list: GatedList, input: WatchInput = {}) {
  const scheduler = new ManualScheduler();
  const anchors: number[] = [];
  const onAnchor = (index: number) => anchors.push(index);
  const window = new ListWindow({ api: list.api, scheduler, onChange: () => undefined, onAnchor });
  const events = new ListEvents({ api: list.api, scheduler, window, onRows: () => undefined, onAnchor });
  /** While `isDeaf`, the window hears no events, as when they are lost. */
  const hearing = { isDeaf: false };
  list.engine.bus.listen((notification) => (hearing.isDeaf ? undefined : events.receive(notification)));
  const query = { view: input.view ?? ALL, filters: input.filters ?? {}, query: input.query ?? "", sort: input.sort === undefined ? BY_NAME : input.sort };
  window.setQuery(listQuery(null, query));
  window.show(input.first ?? 0, input.last ?? 20);
  const drain = () => drained(list, scheduler);
  await drain();
  const settle = async (ms = EVENT_PAUSE_MS) => (scheduler.advance(ms), await drain());
  return { window, events, scheduler, anchors, drain, settle, hearing };
}

/** The engine's own order of the list `params` reads, every page of it. */
export async function engineOrder(list: GatedList, params: JobListParams): Promise<{ ids: string[]; total: number }> {
  const ids: string[] = [];
  let cursor: string | undefined;
  let total = 0;
  do {
    const page = await list.engine.jobList({ ...params, fields: "ids", limit: PAGE, ...(cursor === undefined ? {} : { cursor }) });
    ids.push(...(page.ids ?? []));
    total = page.total ?? total;
    cursor = page.nextCursor;
  } while (cursor !== undefined);
  return { ids, total };
}

/** Reads the rest of the order and checks it is the engine's: every job once, none missing, as many as the count, the last read. */
export async function expectEngineOrder(list: GatedList, window: ListWindow, drain: () => Promise<void>): Promise<void> {
  list.isShut = false;
  list.answer();
  window.reach(Number.MAX_SAFE_INTEGER);
  await drain();
  const expected = await engineOrder(list, window.params ?? {});
  expect(window.ids()).toEqual(expected.ids);
  expect(new Set(window.ids()).size).toBe(window.ids().length);
  expect(window.total).toBe(expected.total);
  expect(window.isComplete).toBe(true);
}
