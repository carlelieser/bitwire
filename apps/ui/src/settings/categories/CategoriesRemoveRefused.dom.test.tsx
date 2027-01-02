import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { categoryJobs } from "../../preview/categoryJobs";
import { withCategorySettings } from "../../preview/categorySettings";
import { SCENARIOS, type Scenario } from "../../preview/scenario";
import { flush, listed, openCategories } from "../../testing/categoriesSection";

const FILMS = { id: "films", name: "Films", extensions: ["mkv"], folder: "/home/qa/Films-missing" };
const RAW_DATA = { id: "raw-data", name: "Raw data", extensions: ["bin"] };
const FILMS_TEXT = "The folder of Films doesn't exist, or Bitwire can't write to it.";

/** QA's steps: Films has a folder that is then deleted, and Raw data has the default folder. */
function filmsFolderGone(): Scenario {
  const settings = () => ({ ...withCategorySettings(), "categories.user": [FILMS, RAW_DATA] });
  return { ...SCENARIOS["category-settings"], jobs: categoryJobs, settings };
}

const question = () => within(screen.getByRole("alertdialog"));
const button = (name: string) => question().getByRole("button", { name }) as HTMLButtonElement;

async function askToRemoveRawData() {
  const opened = await openCategories(filmsFolderGone());
  await opened.user.click(screen.getByRole("button", { name: "Remove Raw data" }));
  await flush();
  await opened.user.click(button("Remove"));
  await flush();
  return opened;
}

describe("Settings Categories: a removal refused for another category's folder", () => {
  it("keeps the question open and says Raw data was not removed, naming Films", async () => {
    await askToRemoveRawData();

    expect(question().getByRole("alert").textContent).toBe(`Raw data was not removed. ${FILMS_TEXT}`);
    expect(button("Keep").disabled).toBe(false);
    expect(button("Remove").disabled).toBe(false);
    expect(document.activeElement).toBe(button("Keep"));
  });

  it("removes nothing: the engine's list still holds Raw data", async () => {
    const { engine } = await askToRemoveRawData();

    expect((await engine.settingsGet())["categories.user"].map((category) => category.id)).toEqual(["films", "raw-data"]);
    expect(listed("Your categories")).toEqual(["Films", "Raw data"]);
  });

  it("has Keep and Remove work again: Keep closes the question, Remove asks the engine once more", async () => {
    const { user } = await askToRemoveRawData();

    await user.click(button("Remove"));
    await flush();
    expect(question().getByRole("alert").textContent).toBe(`Raw data was not removed. ${FILMS_TEXT}`);
    await user.click(button("Keep"));
    await flush();

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(listed("Your categories")).toEqual(["Films", "Raw data"]);
  });

  it("closes as before when the engine takes the removal", async () => {
    const { user, engine } = await openCategories(filmsFolderGone());
    await engine.settingsPatch({ "categories.user": [{ ...FILMS, folder: "/home/qa/Films" }, RAW_DATA] });
    await flush();
    await user.click(screen.getByRole("button", { name: "Remove Raw data" }));
    await flush();
    await user.click(button("Remove"));
    await flush();

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(listed("Your categories")).toEqual(["Films"]);
  });

  it("does not hold a restore of the built-in categories, which the engine takes without reading the person's folders", async () => {
    const { user } = await openCategories(filmsFolderGone());
    await user.click(screen.getByRole("button", { name: "Restore built-in categories" }));
    await flush();
    await user.click(button("Restore"));
    await flush();

    expect(screen.queryByRole("alertdialog")).toBeNull();
  });
});
