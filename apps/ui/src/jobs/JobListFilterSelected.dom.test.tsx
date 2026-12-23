// A filter that hides selected jobs: until the list knows they no longer
// match, Delete waits, the grid busy; then they show at the top, marked, and
// the question it asks names them (FEATURES §5 "Sorting and order", §5.1).

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobListParams } from "../engine/rpc.gen";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const grid = () => screen.getByRole("grid", { name: "Downloads" });
const rowAt = (index: number) => grid().querySelector(`[aria-rowindex="${index + 2}"]`) as HTMLElement;

/** The scenario, with the list's check of selected jobs by id held until `release`. */
async function mountHeld() {
  let release = () => undefined as void;
  const held = new Promise<void>((resolve) => (release = resolve));
  const window = await mountMainWindow(SCENARIOS["many-jobs"], (engine) => {
    const real = engine.jobList;
    const isCheck = (params: JobListParams) => params.fields === "ids" && params.ids !== undefined && params.states !== undefined;
    engine.jobList = async (params = {}) => (isCheck(params) ? held.then(() => real(params)) : real(params));
  });
  return { ...window, release };
}

describe("a filter that hides a selected job", () => {
  it("waits to ask until the list knows the job no longer matches, then shows it marked at the top and names it in the question", async () => {
    const { release } = await mountHeld();
    const user = person();
    await user.click(rowAt(0).querySelector(".file-name") as HTMLElement);
    const name = rowAt(0).querySelector(".file-name")?.textContent;

    await user.click(screen.getByRole("button", { name: /^Filter/ }));
    await user.click(screen.getByRole("checkbox", { name: "Paused" }));
    await settleReads();
    await user.keyboard("{Escape}");
    grid().focus();
    await user.keyboard("{Delete}");
    expect([screen.queryByRole("alertdialog"), grid().getAttribute("aria-busy")]).toEqual([null, "true"]);

    release();
    await settleReads();
    expect(rowAt(0).querySelector(".file-name")?.textContent).toBe(name);
    expect(rowAt(0).hasAttribute("data-outside")).toBe(true);
    expect(within(screen.getByRole("alertdialog")).getByText(/It no longer matches this list\./)).toBeDefined();
  });
});
