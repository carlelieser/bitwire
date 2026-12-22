import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { SEARCH_DEBOUNCE_MS } from "./search";

const button = () => screen.getByRole("button", { name: /^Filter/ });
const field = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const rowStates = () => within(screen.queryByRole("grid", { name: "Downloads" }) ?? document.createElement("div")).queryAllByRole("row").slice(1);
const rowNames = () => rowStates().map((row) => row.querySelector(".file-name")?.textContent ?? "");
const title = () => document.querySelector(".job-list-title .count")?.textContent ?? "";

/** The pause after the last change passes, and the engine's answer arrives. */
async function answered() {
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settleReads();
  await vi.advanceTimersByTimeAsync(250);
}

async function openPopover() {
  const user = person();
  await user.click(button());
  return user;
}

describe("the Filter popover", () => {
  it("opens from the keyboard, takes focus in, and gives it back to the button when Esc closes it", async () => {
    await mountMainWindow();
    const user = person();
    button().focus();

    await user.keyboard("{Enter}");
    await vi.advanceTimersByTimeAsync(0);

    const popover = screen.getByRole("dialog", { name: "Filter downloads" });
    expect(popover.contains(document.activeElement)).toBe(true);
    await user.tab();
    expect(popover.contains(document.activeElement)).toBe(true);
    await user.keyboard("{Escape}");
    await vi.advanceTimersByTimeAsync(0);

    expect(screen.queryByRole("dialog", { name: "Filter downloads" })).toBeNull();
    expect(document.activeElement).toBe(button());
  });

  it("lists only the jobs in the states ticked, counts them on the button, and clears them", async () => {
    await mountMainWindow();
    const user = await openPopover();
    expect(button().textContent).toBe("Filter");

    await user.click(screen.getByRole("checkbox", { name: "Failed" }));
    await answered();

    expect(button().textContent).toBe("Filter · 1");
    expect(rowStates().length).toBeGreaterThan(0);
    expect(rowStates().every((row) => /Failed/.test(row.textContent ?? ""))).toBe(true);
    expect(title()).toMatch(/^· \d+ of \d+$/);
    await user.click(screen.getByRole("button", { name: "Clear" }));
    await answered();

    expect(button().textContent).toBe("Filter");
    expect(title()).toMatch(/^· \d+$/);
    expect((screen.getByRole("button", { name: "Clear" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("leaves out a job of unknown size once a size bound is set, and sizes in the unit chosen", async () => {
    await mountMainWindow(SCENARIOS["search-filter"]);
    await person().type(field(), "live");
    await answered();
    expect(rowNames()).toContain("live-capture.ts");
    await openPopover();

    fireEvent.input(screen.getByLabelText("At least"), { target: { value: "0" } });
    await answered();

    expect(rowNames()).not.toContain("live-capture.ts");
    expect(rowNames()).toContain("live-report-alpha.zip");
    fireEvent.input(screen.getByLabelText("At most"), { target: { value: "5" } });
    fireEvent.change(screen.getByLabelText("Size unit"));
    await answered();
    expect(rowNames()).toEqual([]);
    expect(screen.getByText('No results for "live" with these filters')).toBeTruthy();
  });

  it("says what is wrong with a size, marks the field, and applies nothing until it is right", async () => {
    await mountMainWindow(SCENARIOS["search-filter"]);
    await openPopover();
    const before = rowNames().length;

    fireEvent.input(screen.getByLabelText("At least"), { target: { value: "five" } });
    await answered();

    expect(screen.getByText("Enter a number, such as 5 or 1.5.")).toBeTruthy();
    expect(screen.getByLabelText("At least").getAttribute("aria-invalid")).toBe("true");
    expect(button().textContent).toBe("Filter");
    expect(rowNames()).toHaveLength(before);
    fireEvent.input(screen.getByLabelText("At least"), { target: { value: "5" } });
    fireEvent.input(screen.getByLabelText("At most"), { target: { value: "4" } });
    expect(screen.getByText("The smallest size is larger than the largest.")).toBeTruthy();
  });

  it("keeps its filters when the view changes, and narrows the view it is in", async () => {
    await mountMainWindow();
    const user = await openPopover();
    await user.click(screen.getByRole("checkbox", { name: "Failed" }));
    await answered();
    await user.keyboard("{Escape}");

    await user.click(screen.getAllByRole("button", { name: /^Paused/ })[0] as HTMLElement);
    await answered();

    expect(button().textContent).toBe("Filter · 1");
    expect(rowNames()).toEqual([]);
    expect(screen.getByText("No results with these filters")).toBeTruthy();
  });

  it("offers Clear filters when nothing is found, which empties them and puts the focus in the search field", async () => {
    await mountMainWindow();
    const user = await openPopover();
    fireEvent.input(screen.getByLabelText("At least"), { target: { value: "900000" } });
    await answered();
    await user.keyboard("{Escape}");
    expect(screen.getByText("No results with these filters")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Clear filters" }));
    await answered();

    expect(rowNames().length).toBeGreaterThan(0);
    expect(button().textContent).toBe("Filter");
    expect(document.activeElement).toBe(field());
  });

  it("combines with the query, and says so when both find nothing", async () => {
    await mountMainWindow();
    const user = person();
    await user.type(field(), "queued");
    await answered();
    await user.click(button());
    await user.click(screen.getByRole("checkbox", { name: "Failed" }));
    await answered();

    expect(screen.getByText('No results for "queued" with these filters')).toBeTruthy();
    expect(screen.getByRole("button", { name: "Clear search" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Clear filters" })).toBeTruthy();
  });
});
