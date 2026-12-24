// What the window says of a job category sorting left out of its category's
// folder, because that folder's path would be too long (P-40, `folderKept`).

import type { CategoryItem } from "../categories/list";
import { categoryName } from "./match";

/** The add dialog's folder source for the row: {category} by its label, else its id, and the folder it saves to. */
export function keptAtAdd(category: string, items: readonly CategoryItem[], folder: string): string {
  return `The ${categoryName(category, items)} category's folder path would be too long, so this saves to ${folder}.`;
}

/** The detail pane's line under the job's folder. */
export function keptNote(category: string, items: readonly CategoryItem[]): string {
  return `Saved here: the ${categoryName(category, items)} category's folder path would be too long.`;
}
