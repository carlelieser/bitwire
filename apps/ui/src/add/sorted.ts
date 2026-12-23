// Where the rows go when sorting by category is on and no folder is typed
// (FEATURES §5 "Add dialog", "Folder resolution").

import { categoryFolder, categoryName } from "../category/match";
import type { LiveCategories } from "../categories/list";
import { automaticCategory, type Entry, toAdd } from "./model";
import type { Contribution, Sums } from "./tally";

/** The folders of the checked rows' categories, and the categories' names, each once, in the order a row first counted toward each since the dialog opened (not the rows' order). */
export interface SortedFolders {
  folders: string[];
  names: string[];
}

const FOLDER = "folder:";
const CATEGORY = "category:";

/** What a row to be added counts toward `sortedFolders`: its category and that category's folder, or that its probe is still naming it. */
export function folderShare(entry: Entry, categories: LiveCategories): Contribution {
  if (!categories.isLoaded || !categories.isSorting || toAdd([entry]).length === 0) {
    return {};
  }
  const { items, downloadFolder } = categories;
  const id = entry.category ?? automaticCategory(entry, items);
  if (id === undefined) {
    return { unnamed: 1 };
  }
  const folder = categoryFolder(id, items, downloadFolder);
  return { [`${CATEGORY}${categoryName(id, items)}`]: 1, ...(folder === undefined ? {} : { [`${FOLDER}${folder}`]: 1 }) };
}

/** The category folders the rows' `folderShare`s add up to; none while sorting is off, the settings are not read, a row's probe is still naming it, or nothing is checked. */
export function sortedFolders(shares: Sums, categories: LiveCategories): SortedFolders | undefined {
  if (!categories.isLoaded || !categories.isSorting || shares.amount("unnamed") > 0) {
    return undefined;
  }
  const folders = shares.keys(FOLDER).map((key) => key.slice(FOLDER.length));
  return folders.length === 0 ? undefined : { folders, names: shares.keys(CATEGORY).map((key) => key.slice(CATEGORY.length)) };
}
