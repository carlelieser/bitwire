import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { withLockedUserCategories } from "../../preview/categorySettings";
import { SCENARIOS } from "../../preview/scenario";
import { flush, isSheetOpen, openCategories } from "../../testing/categoriesSection";

const sheet = () => within(document.querySelector(".bw-sheet") as HTMLElement);
const tags = () => [...screen.getByRole("group", { name: "Extensions" }).querySelectorAll(".bw-tag span")].map((tag) => tag.textContent);

describe("Settings Categories: a category of a list that is fixed", () => {
  it("opens to be read, with every extension and no Save, and the engine is never asked", async () => {
    const { user, engine } = await openCategories("category-settings-locked");
    const patch = vi.spyOn(engine, "settingsPatch");

    await user.click(screen.getByRole("button", { name: "View Documents" }));

    expect(sheet().getByText("View Documents")).toBeTruthy();
    expect(tags()).toHaveLength(21);
    expect(sheet().getByText("Set by the BITWIRE_CATEGORIES_BUILTIN variable. Its categories can be read here, not changed.")).toBeTruthy();
    expect(sheet().queryByText(/Press Enter or a comma to add/)).toBeNull();
    expect(sheet().queryByRole("button", { name: "Save" })).toBeNull();
    expect(sheet().queryByRole("button", { name: "Cancel" })).toBeNull();
    expect((screen.getByLabelText("Name") as HTMLInputElement).readOnly).toBe(true);
    expect((screen.getByLabelText("Folder") as HTMLInputElement).readOnly).toBe(true);
    expect((sheet().getByRole("button", { name: "Choose…" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByLabelText("Add to Extensions") as HTMLInputElement).disabled).toBe(true);

    screen.getByLabelText("Name").focus();
    await user.keyboard("{Enter}");
    await flush();
    expect(patch).not.toHaveBeenCalled();
    expect(isSheetOpen()).toBe(true);
  });

  it("closes with Close, and again with Escape, and the list stays as it was", async () => {
    const { user } = await openCategories("category-settings-locked");

    await user.click(screen.getByRole("button", { name: "View Fonts" }));
    await user.click(sheet().getByRole("button", { name: "Close" }));
    expect(isSheetOpen()).toBe(false);
    await user.click(screen.getByRole("button", { name: "View Fonts" }));
    await user.keyboard("{Escape}");

    expect(isSheetOpen()).toBe(false);
  });

  it("is still edited, not viewed, in the list that nothing fixes", async () => {
    await openCategories("category-settings-user-locked");

    expect(screen.getByRole("button", { name: "Edit Documents" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "View Fonts" })).toBeTruthy();
  });
});

describe("Settings Categories: the most of the person's own, in a list that is fixed", () => {
  it("says who fixes the list as well as the limit", async () => {
    const many = Array.from({ length: 64 }, (_, count) => ({ id: `c${count}`, name: `Category ${count}` }));
    await openCategories({ ...SCENARIOS["category-settings-user-locked"], settings: () => ({ ...withLockedUserCategories(), "categories.user": many }) });

    expect(screen.getByText("There can be at most 64. Set by your organization's policy.")).toBeTruthy();
  });
});
