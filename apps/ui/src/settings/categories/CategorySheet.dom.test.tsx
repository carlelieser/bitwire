import { screen } from "@solidjs/testing-library";
import { describe, expect, it, onTestFinished, vi } from "vitest";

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

describe("Settings Categories: a folder that is no full path is the engine's to say, by its rule", () => {
  it("is sent as typed, and refused under the field in the words of the rule", async () => {
    const { user, engine } = await openCategories();
    const patch = vi.spyOn(engine, "settingsPatch");
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Folder"), "Media/Anime");

    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(false);
    await user.click(screen.getByRole("button", { name: "Save" }));
    await flush();

    expect(patch).toHaveBeenCalledTimes(1);
    expect(screen.getByText("Enter a full folder path.")).toBeTruthy();
    expect(screen.getByLabelText("Folder").getAttribute("aria-invalid")).toBe("true");
  });

  it("does not hold a drive path back on a system where it is no full path: the engine there decides", async () => {
    const spy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    onTestFinished(() => spy.mockRestore());
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Folder"), "C:\\Media");

    expect(screen.queryByText("Enter a full folder path.")).toBeNull();
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("reads a folder that is a file as the folder that does not exist does", async () => {
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Folder"), "/Volumes/a-file");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await flush();

    expect(screen.getByText("Choose a folder that exists and that Bitwire can save to.")).toBeTruthy();
  });
});
