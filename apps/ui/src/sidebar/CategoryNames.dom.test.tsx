import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { DEFAULT_BUILTIN } from "../categories/list";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const labels = () => within(screen.getByRole("group", { name: "Categories" })).getAllByRole("button").map((button) => button.querySelector(".sidebar-label")?.textContent);
const item = (name: string) => within(screen.getByRole("group", { name: "Categories" })).getByRole("button", { name: new RegExp(`^${name}`) });
const title = () => document.querySelector(".job-list-title")?.textContent ?? "";
const rename = (id: string, name: string) => DEFAULT_BUILTIN.map((category) => (category.id === id ? { ...category, name } : category));

describe("a built-in category's name", () => {
  it("is the one the setting holds in the sidebar, the filter, the palette and the list title, and a person's category may then take the old name", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.categories);
    const user = person();

    await engine.settingsPatch({ "categories.builtin": rename("audio", "Sounds") });
    await settleReads();

    expect(labels()).toEqual(["Documents", "Archives", "Sounds", "Video", "Images", "Programs", "Disk images", "Other", "Fonts"]);
    await user.click(item("Sounds"));
    await redrawn();
    expect(title()).toContain("Sounds");
    await user.click(screen.getByRole("button", { name: /^All/ }));
    await user.click(screen.getByRole("button", { name: /^Filter/ }));
    await user.click(screen.getByRole("button", { name: /^Category/ }));
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toContain("Sounds");
    expect(screen.queryByRole("option", { name: "Audio" })).toBeNull();
    await user.keyboard("{Escape}{Escape}");
    await user.keyboard("{Control>}k{/Control}");
    await user.keyboard("Sounds");
    expect(screen.getByRole("option", { name: "Go to Sounds" })).toBeTruthy();

    await user.keyboard("{Escape}");
    await engine.settingsPatch({ "categories.user": [{ id: "audio-books", name: "Audio", extensions: ["m4b"] }] });
    await settleReads();

    expect(labels().slice(2, 3)).toEqual(["Sounds"]);
    expect(labels().filter((label) => label === "Audio")).toHaveLength(1);
    expect(item("Audio").getAttribute("data-view-key")).toBe("category:audio-books");
    expect(item("Sounds").getAttribute("data-view-key")).toBe("category:audio");
  });
});

describe("a long name in the sidebar", () => {
  it("is cut short by the item but shown whole as the item's tooltip, for a category and for a queue", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.categories);
    const longName = "Scanned receipts and invoices from the accountant, 2019 to 2026";

    await engine.settingsPatch({ "categories.user": [{ id: "receipts", name: longName, extensions: ["tif"] }] });
    await engine.queueCreate({ name: longName.replace("Scanned", "Queued"), maxActive: 3 });
    await settleReads();

    const label = (name: string) => screen.getByText(name, { selector: ".sidebar-label" });
    expect(label(longName).getAttribute("title")).toBe(longName);
    expect(label(longName.replace("Scanned", "Queued")).getAttribute("title")).toBe(longName.replace("Scanned", "Queued"));
    expect(label("Documents").getAttribute("title")).toBe("Documents");
  });
});
