import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { flush, isSheetOpen, listed, live, openCategories } from "../../testing/categoriesSection";

const nameField = () => screen.getByLabelText("Name") as HTMLInputElement;
const tags = () => [...screen.getByRole("group", { name: "Extensions" }).querySelectorAll(".bw-tag span")].map((tag) => tag.textContent);

describe("Settings Categories: the lists", () => {
  it("shows every built-in category once with Edit and none with Remove, and the person's with both", async () => {
    await openCategories();

    expect(listed("Built-in categories")).toEqual(["Documents", "Archives", "Sounds", "Video", "Images", "Programs", "Disk images", "Other"]);
    expect(listed("Your categories")).toEqual(["Fonts", "Audio", "Anime"]);
    expect(screen.getAllByRole("button", { name: /^Edit / })).toHaveLength(11);
    expect(screen.getAllByRole("button", { name: /^Remove / }).map((button) => button.getAttribute("aria-label"))).toEqual(["Remove Fonts", "Remove Audio", "Remove Anime"]);
  });

  it("shows each category's extensions and folder", async () => {
    await openCategories();
    const anime = screen.getByRole("button", { name: "Edit Anime" }).closest("li");

    expect(within(anime as HTMLElement).getByText("/Volumes/Media/Anime")).toBeTruthy();
    expect(within(anime as HTMLElement).getByText("mkv")).toBeTruthy();
  });
});

describe("Settings Categories: add", () => {
  it("adds a category from the keyboard, and the rest of the window reads it from the shared list at once", async () => {
    const { user, engine } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Add category…" }));
    await user.type(nameField(), "Comics");
    await user.keyboard("{Tab}.CBZ{Enter}cbr{Enter}");
    await user.keyboard("{Tab}{Enter}");
    await flush();

    expect(listed("Your categories")).toEqual(["Fonts", "Audio", "Anime", "Comics"]);
    expect(live()).toContain("Comics");
    expect((await engine.settingsGet())["categories.user"].at(-1)).toEqual({ id: "comics", name: "Comics", extensions: ["cbz", "cbr"] });
    expect(isSheetOpen()).toBe(false);
  });

});

describe("Settings Categories: edit", () => {
  it("renames a built-in category, which every window then shows", async () => {
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Documents" }));
    await user.clear(nameField());
    await user.type(nameField(), "Papers{Enter}");
    await flush();

    expect(listed("Built-in categories")[0]).toBe("Papers");
    expect(live()[0]).toBe("Papers");
  });

  it("changes the extensions by adding one and removing one, and keeps the others in order", async () => {
    const { user, engine } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    expect(tags()).toEqual(["ttf", "otf", "woff2"]);
    await user.click(screen.getByRole("button", { name: "Remove ttf" }));
    await user.type(screen.getByLabelText("Add to Extensions"), ".OTC{Enter}");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await flush();

    expect((await engine.settingsGet())["categories.user"][0]).toEqual({ id: "fonts", name: "Fonts", extensions: ["otf", "woff2", "otc"] });
  });

  it("leaves a word that is no extension out and says so under the field", async () => {
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Add to Extensions"), "a-b{Enter}");

    expect(tags()).toEqual(["ttf", "otf", "woff2"]);
    expect(screen.getByText(`"a-b" isn't a file extension. Use letters and digits, up to 16.`)).toBeTruthy();
  });

  it("says an extension another category lists, which the engine allows", async () => {
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Add to Extensions"), "mp4{Enter}");

    expect(screen.getByText(/^Also listed by Video \(mp4\)/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(false);
  });

  it("closes with Escape and changes nothing", async () => {
    const { user, engine } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Documents" }));
    await user.type(nameField(), "X");
    await user.keyboard("{Escape}");
    await flush();

    expect(isSheetOpen()).toBe(false);
    expect(listed("Built-in categories")[0]).toBe("Documents");
    expect((await engine.settingsGet())["categories.builtin"][0]?.name).toBe("Documents");
  });
});

describe("Settings Categories: restore built-in categories", () => {
  it("puts the built-in ones back as Bitwire has them and keeps the person's", async () => {
    const { user, engine } = await openCategories();
    await engine.settingsPatch({ "categories.user": [{ id: "fonts", name: "Fonts", extensions: ["ttf"] }, { id: "podcasts", name: "Podcasts", extensions: [] }] });
    await flush();
    await user.click(screen.getByRole("button", { name: "Restore built-in categories" }));
    await user.click(screen.getByRole("button", { name: "Restore" }));
    await flush();

    expect(listed("Built-in categories")[2]).toBe("Audio");
    expect(listed("Your categories")).toEqual(["Fonts", "Podcasts"]);
  });
});

describe("Settings General: sort into category folders", () => {
  it("is switched by keyboard, and the rest of the window follows", async () => {
    const { user, engine } = await openCategories();
    const toggle = screen.getByRole("switch", { name: "Sort into category folders" }) as HTMLInputElement;
    expect(toggle.checked).toBe(true);
    toggle.focus();
    await user.keyboard(" ");
    await flush();

    expect(toggle.checked).toBe(false);
    expect((await engine.settingsGet())["storage.sort_by_category"]).toBe(false);
    expect(screen.getByText("Not sorting")).toBeTruthy();
  });

  it("cannot be switched when a flag fixes it, and says so", async () => {
    await openCategories("category-settings-locked");

    expect((screen.getByRole("switch", { name: "Sort into category folders" }) as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByText("Set by the --set flag the engine started with.")).toBeTruthy();
  });
});
