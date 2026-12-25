import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { refused } from "../../preview/refusals";
import { flush, isSheetOpen, listed, openCategories } from "../../testing/categoriesSection";

const sheet = () => within(document.querySelector(".bw-sheet") as HTMLElement);
const question = () => within(screen.getByRole("alertdialog"));
const animeFolder = () => refused({ kind: "invalid_input", field: "categories.user", path: "categories.user[2].folder" }, "categories.user[2].folder Reason With The Engine's Casing");
const FOLDER_TEXT = "The folder of Anime doesn't exist, or Bitwire can't write to it.";

describe("Settings Categories: a refusal about another category than the one in the open sheet", () => {
  it("is announced inside the sheet, naming that category and the way out, from the data", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(animeFolder());
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Name"), "s");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await flush();

    expect(sheet().getByRole("alert").textContent).toBe(`Nothing was saved. ${FOLDER_TEXT} Close this sheet and fix it in its row.`);
    expect(screen.queryByText(/Reason With The Engine/)).toBeNull();
    expect(isSheetOpen()).toBe(true);
  });

  it("stays on that category's row when the sheet is closed, until something changes", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(animeFolder());
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Name"), "s");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await flush();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await flush();

    const anime = screen.getByRole("button", { name: "Edit Anime" }).closest("li") as HTMLElement;
    expect(within(anime).getByRole("alert").textContent).toBe("Choose a folder that exists and that Bitwire can save to.");
  });

  it("names nothing when the refusal is about the category being edited, which has its field", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(refused({ kind: "invalid_input", field: "categories.user", path: "categories.user[0].folder" }, "x"));
    await user.click(screen.getByRole("button", { name: "Edit Fonts" }));
    await user.type(screen.getByLabelText("Folder"), "/Volumes/Fonts");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await flush();

    expect(screen.queryByText(/Nothing was saved/)).toBeNull();
    expect(screen.getByLabelText("Folder").getAttribute("aria-invalid")).toBe("true");
  });
});

describe("Settings Categories: a removal the engine refuses", () => {
  it("says in the dialog, as an alert, that the removal did not happen and why, naming the category the engine named", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(refused({ kind: "invalid_input", field: "categories.user", path: "categories.user[1].folder" }, "x"));
    await user.click(screen.getByRole("button", { name: "Remove Fonts" }));
    await flush();
    await user.click(question().getByRole("button", { name: "Remove" }));
    await flush();

    expect(question().getByRole("alert").textContent).toBe(`Fonts was not removed. ${FOLDER_TEXT}`);
    expect(listed("Your categories")).toContain("Fonts");
  });

  it("says who fixes the list when it was locked after the window read it, and closes on a removal that succeeds", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(refused({ kind: "invalid_input", locked: { key: "categories.user", layer: "policy" } }, "categories.user is set by /etc/x"));
    await user.click(screen.getByRole("button", { name: "Remove Fonts" }));
    await flush();
    await user.click(question().getByRole("button", { name: "Remove" }));
    await flush();
    expect(question().getByRole("alert").textContent).toBe("Fonts was not removed. Set by your organization's policy.");

    await user.click(question().getByRole("button", { name: "Remove" }));
    await flush();

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(listed("Your categories")).toEqual(["Audio", "Anime"]);
  });
});
