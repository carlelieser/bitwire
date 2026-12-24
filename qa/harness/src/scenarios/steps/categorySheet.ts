import type { Machine } from "../../app/screens.ts";
import type { AppSession } from "../../app/session.ts";
import { press, typeText } from "../../app/ui.ts";
import { waitFor } from "../../run/wait.ts";

/** One category as its row in Settings → Categories shows it. */
export type CategoryItem = { name: string; extensions: string; folder: string; buttons: string[]; isBusy: boolean };

export type CategoryLists = { builtin: CategoryItem[]; user: CategoryItem[]; userText: string };

/** The category sheet as it shows now. */
export type SheetView = { title: string; tags: string[]; nameMessage: string; extensionsMessage: string; folderMessage: string; isSaveEnabled: boolean; text: string };

/** Runs in the window: both category lists, each row's words and its buttons' accessible names. */
function readLists(): CategoryLists {
  const itemsOf = (label: string) =>
    [...document.querySelectorAll(`ul.category-list[aria-label="${label}"] > li`)].map((item) => {
      const details = [...item.querySelectorAll(".category-detail")].map((detail) => detail.textContent?.trim() ?? "");
      return {
        name: item.querySelector(".category-name")?.textContent?.trim() ?? "",
        extensions: details[0] ?? "",
        folder: details[1] ?? "",
        buttons: [...item.querySelectorAll("button")].map((button) => button.getAttribute("aria-label") ?? button.textContent?.trim() ?? ""),
        isBusy: item.getAttribute("aria-busy") === "true",
      };
    });
  const rows = [...document.querySelectorAll<HTMLElement>(".setting")];
  const userRow = rows.find((row) => row.querySelector(".setting-label")?.textContent?.trim() === "Your categories");
  return { builtin: itemsOf("Built-in categories"), user: itemsOf("Your categories"), userText: userRow?.innerText ?? "" };
}

export function categoryLists(app: AppSession): Promise<CategoryLists> {
  return app.browser.execute(readLists);
}

/** Runs in the window: the open category sheet. */
function readSheet(): SheetView {
  const sheet = document.querySelector<HTMLElement>(".bw-sheet");
  const textOf = (id: string) => document.getElementById(id)?.textContent?.trim() ?? "";
  const save = [...(sheet?.querySelectorAll<HTMLButtonElement>(".bw-sheet-footer button") ?? [])].find((button) => button.dataset.variant === "primary");
  return {
    title: sheet?.querySelector(".bw-sheet-title")?.textContent?.trim() ?? "",
    tags: [...(sheet?.querySelectorAll(".bw-tag .numeric") ?? [])].map((tag) => tag.textContent?.trim() ?? ""),
    nameMessage: textOf("category-name-message"),
    extensionsMessage: textOf("category-extensions-message"),
    folderMessage: textOf("category-folder-message"),
    isSaveEnabled: save !== undefined && !save.disabled,
    text: sheet?.innerText ?? "",
  };
}

export function sheetView(app: AppSession): Promise<SheetView> {
  return app.browser.execute(readSheet);
}

/** Clicks the field, selects what it holds and types over it on the real keyboard; an empty text clears it. */
export async function typeOver(machine: Machine, selector: string, text: string): Promise<void> {
  await machine.app.browser.$(selector).click();
  await press(machine.hypervisor, ["ctrl", "a"]);
  await (text === "" ? press(machine.hypervisor, ["backspace"]) : typeText(machine.hypervisor, text));
}

/** Clicks the button with these words (its text or accessible name) inside the settings content. */
export async function clickSettingsButton(app: AppSession, words: string): Promise<void> {
  await app.browser.$(`//main//button[normalize-space(.)="${words}" or @aria-label="${words}"]`).click();
}

/**
 * Opens the Add category sheet and types into it on the real keyboard. Each extensions entry is typed as given,
 * so an entry ends with the comma or line break that adds it.
 */
export async function fillCategorySheet(machine: Machine, draft: { name: string; extensions: string[]; folder: string }): Promise<void> {
  await openAddSheet(machine);
  await typeOver(machine, NAME_FIELD, draft.name);
  await typeOver(machine, FOLDER_FIELD, draft.folder);
  await typeExtensions(machine, draft.extensions);
}

export const NAME_FIELD = "#category-name";
export const FOLDER_FIELD = "#category-folder";
export const PRIMARY_BUTTON = '.bw-sheet-footer button[data-variant="primary"]';

/** Presses Add category… and waits for the sheet. */
export async function openAddSheet(machine: Machine): Promise<void> {
  await clickSettingsButton(machine.app, "Add category…");
  await waitFor("category sheet shown", 5_000, async () => ((await machine.app.browser.$(NAME_FIELD).isDisplayed()) ? true : undefined));
}

/** Types each entry into the Extensions field as given, so an entry ends with the comma or line break that adds it. */
export async function typeExtensions(machine: Machine, entries: string[]): Promise<void> {
  await machine.app.browser.$(".bw-sheet .bw-tag-input").click();
  for (const entry of entries) await typeText(machine.hypervisor, entry);
}

/** Presses the sheet's primary button and waits for the sheet to close and the category to be listed. */
export async function addCategory(machine: Machine, name: string, boundMs: number): Promise<void> {
  await machine.app.browser.$('.bw-sheet-footer button[data-variant="primary"]').click();
  await waitFor(`${name} listed in Your categories`, boundMs, async () => {
    const isOpen = await machine.app.browser.$(".bw-sheet #category-name").isExisting();
    const lists = await categoryLists(machine.app);
    return !isOpen && lists.user.some((item) => item.name === name) ? true : undefined;
  });
}

/** Opens a category's sheet with its Edit… button, types a new name over the old one and saves. */
export async function renameCategory(machine: Machine, names: { from: string; to: string }): Promise<void> {
  await clickSettingsButton(machine.app, `Edit ${names.from}`);
  await waitFor("category sheet shown", 5_000, async () => ((await machine.app.browser.$("#category-name").isDisplayed()) ? true : undefined));
  await typeOver(machine, "#category-name", names.to);
  await machine.app.browser.$('.bw-sheet-footer button[data-variant="primary"]').click();
  await waitFor(`${names.to} listed`, 5_000, async () => {
    const lists = await categoryLists(machine.app);
    return [...lists.builtin, ...lists.user].some((item) => item.name === names.to) ? true : undefined;
  });
}
