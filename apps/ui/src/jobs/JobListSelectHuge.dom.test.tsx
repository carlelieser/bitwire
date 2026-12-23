// Every job of a list far longer than a page selected: the bulk actions act
// on every one, the list holding the rows of a few, and the rows it lacks are
// read from the engine by id, a page of ids a read, though the table every
// job was once loaded into never loads (FEATURES §5 "Selection and
// keyboard"). The list's sizes are made small, a page of 100 ids, so 2,500
// jobs are 25 pages, as 100,000 are 100 pages of 1,000; every id sent is
// counted.

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobListParams } from "../engine/rpc.gen";
import { jobsOf } from "../preview/manyJobs";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

vi.mock("./listSizes", () => ({ LIST_SIZES: { firstRows: 20, page: 100, lookahead: 40, margin: 10, maxRows: 400, anchorSearch: 1_000 } }));

const JOBS = 2_500;
const PAGE = 100;
/** The rows the list holds when it shows: the first read's, the view being small here. */
const FIRST_ROWS = 20;
/** More rounds than reading the list and acting on it take: past them the list is reading without end. */
const MOST_ROUNDS = 500;

const grid = () => screen.getByRole("grid", { name: "Downloads" });

/** The table's load of every job: no sort, no named ids, whole rows. */
const isTableLoad = (params: JobListParams) => params.sort === undefined && params.ids === undefined && params.fields === undefined;

/** The scenario's 2,500 jobs with the table's load held forever, every read and command counted, every job selected. */
async function everySelected() {
  const reads: JobListParams[] = [];
  const sent = new Map<string, number[]>();
  let running = 0;
  let count = async (_params: JobListParams) => 0;
  const mounted = await mountMainWindow({ ...SCENARIOS["huge-list"], jobs: (now) => jobsOf(JOBS, now) }, (engine) => {
    const real = engine.jobList;
    count = async (params) => (await real({ ...params, fields: "ids", limit: 1 })).total ?? 0;
    engine.jobList = async (params = {}) => {
      if (isTableLoad(params)) {
        return new Promise(() => undefined);
      }
      reads.push(params);
      running += 1;
      return real(params).finally(() => (running -= 1));
    };
    for (const name of ["jobPause", "jobRemove"] as const) {
      const command = engine[name].bind(engine) as (params: { ids?: string[] }) => Promise<never>;
      (engine as unknown as Record<string, unknown>)[name] = (params: { ids?: string[] }) => (sent.set(name, [...(sent.get(name) ?? []), params.ids?.length ?? 0]), command(params));
    }
  });
  /** Answers and redraws until no read is under way and none more is asked. */
  const untilIdle = async () => {
    for (let round = 0, before = -1; before !== reads.length || running > 0; round += 1) {
      if (round === MOST_ROUNDS) {
        throw new Error(`the list still read after ${MOST_ROUNDS} rounds`);
      }
      before = reads.length;
      await settleReads();
      await redrawn();
    }
  };
  const user = person();
  grid().focus();
  await user.keyboard("{Control>}a{/Control}");
  await untilIdle();
  expect(screen.getByRole("heading", { name: `${JOBS} selected` })).toBeDefined();
  reads.length = 0;
  return { ...mounted, user, count, reads, sent, untilIdle };
}

/** `count` ids a page at a time: whole pages, then what is left. */
const pagesOf = (count: number) => [...Array.from({ length: Math.floor(count / PAGE) }, () => PAGE), ...(count % PAGE === 0 ? [] : [count % PAGE])];

/** The reads of rows by id an action made: the selection's rows the list lacks, a page of ids each. */
const rowReads = (reads: readonly JobListParams[]) => reads.filter((read) => read.ids !== undefined && read.fields === undefined).map((read) => read.ids?.length);

describe("every job of a list 25 pages long selected, the table never loaded", () => {
  it("asks to remove all 2,500, reading the rows the list lacks a page at a time, and sends every id once", async () => {
    const { user, count, reads, sent, untilIdle } = await everySelected();

    await user.keyboard("{Delete}");
    await untilIdle();
    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByRole("heading").textContent).toBe(`Remove ${JOBS.toLocaleString()} downloads?`);
    expect(rowReads(reads)).toEqual(pagesOf(JOBS - FIRST_ROWS));
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    await untilIdle();

    expect((sent.get("jobRemove") ?? []).reduce((sum, length) => sum + length, 0)).toBe(JOBS);
    expect(await count({})).toBe(0);
  });

  it("asks to remove all 2,500 after pausing them, though the events that brought read the order again only to the view", async () => {
    const { user, untilIdle } = await everySelected();
    await user.keyboard(" ");
    await untilIdle();

    await user.keyboard("{Delete}");
    await untilIdle();

    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByRole("heading").textContent).toBe(`Remove ${JOBS.toLocaleString()} downloads?`);
  });

  it("pauses every job that can be paused with Space, sending each of their ids once", async () => {
    const { user, count, sent, untilIdle } = await everySelected();
    const pausable: JobListParams = { states: ["queued", "waiting", "active"] };
    const before = await count({ ...pausable });
    expect(before).toBeGreaterThan(JOBS / 4);

    await user.keyboard(" ");
    await untilIdle();

    expect([await count({ ...pausable }), (sent.get("jobPause") ?? []).reduce((sum, length) => sum + length, 0)]).toEqual([0, before]);
  });

  it("pauses every job that can be paused from the details' Pause", async () => {
    const { user, count, untilIdle } = await everySelected();
    const pausable: JobListParams = { states: ["queued", "waiting", "active"] };

    await user.click(within(screen.getByRole("complementary", { name: "Details" })).getByRole("button", { name: "Pause" }));
    await untilIdle();

    expect(await count({ ...pausable })).toBe(0);
  });

  it("pauses every job that can be paused from the command palette's Pause", async () => {
    const { user, count, untilIdle } = await everySelected();
    const pausable: JobListParams = { states: ["queued", "waiting", "active"] };

    await user.keyboard("{Control>}k{/Control}");
    await user.keyboard("Pause");
    expect(screen.getByRole("combobox", { name: "Command palette" })).toBeDefined();
    await user.click(screen.getByRole("option", { name: /^Pause$/ }));
    await untilIdle();

    expect(await count({ ...pausable })).toBe(0);
  });

  it("copies the URL of every job", async () => {
    const write = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
    const { user, untilIdle } = await everySelected();

    await user.keyboard("{Control>}c{/Control}");
    await untilIdle();

    expect(write).toHaveBeenCalledTimes(1);
    expect(write.mock.calls[0]?.[0].split("\n")).toHaveLength(JOBS);
  });
});
