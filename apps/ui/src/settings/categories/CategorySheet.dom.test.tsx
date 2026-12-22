import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { flush, isSheetOpen, listed, openCategories } from "../../testing/categoriesSection";

const extensionsField = () => screen.getByLabelText("Add to Extensions") as HTMLInputElement;

describe("Settings Categories: Enter in the sheet", () => {
  it("saves from the extensions field when it is empty", async () => {
    const { user, engine } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Name"), "x");
    extensionsField().focus();
    await user.keyboard("{Enter}");
    await flush();

    expect(isSheetOpen()).toBe(false);
    expect(listed("Your categories")[0]).toBe("Fontsx");
    expect((await engine.settingsGet())["categories.user"][0]?.name).toBe("Fontsx");
  });

  it("adds the typed extension instead, and does not save, when the field has text", async () => {
    const { user, engine } = await openCategories();
    const patch = vi.spyOn(engine, "settingsPatch");
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(extensionsField(), "ttc{Enter}");
    await flush();

    expect(screen.getByRole("button", { name: "Remove ttc" })).toBeTruthy();
    expect(isSheetOpen()).toBe(true);
    expect(patch).not.toHaveBeenCalled();
  });
});
