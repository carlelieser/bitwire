import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { SEARCH_DEBOUNCE_MS } from "./searchQuery";

const button = () => screen.getByRole("button", { name: /^Filter/ });
const field = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const rowStates = () => within(screen.queryByRole("grid", { name: "Downloads" }) ?? document.createElement("div")).queryAllByRole("row").slice(1);
const rowNames = () => rowStates().map((row) => row.querySelector(".file-name")?.textContent ?? "");
const labelOf = (element: Element | null) => (element as HTMLInputElement | null)?.labels?.[0]?.textContent ?? element?.getAttribute("aria-label") ?? element?.textContent ?? "";
const title = () => document.querySelector(".job-list-title .count")?.textContent ?? "";

/** What a filter edit shows needs no read. */
const applied = settleReads;

/** The pause after the last keystroke of a query passes, and the engine's answer arrives. */
async function answered() {
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settleReads();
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

  it("lists only the jobs in the states ticked at once, reading nothing, counts them on the button, and clears them", async () => {
    const { engine } = await mountMainWindow();
    const user = await openPopover();
    expect(button().textContent).toBe("Filter");

    await user.click(screen.getByRole("checkbox", { name: "Failed" }));
    await applied();

    expect(button().textContent).toBe("Filter · 1");
    expect(engine.queryReads).toHaveLength(0);
    expect(rowStates().length).toBeGreaterThan(0);
    expect(rowStates().every((row) => /Failed/.test(row.textContent ?? ""))).toBe(true);
    expect(title()).toMatch(/^· \d+ of \d+$/);
    await user.click(screen.getByRole("button", { name: "Clear" }));
    await applied();

    expect(button().textContent).toBe("Filter");
    expect(title()).toMatch(/^· \d+$/);
    expect((screen.getByRole("button", { name: "Clear" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("leaves out a job of unknown size once a size bound is set, and sizes in the unit chosen from the list", async () => {
    await mountMainWindow(SCENARIOS["search-filter"]);
    const user = person();
    await user.type(field(), "live");
    await answered();
    expect(rowNames()).toContain("live-capture.ts");
    await user.click(button());

    fireEvent.input(screen.getByLabelText("At least"), { target: { value: "0" } });
    await applied();

    expect(rowNames()).not.toContain("live-capture.ts");
    expect(rowNames()).toContain("live-report-alpha.zip");
    fireEvent.input(screen.getByLabelText("At most"), { target: { value: "7" } });
    await applied();
    expect(rowNames()).toEqual([]);
    expect(screen.getByText('No results for "live" with these filters')).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /Size unit/ }));
    await user.click(screen.getByRole("option", { name: "GB" }));
    await applied();
    expect(rowNames()).toContain("live-report-alpha.zip");
    expect(rowNames()).not.toContain("live-capture.ts");
  });

  it("says what is wrong with a size where a reader finds it, marks only the input that is wrong, and applies nothing until it is right", async () => {
    await mountMainWindow(SCENARIOS["search-filter"]);
    await openPopover();
    const before = rowNames().length;

    fireEvent.input(screen.getByLabelText("At least"), { target: { value: "five" } });
    await applied();

    const message = screen.getByText("Enter a number, such as 5 or 1.5.");
    expect(message.closest("[role='status']")).not.toBeNull();
    expect(screen.getByLabelText("At least").getAttribute("aria-invalid")).toBe("true");
    expect(screen.getByLabelText("At least").getAttribute("aria-describedby")).toBe(message.id);
    expect(screen.getByLabelText("At most").getAttribute("aria-invalid")).toBe("false");
    expect(screen.getByLabelText("At most").getAttribute("aria-describedby")).toBeNull();
    expect(button().textContent).toBe("Filter");
    expect(rowNames()).toHaveLength(before);
    fireEvent.input(screen.getByLabelText("At least"), { target: { value: "5" } });
    fireEvent.input(screen.getByLabelText("At most"), { target: { value: "4" } });
    expect(screen.getByText("The smallest size is larger than the largest.")).toBeTruthy();
    expect(screen.getByLabelText("At least").getAttribute("aria-invalid")).toBe("true");
    expect(screen.getByLabelText("At most").getAttribute("aria-invalid")).toBe("true");
  });

  it("describes backwards dates by the message, on both inputs", async () => {
    await mountMainWindow();
    await openPopover();

    fireEvent.input(screen.getByLabelText("From"), { target: { value: "2026-03-05" } });
    expect(screen.getByLabelText("From").getAttribute("aria-invalid")).toBe("false");
    fireEvent.input(screen.getByLabelText("To"), { target: { value: "2026-03-04" } });

    const message = screen.getByText("The first date is after the last.");
    expect(message.closest("[role='status']")).not.toBeNull();
    for (const label of ["From", "To"]) {
      expect(screen.getByLabelText(label).getAttribute("aria-invalid")).toBe("true");
      expect(screen.getByLabelText(label).getAttribute("aria-describedby")).toBe(message.id);
    }
  });

  it("keeps its filters when the view changes, and narrows the view it is in", async () => {
    await mountMainWindow();
    const user = await openPopover();
    fireEvent.input(screen.getByLabelText("At least"), { target: { value: "900000" } });
    await applied();
    await user.keyboard("{Escape}");

    await user.click(screen.getAllByRole("button", { name: /^Paused/ })[0] as HTMLElement);
    await applied();

    expect(button().textContent).toBe("Filter · 1");
    expect(rowNames()).toEqual([]);
    expect(screen.getByText("No results with these filters")).toBeTruthy();
  });

  it("drops a state filter when a state view is chosen, as the view is the state, and keeps it for All", async () => {
    await mountMainWindow();
    const user = await openPopover();
    await user.click(screen.getByRole("checkbox", { name: "Failed" }));
    await applied();
    await user.keyboard("{Escape}");

    await user.click(screen.getAllByRole("button", { name: /^Paused/ })[0] as HTMLElement);
    await applied();

    expect(button().textContent).toBe("Filter");
    expect(rowNames().length).toBeGreaterThan(0);
    await user.click(screen.getAllByRole("button", { name: /^All/ })[0] as HTMLElement);
    await user.click(button());
    expect((screen.getByRole("checkbox", { name: "Failed" }) as HTMLInputElement).checked).toBe(false);
  });

  it("shows no State group in a view that is itself one state, and the group again in All", async () => {
    await mountMainWindow();
    const user = person();
    await user.click(screen.getAllByRole("button", { name: /^Paused/ })[0] as HTMLElement);
    await user.click(button());

    expect(screen.getByRole("dialog", { name: "Filter downloads" })).toBeTruthy();
    expect(screen.queryByRole("group", { name: "State" })).toBeNull();
    await user.keyboard("{Escape}");
    await user.click(screen.getAllByRole("button", { name: /^All/ })[0] as HTMLElement);
    await user.click(button());

    expect(screen.getByRole("group", { name: "State" })).toBeTruthy();
  });

  it("offers Clear filters when nothing is found, which empties them and puts the focus in the search field", async () => {
    await mountMainWindow();
    const user = await openPopover();
    fireEvent.input(screen.getByLabelText("At least"), { target: { value: "900000" } });
    await applied();
    await user.keyboard("{Escape}");
    expect(screen.getByText("No results with these filters")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Clear filters" }));
    await applied();

    expect(rowNames().length).toBeGreaterThan(0);
    expect(button().textContent).toBe("Filter");
    expect(document.activeElement).toBe(field());
  });

  it("combines with the query in one read of both, and says so when both find nothing", async () => {
    const { engine } = await mountMainWindow();
    const user = person();
    await user.type(field(), "queued");
    await answered();
    const reads = engine.queryReads.length;
    await user.click(button());
    await user.click(screen.getByRole("checkbox", { name: "Failed" }));
    await applied();

    expect(engine.queryReads.slice(reads)).toEqual([expect.objectContaining({ query: "queued", states: ["failed"] })]);

    expect(screen.getByText('No results for "queued" with these filters')).toBeTruthy();
    expect(screen.getByRole("button", { name: "Clear search" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Clear filters" })).toBeTruthy();
  });

  it("leaves ⌘F and ⌘K to the window while it is open", async () => {
    await mountMainWindow();
    await openPopover();
    expect(screen.getByRole("dialog", { name: "Filter downloads" })).toBeTruthy();

    fireEvent.keyDown(document.body, { key: "f", code: "KeyF", ctrlKey: true });
    expect(document.activeElement).toBe(field());
    fireEvent.keyDown(document.body, { key: "k", code: "KeyK", ctrlKey: true });
    await settleReads();

    expect(screen.getByRole("combobox")).toBeTruthy();
  });

  it("closes on Esc without touching the text the search field holds, and gives the button its focus", async () => {
    await mountMainWindow();
    const user = person();
    await user.type(field(), "report");
    await user.click(button());
    expect(screen.getByRole("dialog", { name: "Filter downloads" })).toBeTruthy();

    await user.keyboard("{Escape}");
    await settleReads();

    expect(screen.queryByRole("dialog", { name: "Filter downloads" })).toBeNull();
    expect(field().value).toBe("report");
    expect(document.activeElement).toBe(button());
  });

  it("closes only the list on Esc inside an open select, and the popover on the next", async () => {
    await mountMainWindow(SCENARIOS["search-filter"]);
    const user = await openPopover();
    await user.click(screen.getByRole("button", { name: /Size unit/ }));
    expect(screen.getByRole("listbox")).toBeTruthy();

    await user.keyboard("{Escape}");
    await settleReads();

    expect(screen.queryByRole("listbox")).toBeNull();
    expect(screen.getByRole("dialog", { name: "Filter downloads" })).toBeTruthy();
    await user.keyboard("{Escape}");
    await settleReads();
    expect(screen.queryByRole("dialog", { name: "Filter downloads" })).toBeNull();
  });

  it("closes when the pointer goes down outside it", async () => {
    await mountMainWindow();
    const user = await openPopover();
    expect(screen.getByRole("dialog", { name: "Filter downloads" })).toBeTruthy();

    await user.click(field());
    await settleReads();

    expect(screen.queryByRole("dialog", { name: "Filter downloads" })).toBeNull();
    expect(document.activeElement).toBe(field());
  });

  it("takes Tab through every field and out of the popover, which then closes with the focus on the page", async () => {
    await mountMainWindow(SCENARIOS["search-filter"]);
    const user = await openPopover();
    const popover = screen.getByRole("dialog", { name: "Filter downloads" });
    const stops: string[] = [labelOf(document.activeElement)];

    for (let count = 0; count < 40 && popover.isConnected; count += 1) {
      await user.tab();
      await settleReads();
      stops.push(labelOf(document.activeElement));
    }

    expect(stops.slice(0, 3)).toEqual(["Downloading", "Queued", "Waiting"]);
    expect(stops).toContain("Size unit");
    expect(popover.isConnected).toBe(false);
    expect(document.activeElement).not.toBe(document.body);
  });

  it("draws its icon at the icon size, and shows that it is expanded while the popover is open", async () => {
    await mountMainWindow();
    expect(button().querySelector("svg")?.getAttribute("width")).toBe("16");
    expect(button().getAttribute("aria-expanded")).toBe("false");
    expect(button().hasAttribute("data-expanded")).toBe(false);

    await openPopover();

    expect(button().getAttribute("aria-expanded")).toBe("true");
    expect(button().hasAttribute("data-expanded")).toBe(true);
  });

  it("puts the focus in the first field when Clear empties the fields and disables itself", async () => {
    await mountMainWindow();
    const user = await openPopover();
    await user.click(screen.getByRole("checkbox", { name: "Failed" }));
    const clear = screen.getByRole("button", { name: "Clear" });
    clear.focus();

    await user.keyboard("{Enter}");
    await applied();

    expect((clear as HTMLButtonElement).disabled).toBe(true);
    expect(labelOf(document.activeElement)).toBe("Downloading");
    expect(screen.getByRole("dialog", { name: "Filter downloads" }).contains(document.activeElement)).toBe(true);
  });
});
