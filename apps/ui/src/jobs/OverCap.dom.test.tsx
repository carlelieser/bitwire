import { fireEvent, screen, within } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { toasts } from "../components/toasts";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const NOTE = "Select at most 1,000 downloads for these.";
const TOAST = "Select at most 1,000 downloads for this.";
beforeEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

const messages = () => toasts.items.map((toast) => toast.message);

/** The window with more than 1,000 downloads selected, as ⌘/Ctrl+A makes it. */
async function selectedAll(prepare?: () => void) {
  await mountMainWindow(SCENARIOS["many-jobs"], prepare);
  const user = person();
  const first = screen.getAllByRole("row")[1] as HTMLElement;
  await user.click(first);
  await user.keyboard("{Control>}a{/Control}");
  await settleReads();
  return { user, first };
}

describe("the context menu of more than 1,000 selected downloads", () => {
  it("keeps the five actions together, followed by one line that can't be chosen", async () => {
    const { first } = await selectedAll();
    fireEvent.contextMenu(first);

    const menu = screen.getByRole("menu", { name: "Download actions" });
    const notes = within(menu).getAllByText(NOTE);
    expect(notes).toHaveLength(1);
    expect(notes[0]?.getAttribute("role")).toBeNull();
    const unavailable = within(menu).getAllByRole("menuitem").filter((item) => item.getAttribute("aria-disabled") === "true");
    expect(unavailable.map((item) => item.textContent)).toEqual(["Re-download", "Open", "Reveal", "Copy URL", "Edit…"]);
    expect(notes[0]?.previousElementSibling?.textContent).toBe("Edit…");
  });

  it("makes each disabled item focusable, and described by that line", async () => {
    const { first } = await selectedAll();
    fireEvent.contextMenu(first);

    const menu = screen.getByRole("menu", { name: "Download actions" });
    const note = within(menu).getByText(NOTE);
    for (const name of ["Re-download", "Open", "Reveal", "Copy URL", "Edit…"]) {
      const item = within(menu).getByRole("menuitem", { name });
      expect(item.getAttribute("aria-disabled")).toBe("true");
      expect(item.getAttribute("aria-describedby")).toBe(note.id);
      item.focus();
      expect(document.activeElement).toBe(item);
    }
  });

  it("is reached with the arrow keys, and Enter on a disabled item does nothing", async () => {
    const { user, first } = await selectedAll();
    fireEvent.contextMenu(first);
    const menu = screen.getByRole("menu", { name: "Download actions" });
    const edit = within(menu).getByRole("menuitem", { name: "Edit…" });

    for (let step = 0; step < 20 && document.activeElement !== edit; step += 1) {
      await user.keyboard("{ArrowDown}");
    }
    expect(document.activeElement).toBe(edit);
    await user.keyboard("{Enter}");
    await settleReads();

    expect(screen.queryByText(/^Edit \d* ?downloads?$/)).toBeNull();
    expect(messages()).toEqual([]);
    expect(screen.queryByRole("menu", { name: "Download actions" })).not.toBeNull();
  });

  it("does nothing when a disabled item is activated, and the menu stays", async () => {
    const { user, first } = await selectedAll();
    fireEvent.contextMenu(first);
    const menu = screen.getByRole("menu", { name: "Download actions" });

    await user.click(within(menu).getByRole("menuitem", { name: "Edit…" }));
    await settleReads();

    expect(screen.queryByText(/^Edit \d* ?downloads?$/)).toBeNull();
    expect(messages()).toEqual([]);
    expect(screen.queryByRole("menu", { name: "Download actions" })).not.toBeNull();
  });
});

describe("the multi-selection pane of more than 1,000 selected downloads", () => {
  it("shows the same line under its actions, and describes Re-download by it", async () => {
    await selectedAll();

    const note = screen.getByText(NOTE);
    expect(screen.getAllByText(NOTE)).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Re-download" }).getAttribute("aria-describedby")).toBe(note.id);
  });
});

describe("the shortcuts of more than 1,000 selected downloads", () => {
  it.each([
    ["Edit…", "{Control>}e{/Control}"],
    ["Copy URL", "{Control>}c{/Control}"],
    ["Reveal", "{Control>}r{/Control}"],
  ])("show the toast for %s", async (_name, keys) => {
    const { user } = await selectedAll();
    await user.keyboard(keys);

    expect(messages()).toEqual([TOAST]);
  });

  it("show the toast for Enter, which would open the files", async () => {
    const { user } = await selectedAll(() => localStorage.setItem("sidebar-view", "state:completed"));
    await user.keyboard("{Enter}");

    expect(messages()).toEqual([TOAST]);
  });
});

describe("the Edit shortcut while the engine is away", () => {
  it("shows no toast about the size, since Edit is not available", async () => {
    await mountMainWindow({ ...SCENARIOS["many-jobs"], connection: { kind: "drops", afterMs: 1000 } });
    const user = person();
    await user.click(screen.getAllByRole("row")[1] as HTMLElement);
    await user.keyboard("{Control>}a{/Control}");
    await vi.advanceTimersByTimeAsync(1500);
    await settleReads();

    await user.keyboard("{Control>}e{/Control}");

    expect(messages()).toEqual([]);
  });
});
