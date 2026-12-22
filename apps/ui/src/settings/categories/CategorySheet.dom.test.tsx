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

function runOn(platform: string): void {
  const spy = vi.spyOn(navigator, "platform", "get").mockReturnValue(platform);
  onTestFinished(() => spy.mockRestore());
}

describe("Settings Categories: a folder that is no full path where the engine runs", () => {
  it("is refused on the field as that, before anything is sent, when it is a drive path on macOS", async () => {
    runOn("MacIntel");
    const { user, engine } = await openCategories();
    const patch = vi.spyOn(engine, "settingsPatch");
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Folder"), "C:\\Media");

    expect(screen.getByText("Enter a full path.")).toBeTruthy();
    expect(screen.queryByText(/doesn't exist/)).toBeNull();
    expect(screen.getByLabelText("Folder").getAttribute("aria-invalid")).toBe("true");
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
    expect(patch).not.toHaveBeenCalled();
  });

  it("is taken on Windows, which the engine there reads as a full path", async () => {
    runOn("Win32");
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Folder"), "C:\\Media");

    expect(screen.queryByText("Enter a full path.")).toBeNull();
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(false);
  });
});
