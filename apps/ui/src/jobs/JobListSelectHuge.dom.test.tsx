// Every job of a list of 100,000 selected: the bulk actions act on every one,
// the list holding the rows of a few, and the rows it lacks are read from
// the engine by id, though the table every job was once loaded into never
// loads (FEATURES §5 "Selection and keyboard").

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobListParams } from "../engine/rpc.gen";
import { HUGE_JOBS } from "../preview/manyJobs";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const grid = () => screen.getByRole("grid", { name: "Downloads" });

/** Reads answer and the list draws what came, as often as reading 100,000 jobs a page at a time needs. */
async function readThrough() {
  for (let page = 0; page <= HUGE_JOBS / 1000 + 2; page += 1) {
    await settleReads();
  }
  await redrawn();
}

/** The table's load of every job: no sort, no named ids, whole rows. */
const isTableLoad = (params: JobListParams) => params.sort === undefined && params.ids === undefined && params.fields === undefined;

/** The 100,000-job scenario with the table's load held forever, every job selected; `count` asks the engine how many jobs match. */
async function everySelected() {
  let count = async (_params: JobListParams) => 0;
  const mounted = await mountMainWindow(SCENARIOS["huge-list"], (engine) => {
    const real = engine.jobList;
    count = async (params) => (await real({ ...params, fields: "ids", limit: 1 })).total ?? 0;
    engine.jobList = async (params = {}) => (isTableLoad(params) ? new Promise(() => undefined) : real(params));
  });
  const user = person();
  grid().focus();
  await user.keyboard("{Control>}a{/Control}");
  await readThrough();
  expect(screen.getByRole("heading", { name: `${HUGE_JOBS} selected` })).toBeDefined();
  return { ...mounted, user, count };
}

/** Each test reads 100,000 jobs through the fake engine: about a second alone, several when the whole suite shares the machine. */
const SLOW = { timeout: 30_000 };

describe("every job of 100,000 selected, the table never loaded", SLOW, () => {
  it("asks to remove all 100,000 and removes every one", async () => {
    const { user, count } = await everySelected();

    await user.keyboard("{Delete}");
    await readThrough();
    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByRole("heading").textContent).toBe(`Remove ${HUGE_JOBS} downloads?`);
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    await readThrough();

    expect(await count({})).toBe(0);
  });

  it("asks to remove all 100,000 after pausing them, though the events that brought read the order again only to the view", async () => {
    const { user } = await everySelected();
    await user.keyboard(" ");
    await readThrough();

    await user.keyboard("{Delete}");
    await readThrough();

    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByRole("heading").textContent).toBe(`Remove ${HUGE_JOBS} downloads?`);
  });

  it("pauses every job that can be paused with Space", async () => {
    const { user, count } = await everySelected();
    const pausable: JobListParams = { states: ["queued", "waiting", "active"] };
    expect(await count({ ...pausable })).toBeGreaterThan(30_000);

    await user.keyboard(" ");
    await readThrough();

    expect(await count({ ...pausable })).toBe(0);
  });

  it("pauses every job that can be paused from the details' Pause", async () => {
    const { user, count } = await everySelected();
    const pausable: JobListParams = { states: ["queued", "waiting", "active"] };

    await user.click(within(screen.getByRole("complementary", { name: "Details" })).getByRole("button", { name: "Pause" }));
    await readThrough();

    expect(await count({ ...pausable })).toBe(0);
  });

  it("pauses every job that can be paused from the command palette's Pause", async () => {
    const { user, count } = await everySelected();
    const pausable: JobListParams = { states: ["queued", "waiting", "active"] };

    await user.keyboard("{Control>}k{/Control}");
    await user.keyboard("Pause");
    expect(screen.getByRole("combobox", { name: "Command palette" })).toBeDefined();
    await user.click(screen.getByRole("option", { name: /^Pause$/ }));
    await readThrough();

    expect(await count({ ...pausable })).toBe(0);
  });

  it("copies the URL of every job", async () => {
    const write = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
    const { user } = await everySelected();

    await user.keyboard("{Control>}c{/Control}");
    await readThrough();

    expect(write).toHaveBeenCalledTimes(1);
    expect(write.mock.calls[0]?.[0].split("\n")).toHaveLength(HUGE_JOBS);
  });
});
