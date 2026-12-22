import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { SEARCH_DEBOUNCE_MS } from "./searchQuery";

const field = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const grid = () => screen.getByRole("grid", { name: "Downloads" });
const rowNames = () => within(screen.queryByRole("grid") ?? document.createElement("div")).queryAllByRole("row").slice(1).map((row) => row.querySelector(".file-name")?.textContent ?? "");
const selectedRows = () => within(screen.queryByRole("grid") ?? document.createElement("div")).queryAllByRole("row", { selected: true });
const title = () => document.querySelector(".job-list-title")?.textContent ?? "";

/** The pause after the last keystroke passes, and the engine's answer arrives. */
async function answered() {
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settleReads();
}

async function search(text: string) {
  const user = person();
  await user.click(field());
  await user.keyboard(text);
  await answered();
  return user;
}

describe("searching the job list", () => {
  it("shows only the jobs that match once typing pauses, with how many of the view", async () => {
    await mountMainWindow();

    const user = person();
    await user.type(field(), "queued");
    expect(rowNames()).toEqual([]);
    await answered();

    expect(rowNames().every((name) => name.includes("queued"))).toBe(true);
    expect(rowNames().length).toBeGreaterThan(0);
    expect(title()).toMatch(/^All· \d+ of \d+FilterAdd$/);
  });

  it("shows the whole list again when the search is cleared, and keeps what was selected", async () => {
    await mountMainWindow();
    await search("queued");
    await person().keyboard("{ArrowDown}");
    expect(selectedRows()).toHaveLength(1);
    const selectedName = selectedRows()[0]?.querySelector(".file-name")?.textContent ?? "";
    const found = rowNames();

    await person().click(screen.getByRole("button", { name: "Clear search field" }));

    expect(rowNames().length).toBeGreaterThan(found.length);
    expect(screen.getByRole("heading", { name: selectedName })).toBeTruthy();
  });

  it("says nothing matched, and Clear search empties the field and puts the focus in it", async () => {
    await mountMainWindow();
    await search("zzzz");

    expect(screen.getByText('No results for "zzzz"')).toBeTruthy();
    expect(title()).toContain("0 of");
    expect(screen.queryByRole("grid")).toBeNull();
    await person().click(screen.getByRole("button", { name: "Clear search" }));

    expect(field().value).toBe("");
    expect(document.activeElement).toBe(field());
    expect(screen.queryByText(/No results for/)).toBeNull();
    expect(rowNames().length).toBeGreaterThan(1);
  });

  it("goes from the field into the results with the arrow keys, and the first row is selected", async () => {
    await mountMainWindow();
    const user = await search("queued");

    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(grid());
    const first = selectedRows();
    expect(first).toHaveLength(1);
    expect(first[0]?.textContent).toContain("queued");
    await user.keyboard("{ArrowDown}");

    expect(selectedRows()).toHaveLength(1);
    expect(selectedRows()[0]).not.toBe(first[0]);
    expect(field().value).toBe("queued");
  });

  it("shows the selected result's details, and its menu on a right-click", async () => {
    await mountMainWindow();
    await search("queued-second");

    fireEvent.mouseDown(within(grid()).getAllByRole("row")[1] as HTMLElement);
    expect(screen.getByRole("heading", { name: "queued-second-example.zip" })).toBeTruthy();
    fireEvent.contextMenu(within(grid()).getAllByRole("row")[1] as HTMLElement);

    expect(screen.getByRole("menu")).toBeTruthy();
  });

  it("clears on Esc and keeps the focus, then goes on to the list on the next Esc", async () => {
    await mountMainWindow();
    const user = await search("queued");

    await user.keyboard("{Escape}");
    expect(field().value).toBe("");
    expect(document.activeElement).toBe(field());
    await user.keyboard("{Escape}");

    expect(document.activeElement).toBe(grid());
  });

  it("starts with nothing selected when the query changes", async () => {
    await mountMainWindow();
    const user = await search("queued");
    await user.keyboard("{ArrowDown}");
    expect(selectedRows()).toHaveLength(1);

    await user.click(field());
    await user.keyboard("-second");
    expect(selectedRows()).toHaveLength(0);
    await answered();

    expect(selectedRows()).toHaveLength(0);
  });

  it("words a refused query from its limit, not the engine's message", async () => {
    await mountMainWindow();
    await search("a b c d e f g h i j k l m n o p q");

    expect(screen.getByRole("alert").textContent).toBe("That search has too many words. A search uses at most 16 words.");
    expect(screen.queryByText(/No results for/)).toBeNull();
    expect(field().getAttribute("aria-invalid")).toBe("true");
  });

  it("keeps the query and its results while the engine is away, and after it returns", async () => {
    const drops = { ...SCENARIOS.all, connection: { kind: "drops", afterMs: 1_000, recoversOn: 1 } } as const;
    await mountMainWindow(drops);
    await search("queued");
    const found = rowNames();

    await vi.advanceTimersByTimeAsync(1_000);
    expect(grid().hasAttribute("data-dimmed")).toBe(true);
    expect(rowNames()).toEqual(found);
    await vi.advanceTimersByTimeAsync(1_000);
    await answered();

    expect(grid().hasAttribute("data-dimmed")).toBe(false);
    expect(field().value).toBe("queued");
    expect(rowNames()).toEqual(found);
  });
});
