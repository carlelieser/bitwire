import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { SEARCH_DEBOUNCE_MS } from "../jobs/searchQuery";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settle, settleReads } from "../testing/user";

const field = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const palette = () => screen.getByRole("combobox", { name: "Command palette" }) as HTMLInputElement;
const row = (label: string) => screen.queryByRole("option", { name: label });

async function openPaletteAndType(text: string) {
  const user = person();
  await user.keyboard("{Control>}k{/Control}");
  settle();
  await user.keyboard(text);
  return user;
}

describe("the palette's search row", () => {
  it("is the only row for text that finds nothing else, and a row for a command hides it", async () => {
    await mountMainWindow();
    await openPaletteAndType("zzqq");

    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual(["Search downloads for 'zzqq'"]);
    fireEvent.input(palette(), { target: { value: "pause" } });
    expect(row("Search downloads for 'pause'")).toBeNull();
  });

  it("announces no matches while the search row is all that is offered, and counts the results otherwise", async () => {
    await mountMainWindow();
    await openPaletteAndType("zzqq");
    const status = () => within(palette().parentElement as HTMLElement).getByRole("status").textContent;

    expect(status()).toBe("No matches");
    fireEvent.input(palette(), { target: { value: "pause" } });
    expect(status()).toMatch(/^\d+ results?$/);
  });

  it("fills the search field, focuses it, and reads the search, when Enter chooses it", async () => {
    await mountMainWindow();
    const user = await openPaletteAndType("  zzqq ");

    await user.keyboard("{Enter}");
    settle();
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    await settleReads();

    expect(screen.queryByRole("combobox")).toBeNull();
    expect(field().value).toBe("zzqq");
    expect(document.activeElement).toBe(field());
    expect(screen.getByText('No results for "zzqq"')).toBeTruthy();
  });

  it("fills the field while the engine is away, and the list is dimmed meanwhile", async () => {
    const drops = { ...SCENARIOS.all, connection: { kind: "drops", afterMs: 1_000, recoversOn: 1 } } as const;
    await mountMainWindow(drops);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(screen.getByRole("grid", { name: "Downloads" }).hasAttribute("data-dimmed")).toBe(true);
    const user = await openPaletteAndType("zzqq");

    await user.keyboard("{Enter}");
    settle();

    expect(screen.queryByRole("combobox")).toBeNull();
    expect(field().value).toBe("zzqq");
    expect(document.activeElement).toBe(field());
  });

  it("keeps the sidebar view it was in", async () => {
    await mountMainWindow();
    const user = person();
    await user.click(screen.getByRole("button", { name: /^Paused/ }));
    const view = () => document.querySelector("[aria-current='page']")?.textContent;
    const before = view();
    expect(before).toMatch(/^Paused/);
    await user.keyboard("{Control>}k{/Control}");
    settle();
    await user.keyboard("zzqq{Enter}");
    settle();

    expect(field().value).toBe("zzqq");
    expect(view()).toBe(before);
  });

  it("fills the field when clicked, replacing what it held", async () => {
    await mountMainWindow();
    const user = person();
    await user.type(field(), "old");
    await user.keyboard("{Control>}k{/Control}");
    settle();
    await user.keyboard("zzqq");

    await user.click(screen.getByRole("option", { name: "Search downloads for 'zzqq'" }));
    settle();

    expect(field().value).toBe("zzqq");
    expect(document.activeElement).toBe(field());
  });

  it("leaves the field alone, and gives focus back, when Esc closes the palette", async () => {
    await mountMainWindow();
    const user = person();
    const opener = screen.getByRole("button", { name: "Add" });
    opener.focus();
    await user.keyboard("{Control>}k{/Control}");
    settle();
    await user.keyboard("zzqq{Escape}");
    settle();

    expect(field().value).toBe("");
    expect(document.activeElement).toBe(opener);
  });

  it.each([
    ["the event says it composes", { isComposing: true }],
    ["the composition has ended but the key code is 229, as Safari delivers it", { isComposing: false, keyCode: 229 }],
  ])("does not run while an input method composes: Enter is its own, when %s", async (_case, init) => {
    await mountMainWindow();
    await openPaletteAndType("zzqq");

    fireEvent.keyDown(palette(), { key: "Enter", ...init });
    settle();

    expect(palette()).toBeTruthy();
    expect(field().value).toBe("");
  });
});
