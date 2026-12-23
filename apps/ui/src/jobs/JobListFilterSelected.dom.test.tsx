// A filter that hides selected jobs: until the list knows they no longer
// match, Delete waits, the grid busy; then they show at the top, marked, and
// the question it asks names them (FEATURES §5 "Sorting and order", §5.1).
// A key or a click meanwhile lets the action go: it never runs.

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobListParams } from "../engine/rpc.gen";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { LET_GO } from "./ListTop";

const grid = () => screen.getByRole("grid", { name: "Downloads" });
const rowAt = (index: number) => grid().querySelector(`[aria-rowindex="${index + 2}"]`) as HTMLElement;

/** The scenario, with the list's check of selected jobs by id held until `release`, and the commands sent counted. */
async function mountHeld() {
  let release = () => undefined as void;
  const held = new Promise<void>((resolve) => (release = resolve));
  const sent: string[] = [];
  const window = await mountMainWindow(SCENARIOS["many-jobs"], (engine) => {
    const real = engine.jobList;
    const isCheck = (params: JobListParams) => params.fields === "ids" && params.ids !== undefined && params.states !== undefined;
    engine.jobList = async (params = {}) => (isCheck(params) ? held.then(() => real(params)) : real(params));
    const pause = engine.jobPause.bind(engine);
    const resume = engine.jobResume.bind(engine);
    engine.jobPause = (params) => (sent.push("pause"), pause(params));
    engine.jobResume = (params) => (sent.push("resume"), resume(params));
  });
  return { ...window, release, sent };
}

/** Selects the first row, then filters by Paused, which hides it until the held check says so. */
async function selectThenFilter(user: ReturnType<typeof person>) {
  await user.click(rowAt(0).querySelector(".file-name") as HTMLElement);
  await user.click(screen.getByRole("button", { name: /^Filter/ }));
  await user.click(screen.getByRole("checkbox", { name: "Paused" }));
  await settleReads();
  await user.keyboard("{Escape}");
  grid().focus();
}

describe("a filter that hides a selected job", () => {
  it("waits to ask until the list knows the job no longer matches, then shows it marked at the top and names it in the question", async () => {
    const { release } = await mountHeld();
    const user = person();
    const name = rowAt(0).querySelector(".file-name")?.textContent;
    await selectThenFilter(user);
    await user.keyboard("{Delete}");
    expect([screen.queryByRole("alertdialog"), grid().getAttribute("aria-busy")]).toEqual([null, "true"]);

    release();
    await settleReads();
    expect(rowAt(0).querySelector(".file-name")?.textContent).toBe(name);
    expect(rowAt(0).hasAttribute("data-outside")).toBe(true);
    expect(within(screen.getByRole("alertdialog")).getByText(/It no longer matches this list\./)).toBeDefined();
  });

  it("lets the waiting action go on Escape: it never runs, and the list says so once", async () => {
    const { release, sent } = await mountHeld();
    const user = person();
    await selectThenFilter(user);
    await user.keyboard(" ");
    expect([screen.queryByText(LET_GO), grid().getAttribute("aria-busy")]).toEqual([null, "true"]);

    await user.keyboard("{Escape}");
    release();
    await settleReads();

    expect(screen.getAllByText(LET_GO)).toHaveLength(1);
    expect([sent, grid().getAttribute("aria-busy")]).toEqual([[], "false"]);
  });

  it("lets the waiting action go on a click in the list, and gives it no question", async () => {
    const { release } = await mountHeld();
    const user = person();
    await selectThenFilter(user);
    await user.keyboard("{Delete}");

    await user.click(rowAt(1).querySelector(".file-name") as HTMLElement);
    release();
    await settleReads();

    expect([screen.queryByRole("alertdialog"), screen.getAllByText(LET_GO).length]).toEqual([null, 1]);
  });

  it("says nothing of it once the next action is given", async () => {
    const { release } = await mountHeld();
    const user = person();
    await selectThenFilter(user);
    await user.keyboard("{Delete}");
    await user.keyboard("{Escape}");
    release();
    await settleReads();
    expect(screen.getAllByText(LET_GO)).toHaveLength(1);

    await user.keyboard("{Delete}");

    expect([screen.queryByText(LET_GO), screen.queryByRole("alertdialog") !== null]).toEqual([null, true]);
  });
});
