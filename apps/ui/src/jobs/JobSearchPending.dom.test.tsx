import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { SLOW_SEARCH_MS } from "../preview/searchJobs";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { SEARCH_DEBOUNCE_MS } from "./searchQuery";

const field = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const grid = () => screen.queryByRole("grid", { name: "Downloads" });
const rowNames = () => within(grid() ?? document.body).queryAllByRole("row").slice(1).map((row) => row.querySelector(".file-name")?.textContent ?? "");
const selectedRows = () => within(grid() ?? document.body).queryAllByRole("row", { selected: true });

/** The pause after the last keystroke passes: the slow search has been asked, and has not answered. */
async function asked() {
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settleReads();
}

/** The slow answer comes, and the list redraws on its beat (FEATURES §5 "Live updates"). */
async function slowAnswer() {
  await vi.advanceTimersByTimeAsync(SLOW_SEARCH_MS);
  await settleReads();
  await vi.advanceTimersByTimeAsync(250);
}

describe("a search that has no answer yet", () => {
  it("lists no job and says it searches, and select-all with Delete has nothing to act on", async () => {
    await mountMainWindow(SCENARIOS.search);
    const user = person();
    await user.type(field(), "slow");
    await asked();

    expect(grid()).toBeNull();
    expect(screen.getByText("Searching…")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Clear search" })).toBeNull();
    await user.click(document.body);
    await user.keyboard("{Control>}a{/Control}{Delete}");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await slowAnswer();

    expect(rowNames()).toEqual(["slow-answer-notes.txt"]);
    expect(selectedRows()).toHaveLength(0);
  });

  it("lists no job after the engine comes back, until the first page of the search arrives", async () => {
    const drops = { ...SCENARIOS.search, connection: { kind: "drops", afterMs: 5_000, recoversOn: 1 } } as const;
    await mountMainWindow(drops);
    const user = person();
    await user.type(field(), "slow");
    await asked();
    await slowAnswer();
    expect(rowNames()).toHaveLength(1);

    await vi.advanceTimersByTimeAsync(1_000);
    expect(grid()?.hasAttribute("data-dimmed")).toBe(true);
    await vi.advanceTimersByTimeAsync(1_000);
    await settleReads();

    expect(field().value).toBe("slow");
    expect(grid()).toBeNull();
    expect(screen.getByText("Searching…")).toBeTruthy();
    await asked();
    await slowAnswer();
    expect(rowNames()).toEqual(["slow-answer-notes.txt"]);
  });

  it("takes the down arrow pressed meanwhile into the list once the answer is in, with the focus and the first row agreeing", async () => {
    await mountMainWindow(SCENARIOS.search);
    const user = person();
    await user.type(field(), "slow");
    await asked();

    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(field());
    await slowAnswer();

    expect(document.activeElement).toBe(grid());
    expect(selectedRows().map((row) => row.querySelector(".file-name")?.textContent)).toEqual(["slow-answer-notes.txt"]);
  });

  it("does not take the down arrow into the list when the text changed, or the focus left the field, before the answer", async () => {
    await mountMainWindow(SCENARIOS.search);
    const user = person();
    await user.type(field(), "slow");
    await asked();
    await user.keyboard("{Enter}");
    await user.keyboard(" notes");
    await asked();
    await slowAnswer();
    expect(document.activeElement).toBe(field());
    expect(selectedRows()).toHaveLength(0);

    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(grid());
    await user.clear(field());
    await user.type(field(), "slow answer");
    await asked();
    await user.keyboard("{ArrowDown}");
    await user.click(document.body);
    await slowAnswer();

    expect(document.activeElement).not.toBe(grid());
  });
});
