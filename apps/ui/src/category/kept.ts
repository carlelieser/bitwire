// What the window says of a job category sorting left out of its category's
// folder, because that folder's path would be too long (`folderKept`).

import type { CategoryItem } from "../categories/list";
import { type Words, message, sentence } from "../i18n";
import { categoryName } from "./match";

/** The add dialog's folder source for the row: {category} by its label, else its id, and the folder it saves to. */
export function keptAtAdd(category: string, items: readonly CategoryItem[], folder: string): Words {
  return sentence("category-kept-at-add", { category: categoryName(category, items), folder });
}

export function keptNote(category: string, items: readonly CategoryItem[]): Words {
  return message("category-kept-note", { category: categoryName(category, items) });
}
