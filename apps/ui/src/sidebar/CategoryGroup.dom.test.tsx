import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { SEARCH_DEBOUNCE_MS } from "../jobs/searchQuery";
import { FONTS } from "../preview/categoryJobs";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const group = () => screen.getByRole("group", { name: "Categories" });
const entries = () => within(group()).getAllByRole("button");
const entry = (name: string) => {
  const found = entries().find((button) => button.querySelector(".sidebar-label")?.textContent === name);
  return found ?? within(group()).getByRole("button", { name });
};
const rowNames = () => within(screen.queryByRole("grid", { name: "Downloads" }) ?? document.createElement("div")).queryAllByRole("row").slice(1).map((row) => row.querySelector(".file-name")?.textContent ?? "");
const title = () => document.querySelector(".job-list-title")?.textContent ?? "";
const answered = async () => {
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settleReads();
};
const mount = () => mountMainWindow(SCENARIOS.categories);

describe("the Categories group", () => {
  it("follows the queues, lists the built-in categories and then the person's, and counts each category's jobs", async () => {
    await mount();

    const groups = within(screen.getByRole("navigation", { name: "Views" })).getAllByRole("group").map((element) => element.getAttribute("aria-labelledby"));
    expect(groups).toEqual(["sidebar-states", "sidebar-queues", "sidebar-categories"]);
    expect(entries().map((button) => button.textContent)).toEqual(["Documents2", "Archives2", "Sounds2", "Video2", "Images2", "Programs2", "Disk images1", "Other1", "Fonts2", "Audio1"]);
  });

  it("shows only the category's jobs when it is chosen, marks it as the current view, and titles the list with it", async () => {
    await mount();
    const user = person();

    await user.click(entry("Sounds"));
    await redrawn();

    expect(rowNames().sort()).toEqual(["album.flac", "podcast-episode-12.mp3"]);
    expect(entry("Sounds").getAttribute("aria-current")).toBe("page");
    expect(title()).toContain("Sounds");
    expect(title()).toContain("· 2");
  });

  it("combines with a state filter and with a search, as a state or queue view does", async () => {
    await mount();
    const user = person();
    await user.click(entry("Video"));
    await user.click(screen.getByRole("button", { name: /^Filter/ }));

    await user.click(screen.getByRole("checkbox", { name: "Queued" }));
    await settleReads();

    expect(rowNames()).toEqual(["clip.mp4"]);
    await user.click(screen.getByRole("button", { name: "Clear" }));
    await user.keyboard("{Escape}");
    const field = screen.getByRole("searchbox", { name: "Search downloads" });
    await user.type(field, "setup");
    await answered();

    expect(rowNames()).toEqual([]);
    await user.clear(field);
    await user.type(field, "film");
    await answered();

    expect(rowNames()).toEqual(["film.mkv"]);
  });

  it("moves focus with the arrow keys, Home and End as the other groups do, and chooses with Enter", async () => {
    await mount();
    const user = person();
    entry("Documents").focus();
    expect(entry("Documents").tabIndex).toBe(-1);

    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(entry("Archives"));
    await user.keyboard("{End}");
    expect(document.activeElement).toBe(entry("Audio"));
    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(entry("Audio"));
    await user.keyboard("{ArrowUp}{ArrowUp}{Enter}");
    await redrawn();

    expect(entry("Other").getAttribute("aria-current")).toBe("page");
    expect(entry("Other").tabIndex).toBe(0);
    expect(rowNames()).toEqual(["README"]);
  });

  it("continues from the last queue to the first category", async () => {
    await mount();
    const user = person();
    within(screen.getByRole("group", { name: "Queues" })).getByRole("button", { name: /^Overnight/ }).focus();

    await user.keyboard("{ArrowDown}");

    expect(document.activeElement).toBe(entry("Documents"));
  });

  it("shows the person's categories as settings change them, with the name they have", async () => {
    const { engine } = await mount();

    await engine.settingsPatch({ "categories.user": [{ ...FONTS, name: "Typefaces" }, { id: "isos", name: "ISOs", extensions: ["iso"] }] });
    await settleReads();

    expect(entries().slice(8).map((button) => button.textContent)).toEqual(["Typefaces2", "ISOs0"]);
  });

  it("says an empty category has no downloads", async () => {
    const { engine } = await mount();
    await engine.settingsPatch({ "categories.user": [FONTS, { id: "isos", name: "ISOs", extensions: ["iso"] }] });
    await settleReads();

    await person().click(entry("ISOs"));
    await redrawn();

    expect(rowNames()).toEqual([]);
    expect(screen.getByText("No downloads in this category")).toBeTruthy();
  });

  it("falls back to All when the chosen category is removed, as a removed queue does", async () => {
    const { engine } = await mount();
    await person().click(entry("Fonts"));
    await redrawn();
    expect(rowNames().sort()).toEqual(["Inter.ttf", "Mono.otf"]);

    await engine.settingsPatch({ "categories.user": [] });
    await settleReads();
    await redrawn();

    expect(entries()).toHaveLength(8);
    expect(screen.getByRole("button", { name: /^All/ }).getAttribute("aria-current")).toBe("page");
    expect(title()).toContain("All");
    expect(rowNames()).toContain("film.mkv");
  });

  it("keeps a built-in category's view whatever the person's categories are", async () => {
    const { engine } = await mount();
    await person().click(entry("Sounds"));

    await engine.settingsPatch({ "categories.user": [] });
    await settleReads();

    expect(entry("Sounds").getAttribute("aria-current")).toBe("page");
  });
});
