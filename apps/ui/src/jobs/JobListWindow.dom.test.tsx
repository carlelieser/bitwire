import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobListParams } from "../engine/rpc.gen";
import { MANY_JOBS } from "../preview/manyJobs";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { EVENT_PAUSE_MS } from "./listEvents";
import { ROW_HEIGHTS } from "../settings/client";

const grid = () => screen.getByRole("grid", { name: "Downloads" });
const viewport = () => document.querySelector(".job-viewport") as HTMLDivElement;
const rowAt = (index: number) => grid().querySelector(`[aria-rowindex="${index + 2}"]`);
const selected = () => within(grid()).queryAllByRole("row", { selected: true });

/** The many-jobs scenario, its `job.list` calls recorded. */
async function manyJobs() {
  const mounted = await mountMainWindow(SCENARIOS["many-jobs"]);
  const reads: JobListParams[] = [];
  const real = mounted.engine.jobList;
  mounted.engine.jobList = async (params) => (reads.push({ ...params }), real(params));
  return { ...mounted, reads };
}

/** Reads answer and the list draws what came, as often as reading through the order needs. */
async function readThrough() {
  for (let page = 0; page <= MANY_JOBS / 1000 + 1; page += 1) {
    await settleReads();
  }
  await redrawn();
}

async function scrollTo(index: number) {
  viewport().scrollTop = index * ROW_HEIGHTS.comfortable;
  fireEvent.scroll(viewport());
  await readThrough();
}

describe("a list longer than the rows it holds", () => {
  it("sizes itself from the engine's count and reads the rows scrolled to", async () => {
    const { reads } = await manyJobs();
    expect(grid().getAttribute("aria-rowcount")).toBe(String(MANY_JOBS + 1));
    expect(rowAt(6_000)).toBeNull();

    await scrollTo(6_000);

    expect(rowAt(6_000)?.querySelector(".file-name")?.textContent).toMatch(/-6001\.(zip|iso)$/);
    expect(reads.some((read) => read.fields === "ids" && read.cursor !== undefined)).toBe(true);
    expect(reads.some((read) => (read.ids?.length ?? 0) > 0)).toBe(true);
  });

  it("draws the rows in view after a live sort clicked deep in the list orders the rows it holds", async () => {
    await manyJobs();
    await scrollTo(6_000);
    const progress = within(grid()).getByRole("columnheader", { name: /Progress/ });

    fireEvent.click(within(progress).getByRole("button"));
    await readThrough();

    expect(progress.getAttribute("aria-sort")).toBe("ascending");
    const names = [6_000, 6_001, 6_002].map((index) => rowAt(index)?.querySelector(".file-name")?.textContent ?? "");
    expect(names.every((name) => /\.(zip|iso)$/.test(name)), names.join(", ")).toBe(true);
  });

  it("stays at the place it was scrolled to when a live sort gives way to one the engine applies, reading the rows now there", async () => {
    const { engine } = await manyJobs();
    await scrollTo(6_000);
    const header = (name: RegExp) => within(within(grid()).getByRole("columnheader", { name })).getByRole("button");
    fireEvent.click(header(/Progress/));
    await readThrough();
    const top = viewport().scrollTop;

    fireEvent.click(header(/Size/));
    await readThrough();

    const order = (await engine.jobList({ sort: { by: "size", direction: "ascending" }, fields: "ids", limit: 6_010 })).ids ?? [];
    expect(viewport().scrollTop).toBe(top);
    expect([6_000, 6_001].map((index) => rowAt(index)?.id)).toEqual([`job-${order[6_000]}`, `job-${order[6_001]}`]);
  });

  it("asks the engine for a column's order when its header is clicked, and says so on the header", async () => {
    const { reads } = await manyJobs();
    const size = within(grid()).getByRole("columnheader", { name: /Size/ });

    fireEvent.click(within(size).getByRole("button"));
    await readThrough();

    expect(size.getAttribute("aria-sort")).toBe("ascending");
    expect(reads[0]).toEqual({ sort: { by: "size", direction: "ascending" }, limit: 100 });
  });

  it("goes to the last row with End and the first with Home, reading the order through to the end", async () => {
    await manyJobs();
    grid().focus();

    await person().keyboard("{End}");
    await readThrough();
    expect(selected().map((row) => row.getAttribute("aria-rowindex"))).toEqual([String(MANY_JOBS + 1)]);

    await person().keyboard("{Home}");
    await readThrough();
    expect(selected().map((row) => row.getAttribute("aria-rowindex"))).toEqual(["2"]);
    await person().keyboard("{PageDown}");
    await readThrough();
    /** jsdom lays nothing out, so a page is the one row the list moves by at least. */
    expect(selected().map((row) => row.getAttribute("aria-rowindex"))).toEqual(["3"]);
  });

  it("selects a row the window read with a click, extends with Shift, toggles with the modifier, and opens the menu on a right-click", async () => {
    await manyJobs();
    const cell = (index: number) => rowAt(index)?.querySelector(".file-name") as HTMLElement;
    const indexes = () => selected().map((row) => row.getAttribute("aria-rowindex"));
    const user = person();

    await user.click(cell(1));
    expect(indexes()).toEqual(["3"]);
    await user.keyboard("{Shift>}");
    await user.click(cell(3));
    await user.keyboard("{/Shift}");
    expect(indexes()).toEqual(["3", "4", "5"]);
    await user.keyboard("{Control>}");
    await user.click(cell(2));
    await user.keyboard("{/Control}");
    expect(indexes()).toEqual(["3", "5"]);

    await user.pointer({ keys: "[MouseRight]", target: cell(5) });
    expect(indexes()).toEqual(["7"]);
    expect(screen.getByRole("menu")).toBeDefined();
  });

  it("selects every job with select-all, rows not read included, and acts on that selection though the list changes", async () => {
    const { engine } = await manyJobs();
    const removed: string[][] = [];
    const remove = engine.jobRemove;
    /** Records what the removal names, and carries it out for one job only: what is sent is under test, not the fake's removing. */
    engine.jobRemove = async (params) => (removed.push([...(params?.ids ?? [])]), remove({ ...params, ids: params?.ids?.slice(0, 1) ?? [] }));
    grid().focus();

    await person().keyboard("{Control>}a{/Control}");
    await readThrough();
    await engine.jobAdd({ inputs: [{ input: "https://example.com/came-after.iso" }] });
    await readThrough();
    await person().keyboard("{Delete}");
    await settleReads();

    expect(screen.getByRole("alertdialog").textContent).toContain(`Remove ${MANY_JOBS.toLocaleString("en-US").replace(",", "")} downloads?`);
    await person().click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remove" }));
    await settleReads();
    expect(removed.flat()).toHaveLength(MANY_JOBS);
    const { jobs } = await engine.jobList({ query: "came-after" });
    expect(removed.flat()).not.toContain(jobs[0]?.id);
  });

  it("acts on the job whose row action was pressed, though a check moved another job into its place before the release", async () => {
    const { engine } = await manyJobs();
    const paused: string[][] = [];
    const pause = engine.jobPause;
    engine.jobPause = async (params) => (paused.push([...(params?.ids ?? [])]), pause(params));
    const name = within(grid()).getByRole("columnheader", { name: /Name/ });
    fireEvent.click(within(name).getByRole("button"));
    await readThrough();
    fireEvent.click(within(name).getByRole("button"));
    await readThrough();
    const pressed = rowAt(0)?.id;
    const button = rowAt(0)?.querySelector(".row-action") as HTMLElement;

    fireEvent.pointerDown(button);
    fireEvent.mouseDown(button);
    await engine.jobUpdate({ id: "j6", name: "zzz.zip" });
    await vi.advanceTimersByTimeAsync(EVENT_PAUSE_MS);
    await readThrough();
    expect(rowAt(0)?.id).toBe("job-j6");
    fireEvent.mouseUp(button);
    fireEvent.click(button);
    await settleReads();

    expect(paused).toEqual([[pressed?.replace("job-", "")]]);
  });
});
