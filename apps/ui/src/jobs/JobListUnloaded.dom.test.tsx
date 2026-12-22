// The job list works from the rows its window read, though the read of
// every job for the sidebar's counts has not answered (FEATURES §5
// "Reading the list"): that read is held for the whole test.

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { SEARCH_DEBOUNCE_MS } from "./searchQuery";

const BY_ADDED = { by: "added", direction: "descending" } as const;
const grid = () => screen.getByRole("grid", { name: "Downloads" });
const rowAt = (index: number) => grid().querySelector(`[aria-rowindex="${index + 2}"]`) as HTMLElement;

/** The scenario's engine with every read of all jobs, which names no sort, left unanswered. */
async function mountUnloaded() {
  return mountMainWindow(SCENARIOS["many-jobs"], (engine) => {
    const real = engine.jobList;
    engine.jobList = (params = {}) => (params.sort === undefined && params.ids === undefined ? new Promise(() => undefined) : real(params));
  });
}

describe("a list whose table of every job has not loaded", () => {
  it("selects a finished row, shows its details, opens it with Enter, and opens its menu, from the row the window read", async () => {
    const { shellCalls } = await mountUnloaded();
    const user = person();
    const name = rowAt(1).querySelector(".file-name")?.textContent ?? "";

    await user.click(rowAt(1).querySelector(".file-name") as HTMLElement);
    await settleReads();
    expect(rowAt(1).getAttribute("aria-selected")).toBe("true");
    expect(within(screen.getByRole("complementary", { name: "Details" })).getByRole("heading", { level: 2 }).textContent).toBe(name);

    await user.keyboard("{Enter}");
    await settleReads();
    expect(shellCalls.filter((call) => call.startsWith("openJobFile"))).toHaveLength(1);

    await user.pointer({ keys: "[MouseRight]", target: rowAt(1).querySelector(".file-name") as HTMLElement });
    expect(within(screen.getByRole("menu")).getAllByRole("menuitem").length).toBeGreaterThan(0);
  });

  it("counts the view and a search's matches from the engine, both, so the title's numbers agree", async () => {
    const { engine } = await mountUnloaded();
    const count = () => document.querySelector(".job-list-title .count")?.textContent;
    const all = (await engine.jobList({ sort: BY_ADDED, fields: "ids", limit: 1 })).total ?? 0;
    expect(count()).toBe(`· ${all.toLocaleString("en-US")}`);

    await person().type(screen.getByRole("searchbox", { name: "Search downloads" }), "paused");
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    await settleReads();
    const matches = (await engine.jobList({ sort: BY_ADDED, query: "paused", fields: "ids", limit: 1 })).total ?? 0;
    expect(count()).toBe(`· ${matches.toLocaleString("en-US")} of ${all.toLocaleString("en-US")}`);
  });
});
