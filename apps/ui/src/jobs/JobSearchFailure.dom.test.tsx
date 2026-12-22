import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { refused } from "../preview/refusals";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { SEARCH_DEBOUNCE_MS } from "./searchQuery";

const field = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const title = () => document.querySelector(".job-list-title")?.textContent ?? "";
const rowNames = () => within(screen.queryByRole("grid") ?? document.createElement("div")).queryAllByRole("row").slice(1).map((row) => row.querySelector(".file-name")?.textContent ?? "");

async function answered() {
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settleReads();
}

/** The engine's `job.list` refuses a query for as long as the returned switch is on. */
async function failingSearch() {
  const { engine } = await mountMainWindow();
  const real = engine.jobList;
  const state = { isFailing: false };
  engine.jobList = async (params) => {
    if (state.isFailing && params?.query !== undefined) {
      throw refused({ kind: "storage", storage: "other" }, "the disk is slow");
    }
    return real(params);
  };
  return { engine, state };
}

describe("a search whose read fails", () => {
  it("lists nothing and never words it as no results, when it had no results yet", async () => {
    const { state } = await failingSearch();
    state.isFailing = true;

    await person().type(field(), "queued");
    await answered();

    expect(screen.getByText("Bitwire couldn't search your downloads: the disk is slow.")).toBeTruthy();
    expect(screen.getByText("Nothing is listed because the search did not finish. It is tried again on its own.")).toBeTruthy();
    expect(screen.queryByText(/No results for/)).toBeNull();
    expect(screen.queryByRole("grid")).toBeNull();
    expect(title()).not.toContain(" of ");
  });

  it("goes on showing the results it had, and says so, when a later read of the same query fails", async () => {
    const { engine, state } = await failingSearch();
    await person().type(field(), "queued");
    await answered();
    const found = rowNames();
    const count = title();
    expect(found.length).toBeGreaterThan(0);

    state.isFailing = true;
    const { jobs } = await engine.jobList({});
    await engine.jobUpdate({ id: jobs[0]?.id ?? "", name: "renamed-for-search.zip" });
    await answered();

    expect(screen.getByText("Bitwire couldn't search your downloads: the disk is slow. The list shows the results from before.")).toBeTruthy();
    expect(rowNames()).toEqual(found);
    expect(title()).toBe(count);
  });

  it("shows nothing of the old query for a new text while the engine cannot answer it", async () => {
    const { state } = await failingSearch();
    const user = person();
    await user.type(field(), "queued");
    await answered();
    expect(rowNames().length).toBeGreaterThan(0);

    state.isFailing = true;
    await user.type(field(), "-second");
    await answered();

    expect(rowNames()).toEqual([]);
    expect(screen.queryByText(/queued/)).toBeNull();
  });
});
