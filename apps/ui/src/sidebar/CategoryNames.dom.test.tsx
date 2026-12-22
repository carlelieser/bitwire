import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settle, settleReads } from "../testing/user";

const labels = () => within(screen.getByRole("group", { name: "Categories" })).getAllByRole("button").map((button) => button.querySelector(".sidebar-label")?.textContent);
const item = (name: string) => within(screen.getByRole("group", { name: "Categories" })).getAllByRole("button").find((button) => button.querySelector(".sidebar-label")?.textContent === name) as HTMLElement;
const title = () => document.querySelector(".job-list-title")?.textContent ?? "";
const renamed = async (engine: FakeEngine, id: string, name: string) => (await engine.settingsGet())["categories.builtin"].map((category) => (category.id === id ? { ...category, name } : category));

async function openPalette(user: ReturnType<typeof person>) {
  await user.keyboard("{Control>}k{/Control}");
  settle();
}

/** What each of the four places that name a category shows for `name`: the sidebar row, the list's title, the filter's option, the palette's row. */
async function namesShown(user: ReturnType<typeof person>, name: string) {
  await user.click(item(name));
  await redrawn();
  const inTitle = title().includes(name);
  await user.click(screen.getByRole("button", { name: /^All/ }));
  await user.click(screen.getByRole("button", { name: /^Filter/ }));
  await user.click(screen.getByRole("button", { name: /^Category/ }));
  const inFilter = screen.queryAllByRole("option", { name }).length;
  await user.keyboard("{Escape}{Escape}");
  await openPalette(user);
  await user.keyboard(name);
  const inPalette = screen.queryAllByRole("option", { name: `Go to ${name}` }).length;
  await user.keyboard("{Escape}");
  return { inTitle, inFilter, inPalette };
}

describe("a built-in category's name", () => {
  it("is the one its setting holds, in the sidebar, the list title, the filter and the palette, beside a person's category that has the name it had", async () => {
    await mountMainWindow(SCENARIOS.categories);
    const user = person();

    expect(labels()).toEqual(["Documents", "Archives", "Sounds", "Video", "Images", "Programs", "Disk images", "Other", "Fonts", "Audio"]);
    expect(item("Sounds").getAttribute("data-view-key")).toBe("category:audio");
    expect(item("Audio").getAttribute("data-view-key")).toBe("category:audiobooks");
    expect(await namesShown(user, "Sounds")).toEqual({ inTitle: true, inFilter: 1, inPalette: 1 });
    expect(await namesShown(user, "Audio")).toEqual({ inTitle: true, inFilter: 1, inPalette: 1 });
  });

  it("changes in all four places when the setting changes, and a person's category may then take the old name", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.categories);
    const user = person();

    await engine.settingsPatch({ "categories.builtin": await renamed(engine, "video", "Films") });
    await settleReads();

    expect(labels().slice(2, 5)).toEqual(["Sounds", "Films", "Images"]);
    expect(await namesShown(user, "Films")).toEqual({ inTitle: true, inFilter: 1, inPalette: 1 });
    await engine.settingsPatch({ "categories.user": [{ id: "clips", name: "Video", extensions: ["gifv"] }] });
    await settleReads();

    expect(labels().filter((label) => label === "Video" || label === "Films")).toEqual(["Films", "Video"]);
    expect(item("Video").getAttribute("data-view-key")).toBe("category:clips");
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
