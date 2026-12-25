import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { describedBy } from "../../testing/described";
import { flush, isSheetOpen, openCategories } from "../../testing/categoriesSection";

const SAID = "This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.";

describe("the category sheet's folder picker giving a folder whose path isn't valid text (#617, P-146)", () => {
  it("says so under the Folder field, keeps the folder typed before, and keeps the sheet open until the field changes", async () => {
    const { user, chooseFolder } = await openCategories();
    chooseFolder.mockResolvedValueOnce({ kind: "not_unicode" });
    await user.click(screen.getByRole("button", { name: "Add category…" }));
    const folder = screen.getByLabelText("Folder") as HTMLInputElement;
    await user.type(folder, "/Volumes/Media/Comics");

    await user.click(screen.getByRole("button", { name: "Choose…" }));
    await flush();

    expect(describedBy(folder)).toContain(SAID);
    expect(folder.value).toBe("/Volumes/Media/Comics");
    expect(isSheetOpen()).toBe(true);

    await user.type(folder, "/x");
    expect(screen.queryByText(SAID)).toBeNull();
  });
});
