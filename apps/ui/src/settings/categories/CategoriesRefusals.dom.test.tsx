import { fireEvent, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { refused } from "../../preview/refusals";
import { flush, isSheetOpen, listed, live, openCategories } from "../../testing/categoriesSection";

const nameField = () => screen.getByLabelText("Name") as HTMLInputElement;
const folderField = () => screen.getByLabelText("Folder") as HTMLInputElement;
const saveButton = () => screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;

describe("Settings Categories: remove", () => {
  it("says how many downloads go back to the rules, and removes the category once confirmed", async () => {
    const { user, engine } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Remove Fonts" }));
    await flush();

    expect(screen.getByText("Remove Fonts?")).toBeTruthy();
    expect(screen.getByText("2 downloads in it will go to the category their names give them. A category you chose by hand for them is forgotten. Files already saved stay where they are; those not yet started that sorting put in its folder go to the folder of the category they get.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Remove" }));
    await flush();

    expect(listed("Your categories")).toEqual(["Audio", "Anime"]);
    expect(live()).not.toContain("Fonts");
    const jobs = (await engine.jobList({})).jobs;
    expect(jobs.filter((job) => job.category === "fonts")).toEqual([]);
    expect(jobs.filter((job) => ["Inter.ttf", "Mono.otf"].includes(job.name)).map((job) => job.category)).toEqual(["other", "other"]);
  });

  it("says in the singular what goes back to the rules when only one download is in the category", async () => {
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Remove Audio" }));
    await flush();

    expect(screen.getByText("1 download in it will go to the category its name gives it. A category you chose by hand for it is forgotten. A file already saved stays where it is; if it hasn't started and sorting put it in this folder, it goes to the folder of the category it gets.")).toBeTruthy();
  });

  it("keeps the category when the person keeps it", async () => {
    const { user, engine } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Remove Fonts" }));
    await flush();
    await user.click(screen.getByRole("button", { name: "Keep" }));
    await flush();

    expect(listed("Your categories")).toContain("Fonts");
    expect((await engine.settingsGet())["categories.user"]).toHaveLength(3);
  });

  it("says no downloads are in a category that has none", async () => {
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Remove Anime" }));
    await flush();

    expect(screen.getByText("No downloads are in it.")).toBeTruthy();
  });

  it("says on the row why the downloads could not be counted, and opens no question", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "jobList").mockRejectedValueOnce(new Error("The engine connection closed: gone."));
    await user.click(screen.getByRole("button", { name: "Remove Fonts" }));
    await flush();

    expect(screen.queryByText("Remove Fonts?")).toBeNull();
    expect(screen.getByText("The engine connection closed: gone.")).toBeTruthy();
  });
});

describe("Settings Categories: what the window refuses before it sends", () => {
  it("says a name another category has under the name field, and sends nothing", async () => {
    const { user, engine } = await openCategories();
    const patch = vi.spyOn(engine, "settingsPatch");
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.clear(nameField());
    await user.type(nameField(), "video{Enter}");

    expect(screen.getByRole("alert").textContent).toBe("A category named Video already exists.");
    expect(nameField().getAttribute("aria-invalid")).toBe("true");
    expect(folderField().getAttribute("aria-invalid")).toBe("false");
    expect(saveButton().disabled).toBe(true);
    expect(patch).not.toHaveBeenCalled();
  });

  it("names the existing category as the sidebar shows it, not as typed: a renamed built-in by its new name, in its own case", async () => {
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.clear(nameField());
    await user.type(nameField(), "sOUNDS");

    expect(screen.getByRole("alert").textContent).toBe("A category named Sounds already exists.");
  });
});

describe("Settings Categories: what the engine refuses", () => {
  it("says a folder it cannot use under the folder field of that category, and keeps the sheet open with what was typed", async () => {
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(folderField(), "/Volumes/missing");
    await user.click(saveButton());
    await flush();

    expect(screen.getByText("Choose a folder that exists and that Bitwire can save to.")).toBeTruthy();
    expect(folderField().getAttribute("aria-invalid")).toBe("true");
    expect(folderField().value).toBe("/Volumes/missing");
    expect(nameField().getAttribute("aria-invalid")).toBe("false");
    expect(listed("Your categories")).toEqual(["Fonts", "Audio", "Anime"]);
  });

  it("clears the refusal when the field changes, and a later save goes through", async () => {
    const { user, engine } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(folderField(), "/Volumes/read-only");
    await user.click(saveButton());
    await flush();
    expect(screen.getByText("Choose a folder that exists and that Bitwire can save to.")).toBeTruthy();
    await user.clear(folderField());
    await user.type(folderField(), "/Volumes/Fonts");
    expect(screen.queryByText("Choose a folder that exists and that Bitwire can save to.")).toBeNull();
    await user.click(saveButton());
    await flush();

    expect(isSheetOpen()).toBe(false);
    expect((await engine.settingsGet())["categories.user"][0]?.folder).toBe("/Volumes/Fonts");
  });

  it("words a refusal at the name of the category at the index in the path, from the data and not the message", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(refused({ kind: "invalid_input", field: "categories.user", path: "categories.user[1].name" }, "categories.user[1].name Reason With The Engine's Casing"));
    await user.click(screen.getByRole("button", { name: "Edit Audio" }));
    await user.type(nameField(), "s");
    await user.click(saveButton());
    await flush();

    expect(screen.getByText(/^The engine didn't accept this name/)).toBeTruthy();
    expect(screen.queryByText(/Reason With The Engine/)).toBeNull();
    expect(nameField().getAttribute("aria-invalid")).toBe("true");
  });

  it("says a refusal about another category on that category's row, with the sheet still open", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(refused({ kind: "invalid_input", field: "categories.user", path: "categories.user[0].name" }, "x"));
    await user.click(screen.getByRole("button", { name: "Edit Documents" }));
    await user.type(nameField(), "s");
    await user.click(saveButton());
    await flush();

    const fonts = screen.getByRole("button", { name: "Edit Fonts", hidden: true }).closest("li") as HTMLElement;
    expect(fonts.textContent).toContain("The engine didn't accept this name");
    expect(isSheetOpen()).toBe(true);
  });

});

describe("Settings Categories: the most of the person's own", () => {
  it("disables Add at 64 and says why", async () => {
    const { engine } = await openCategories();
    const many = Array.from({ length: 64 }, (_, count) => ({ id: `c${count}`, name: `Category ${count}` }));
    await engine.settingsPatch({ "categories.user": many });
    await flush();

    expect((screen.getByRole("button", { name: "Add category…" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText("There can be at most 64.")).toBeTruthy();
  });
});

describe("Settings Categories: a list that a variable, a flag, or the policy fixes", () => {
  it("cannot be changed, and says who fixes each list", async () => {
    const { user, engine } = await openCategories("category-settings-locked");
    const patch = vi.spyOn(engine, "settingsPatch");

    expect(screen.getByText("Set by the BITWIRE_CATEGORIES_BUILTIN variable.")).toBeTruthy();
    expect(screen.getByText("Set by your organization's policy.")).toBeTruthy();
    const buttons = screen.getAllByRole("button").filter((button) => !/^View |^Restore defaults$/.test(button.getAttribute("aria-label") ?? button.textContent ?? ""));
    expect(buttons.map((button) => button.textContent)).toEqual(["Restore built-in categories", "Remove", "Remove", "Remove", "Add category…"]);
    expect(buttons.every((button) => (button as HTMLButtonElement).disabled)).toBe(true);
    await user.click(screen.getByRole("button", { name: "Remove Fonts" }));
    await user.click(screen.getByRole("button", { name: "Add category…" }));
    expect(isSheetOpen()).toBe(false);
    expect(patch).not.toHaveBeenCalled();
  });

  it("says who fixes a list that was locked after the window read it, in the layer's words", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(refused({ kind: "invalid_input", locked: { key: "categories.user", layer: "policy" } }, "categories.user is set by /etc/x"));
    await user.click(screen.getByRole("button", { name: "Add category…" }));
    await user.type(nameField(), "Comics");
    await user.click(screen.getByRole("button", { name: "Add" }));
    await flush();

    expect(screen.getAllByText("Set by your organization's policy.")).toHaveLength(2);
    expect(screen.queryByText(/is set by \/etc/)).toBeNull();
  });
});

describe("Settings Categories: under an input method", () => {
  it("submits the name on an ordinary Enter and not on the Enter that ends a composition", async () => {
    const { user, engine } = await openCategories();
    const patch = vi.spyOn(engine, "settingsPatch");
    await user.click(screen.getByRole("button", { name: "Add category…" }));
    await user.type(nameField(), "Comics");

    fireEvent.keyDown(nameField(), { key: "Enter", isComposing: true });
    fireEvent.keyDown(nameField(), { key: "Enter", keyCode: 229 });
    await flush();
    expect(patch).not.toHaveBeenCalled();

    fireEvent.keyDown(nameField(), { key: "Enter" });
    await flush();
    expect(patch).toHaveBeenCalledTimes(1);
  });

  it("adds an extension on an ordinary Enter and not on the Enter that ends a composition", async () => {
    const { user } = await openCategories();
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    const field = screen.getByLabelText("Add to Extensions") as HTMLInputElement;
    await user.type(field, "ttc");

    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    fireEvent.keyDown(field, { key: "Enter", keyCode: 229 });
    expect(screen.queryByRole("button", { name: "Remove ttc" })).toBeNull();

    fireEvent.keyDown(field, { key: "Enter" });
    expect(screen.getByRole("button", { name: "Remove ttc" })).toBeTruthy();
  });
});
