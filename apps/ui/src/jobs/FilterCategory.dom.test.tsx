import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { FONTS } from "../preview/categoryJobs";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const button = () => screen.getByRole("button", { name: /^Filter/ });
const control = () => screen.getByRole("button", { name: /^Category/ });
const rowNames = () => within(screen.queryByRole("grid", { name: "Downloads" }) ?? document.createElement("div")).queryAllByRole("row").slice(1).map((row) => row.querySelector(".file-name")?.textContent ?? "");
const title = () => document.querySelector(".job-list-title .count")?.textContent ?? "";
const sidebarItem = (name: string) => within(screen.getByRole("group", { name: "Categories" })).getAllByRole("button").find((item) => item.querySelector(".sidebar-label")?.textContent === name) as HTMLElement;
const options = () => screen.getAllByRole("option").map((option) => option.textContent);

async function open() {
  const mounted = await mountMainWindow(SCENARIOS.categories);
  const user = person();
  await user.click(button());
  return { ...mounted, user };
}

describe("the Filter popover's category control", () => {
  it("offers any category, the built-in ones, and the person's, by the names the sidebar shows", async () => {
    const { user } = await open();

    await user.click(control());

    expect(options()).toEqual(["Any category", "Documents", "Archives", "Sounds", "Video", "Images", "Programs", "Disk images", "Other", "Fonts", "Audio"]);
  });

  it("lists only the category's jobs at once from the keyboard, reading nothing, counts it on the button, and clears it", async () => {
    const { engine, user } = await open();
    control().focus();

    await user.keyboard("{Enter}");
    await user.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{Enter}");
    await settleReads();

    expect(button().textContent).toBe("Filter · 1");
    expect(control().textContent).toContain("Sounds");
    expect(rowNames().sort()).toEqual(["album.flac", "podcast-episode-12.mp3"]);
    expect(engine.queryReads).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Clear" }));
    await settleReads();

    expect(button().textContent).toBe("Filter");
    expect(title()).toBe("· 17");
  });

  it("counts once with the state filter, and narrows to the jobs that match both", async () => {
    const { user } = await open();

    await user.click(control());
    await user.click(screen.getByRole("option", { name: "Fonts" }));
    await user.click(screen.getByRole("checkbox", { name: "Paused" }));
    await settleReads();

    expect(button().textContent).toBe("Filter · 2");
    expect(rowNames()).toEqual(["Mono.otf"]);
  });

  it("is not shown in a category view, and is shown again in All", async () => {
    const { user } = await open();
    await user.keyboard("{Escape}");
    await user.click(sidebarItem("Video"));
    await user.click(button());

    expect(screen.getByRole("dialog", { name: "Filter downloads" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Category/ })).toBeNull();
    expect(screen.getByRole("group", { name: "State" })).toBeTruthy();
    await user.keyboard("{Escape}");
    await user.click(screen.getAllByRole("button", { name: /^All/ })[0] as HTMLElement);
    await user.click(button());

    expect(control()).toBeTruthy();
  });

  it("drops a category set before a category view is chosen, as the view is the category, and the view lists all its jobs", async () => {
    const { user } = await open();
    await user.click(control());
    await user.click(screen.getByRole("option", { name: "Sounds" }));
    await user.keyboard("{Escape}");

    await user.click(sidebarItem("Video"));
    await settleReads();

    expect(button().textContent).toBe("Filter");
    expect(rowNames().sort()).toEqual(["clip.mp4", "film.mkv"]);
    await user.click(screen.getAllByRole("button", { name: /^All/ })[0] as HTMLElement);
    await user.click(button());

    expect(control().textContent).toContain("Any category");
  });

  it("leaves the filter when the person's category it names is removed", async () => {
    const { engine, user } = await open();
    await user.click(control());
    await user.click(screen.getByRole("option", { name: FONTS.name }));
    await settleReads();
    expect(button().textContent).toBe("Filter · 1");

    await engine.settingsPatch({ "categories.user": [] });
    await settleReads();

    expect(button().textContent).toBe("Filter");
    expect(title()).toBe("· 17");
  });
});
