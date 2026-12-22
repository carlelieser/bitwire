// The fake engine's `job.list` orders, cursors, and `ids` agree with the
// engine's on the cases shared with it (api/sort-cases.json).

import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/sort-cases.json";
import type { ChecksumStatus, JobListParams, JobState, JobView, ListSort } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { listPage } from "./fakeList";

interface CaseJob {
  id: string;
  name: string;
  position: number;
  addedAt: number;
  totalBytes: number | null;
  state: string;
  checksums: string[];
}

interface Outcome {
  about: string;
  sort?: { by: string; direction: string };
  after?: string[];
  found?: string[];
  refused?: string;
}

function view(entry: CaseJob): JobView {
  const checksums = entry.checksums.map((status) => ({ algorithm: "sha256", expected: "ab".repeat(32), isWeak: false, origin: "user" as const, status: status as ChecksumStatus }));
  const size = entry.totalBytes === null ? {} : { totalBytes: entry.totalBytes };
  return job(entry.id, { name: entry.name, position: entry.position, createdAt: entry.addedAt, state: entry.state as JobState, checksums, ...size });
}

const orderJobs = sharedCases.jobs.map(view);
/** Added in order, so each takes the next place in the queues' order, as the engine gives it. */
const cursorJobs = sharedCases.cursorJobs.map((entry, position) => job(entry.id, { name: entry.name, position }));

function names(ids: readonly string[] | undefined, jobs: readonly JobView[]): string[] {
  return (ids ?? []).map((id) => jobs.find((entry) => entry.id === id)?.name ?? `no job ${id}`);
}

/** Every page of `params`, by name, each after the last one's cursor. */
function pages(params: JobListParams): string[][] {
  const read: string[][] = [];
  let cursor: string | undefined;
  do {
    const page = listPage(orderJobs, { ...params, ...(cursor === undefined ? {} : { cursor }) });
    expect(page.total).toBe(cursor === undefined ? orderJobs.length : undefined);
    read.push(page.jobs.map((entry) => entry.name));
    cursor = page.nextCursor;
  } while (cursor !== undefined && read.length <= orderJobs.length);
  return read;
}

/** What `params` answers: the names of its ids, or the field it is refused for. */
function outcome(params: JobListParams): { names: string[] } | { refused: unknown } {
  try {
    return { names: names(listPage(cursorJobs, { ...params, fields: "ids" }).ids, cursorJobs) };
  } catch (error) {
    return { refused: (error as { data?: { field?: string } }).data?.field };
  }
}

function expected(entry: Outcome): { names: string[] } | { refused: unknown } {
  return entry.refused === undefined ? { names: entry.after ?? entry.found ?? [] } : { refused: entry.refused };
}

const sortOf = (entry: Outcome) => (entry.sort === undefined ? {} : { sort: entry.sort as ListSort });

describe("the sort cases shared with the engine", () => {
  it.each(sharedCases.orders)("orders $about", (entry) => {
    expect(pages({ limit: entry.limit, ...sortOf(entry) })).toEqual(entry.pages);
  });

  it.each(sharedCases.cursors as Outcome[])("pages from a cursor, $about", (entry) => {
    const { cursor } = entry as Outcome & { cursor: string };
    expect(outcome({ cursor, ...sortOf(entry) })).toEqual(expected(entry));
  });

  it.each(sharedCases.ids as Outcome[])("keeps listed ids, $about", (entry) => {
    const { ids } = entry as Outcome & { ids: string[] };
    expect(outcome({ ids })).toEqual(expected(entry));
  });
});
