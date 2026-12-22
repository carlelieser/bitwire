import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { refused } from "../../preview/refusals";
import { flush, listed, openCategories } from "../../testing/categoriesSection";

const dialog = () => within(screen.getByRole("alertdialog"));
const confirm = () => dialog().getByRole("button", { name: "Restore" }) as HTMLButtonElement;

describe("Settings Categories: restoring the built-in categories while one of the person's has a built-in name", () => {
  it("says which of the person's categories to rename first, and cannot be confirmed", async () => {
    const { user, engine } = await openCategories();
    const reset = vi.spyOn(engine, "settingsReset");

    await user.click(screen.getByRole("button", { name: "Restore built-in categories" }));

    expect(dialog().getByText("Restore unavailable until you rename Audio in Your categories: it has the name of a built-in category this would restore.")).toBeTruthy();
    expect(confirm().disabled).toBe(true);
    await user.click(confirm());
    expect(reset).not.toHaveBeenCalled();
    expect(listed("Built-in categories")[2]).toBe("Sounds");
  });

  it("is available once that category is renamed", async () => {
    const { user, engine } = await openCategories();
    await engine.settingsPatch({ "categories.user": [{ id: "podcasts", name: "Podcasts", extensions: [] }] });
    await flush();

    await user.click(screen.getByRole("button", { name: "Restore built-in categories" }));

    expect(confirm().disabled).toBe(false);
  });

  it("says the list cannot be changed here, and who fixes it, when something fixes the person's list", async () => {
    const { user } = await openCategories("category-settings-user-locked");

    await user.click(screen.getByRole("button", { name: "Restore built-in categories" }));

    expect(dialog().getByText("Restore unavailable: Audio in Your categories has the name of a built-in category this would restore, and that list can't be changed here. Set by your organization's policy.")).toBeTruthy();
    expect(confirm().disabled).toBe(true);
  });

  it("says the same for the section's Restore defaults when the person's list is fixed, and sends nothing", async () => {
    const { user, engine } = await openCategories("category-settings-user-locked");
    const reset = vi.spyOn(engine, "settingsReset");

    await user.click(screen.getByRole("button", { name: "Restore defaults" }));

    expect(dialog().getByText(/^Restore unavailable: Audio in Your categories has the name/)).toBeTruthy();
    expect(confirm().disabled).toBe(true);
    expect(reset).not.toHaveBeenCalled();
  });

  it("restores the section's defaults when the person's list is not fixed, which empties it", async () => {
    const { user } = await openCategories();

    await user.click(screen.getByRole("button", { name: "Restore defaults" }));
    expect(dialog().getByText("Your changes in this section will be lost.")).toBeTruthy();
    await user.click(confirm());
    await flush();

    expect(listed("Built-in categories")[2]).toBe("Audio");
    expect(screen.getByText("None yet.")).toBeTruthy();
  });
});

describe("Settings Categories: a restore the engine still refuses", () => {
  const collision = () => refused({ kind: "invalid_input", field: "categories.user", path: "categories.user[0].name" }, "categories.user[0].name Reason With The Engine's Casing");

  it("is worded in the dialog from the data, naming the category, and the dialog stays", async () => {
    const { user, engine } = await openCategories();
    await engine.settingsPatch({ "categories.user": [{ id: "podcasts", name: "Podcasts", extensions: [] }] });
    await flush();
    vi.spyOn(engine, "settingsReset").mockRejectedValueOnce(collision());

    await user.click(screen.getByRole("button", { name: "Restore built-in categories" }));
    await user.click(confirm());
    await flush();

    expect(dialog().getByRole("alert").textContent).toBe("Nothing was restored. Podcasts in Your categories has the name of a built-in category. Rename it first.");
    expect(screen.queryByText(/Reason With The Engine/)).toBeNull();
  });

  it("is worded from the data for the section's Restore defaults too", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "settingsReset").mockRejectedValueOnce(collision());

    await user.click(screen.getByRole("button", { name: "Restore defaults" }));
    await user.click(confirm());
    await flush();

    expect(screen.getByRole("alert").textContent).toBe("Nothing was restored. Fonts in Your categories has the name of a built-in category. Rename it first.");
    expect(screen.queryByText(/Reason With The Engine/)).toBeNull();
  });
});
