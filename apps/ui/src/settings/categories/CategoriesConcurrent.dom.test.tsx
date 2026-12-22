import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { flush, isSheetOpen, listed, openCategories } from "../../testing/categoriesSection";

const sheet = () => within(document.querySelector(".bw-sheet") as HTMLElement);
const FONTS = { id: "fonts", name: "Fonts", extensions: ["ttf", "otf", "woff2"] };

/** The engine answers each `settings.patch` only when told, in the order they came; `answer(0)` lets the first one through. */
function holdPatches(engine: Awaited<ReturnType<typeof openCategories>>["engine"]) {
  const real = engine.settingsPatch.bind(engine);
  const asked: Parameters<typeof real>[0][] = [];
  const answers: (() => void)[] = [];
  vi.spyOn(engine, "settingsPatch").mockImplementation((params) => {
    asked.push(params);
    return new Promise((resolve, reject) => answers.push(() => void real(params).then(resolve, reject)));
  });
  return { asked, answer: (index: number) => answers[index]?.() };
}

describe("Settings Categories: a category removed elsewhere while its sheet is open", () => {
  it("is not added back by Save, and the sheet says why", async () => {
    const { user, engine } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Anime" }));
    await engine.settingsPatch({ "categories.user": [FONTS] });
    await flush();
    const patch = vi.spyOn(engine, "settingsPatch");
    await user.type(screen.getByLabelText("Name"), "s");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await flush();

    expect(sheet().getByRole("alert").textContent).toBe("This category was removed elsewhere.");
    expect(isSheetOpen()).toBe(true);
    expect(patch).not.toHaveBeenCalled();
    expect((await engine.settingsGet())["categories.user"].map((entry) => entry.id)).toEqual(["fonts"]);
  });
});

describe("Settings Categories: a new category whose id the one before it takes", () => {
  it("is added under the next free id when its turn comes, and replaces nothing", async () => {
    const { user, engine } = await openCategories();
    const held = holdPatches(engine);
    for (const name of ["Comics", "Comics!"]) {
      await user.click(screen.getByRole("button", { name: "Add category…" }));
      await user.type(screen.getByLabelText("Name"), name);
      await user.click(screen.getByRole("button", { name: "Add" }));
      await flush();
      await user.keyboard("{Escape}");
    }
    held.answer(0);
    await flush();
    held.answer(1);
    await flush();

    expect((await engine.settingsGet())["categories.user"].map((entry) => entry.id)).toEqual(["fonts", "audiobooks", "anime", "comics", "comics-2"]);
  });
});

describe("Settings Categories: two changes of a list in a row", () => {
  it("sends the second only after the first is answered, and builds it from the list the first left", async () => {
    const { user, engine } = await openCategories();
    const held = holdPatches(engine);
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Name"), "x");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await flush();
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Remove Anime" }));
    await flush();
    await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remove" }));
    await flush();

    expect(held.asked).toHaveLength(1);
    held.answer(0);
    await flush();

    expect(held.asked).toHaveLength(2);
    expect(held.asked[1]?.["categories.user"]?.map((entry) => entry.name)).toEqual(["Fontsx", "Audio"]);
    held.answer(1);
    await flush();
    expect(listed("Your categories")).toEqual(["Fontsx", "Audio"]);
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });
});
