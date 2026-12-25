// The categories the section edits: what the sheet holds, and the lists that
// go to `settings.patch`, each replaced whole.

import type { CategoryItem } from "../../categories/list";
import type { CategorySetting } from "../../engine/rpc.gen";
import type { Words } from "../../i18n";
import { folderProblem, MAX_USER_CATEGORIES, nameProblem } from "./rules";

/** What the sheet holds while a category is added or edited. */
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
  folder?: string;
}

/** What is wrong with the draft among the categories it must differ from. */
export function draftProblems(draft: CategoryDraft, others: readonly CategoryItem[], platform: string): DraftProblems {
  const name = nameProblem(draft.name, others);
  const folder = folderProblem(draft.folder, platform);
  return { ...(name === undefined ? {} : { name }), ...(folder === undefined ? {} : { folder }) };
}

/** The category as the setting holds it. */
export function settingOf(id: string, draft: CategoryDraft): CategorySetting {
  const folder = draft.folder.trim();
  return { id, name: draft.name.trim().normalize("NFC"), extensions: draft.extensions, ...(folder === "" ? {} : { folder }) };
}

/** `list` with `setting` in place of the entry of its id, or after the last when none has it. */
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

/** The extensions a category lists, the first few and how many more. */
export function extensionsSummary(extensions: readonly string[]): string {
  if (extensions.length === 0) {
    return "No extensions";
  }
  const more = extensions.length - SUMMARY_EXTENSIONS;
  const shown = extensions.slice(0, SUMMARY_EXTENSIONS).join(", ");
  return more > 0 ? `${shown} and ${more} more` : shown;
}

/** Where a category's downloads go. */
export function folderSummary(item: Pick<CategoryItem, "name" | "folder">): string {
  return item.folder ?? `A folder named ${item.name} in the download folder`;
}
