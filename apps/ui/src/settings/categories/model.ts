import type { CategoryItem } from "../../categories/list";
import type { CategorySetting } from "../../engine/rpc.gen";
import { message, type Words } from "../../i18n";
import { MAX_USER_CATEGORIES, nameProblem } from "./rules";

export interface CategoryDraft {
  name: string;
  extensions: string[];
  /** Blank puts the category's downloads in a folder of its name inside the download folder. */
  folder: string;
}

export const NEW_CATEGORY: CategoryDraft = { name: "", extensions: [], folder: "" };

export function draftOf(item: CategoryItem | undefined): CategoryDraft {
  return item === undefined ? NEW_CATEGORY : { name: item.name, extensions: [...item.extensions], folder: item.folder ?? "" };
}

export interface DraftProblems {
  name?: Words;
}

/** The folder is not checked here: the engine judges it by its own system's rules. */
export function draftProblems(draft: CategoryDraft, others: readonly CategoryItem[]): DraftProblems {
  const name = nameProblem(draft.name, others);
  return name === undefined ? {} : { name };
}

export function settingOf(id: string, draft: CategoryDraft): CategorySetting {
  const folder = draft.folder.trim();
  return { id, name: draft.name.trim().normalize("NFC"), extensions: draft.extensions, ...(folder === "" ? {} : { folder }) };
}

export function withEntry(list: readonly CategorySetting[], setting: CategorySetting): CategorySetting[] {
  const isListed = list.some((entry) => entry.id === setting.id);
  return isListed ? list.map((entry) => (entry.id === setting.id ? setting : entry)) : [...list, setting];
}

export function withoutEntry(list: readonly CategorySetting[], id: string): CategorySetting[] {
  return list.filter((entry) => entry.id !== id);
}

export function canAddCategory(userCount: number): boolean {
  return userCount < MAX_USER_CATEGORIES;
}

const SUMMARY_EXTENSIONS = 6;

export function extensionsSummary(extensions: readonly string[]): string {
  if (extensions.length === 0) {
    return message("settings-categories-no-extensions");
  }
  const more = extensions.length - SUMMARY_EXTENSIONS;
  const shown = extensions.slice(0, SUMMARY_EXTENSIONS).join(", ");
  return more > 0 ? message("settings-categories-extensions-more", { shown, more }) : shown;
}

export function folderSummary(item: Pick<CategoryItem, "name" | "folder">): string {
  return item.folder ?? message("settings-categories-folder-named", { name: item.name });
}
