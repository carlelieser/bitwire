import { categoryFolder, categoryName } from "../category/match";
import type { LiveCategories } from "../categories/list";
import { automaticCategory, type Entry, toAdd } from "./model";
import type { Contribution, Sums } from "./tally";

/** In the order a row first counted toward each since the dialog opened, not the rows' order. */
export interface SortedFolders {
  folders: string[];
  names: string[];
}

const FOLDER = "folder:";
const CATEGORY = "category:";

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

export function sortedFolders(shares: Sums, categories: LiveCategories): SortedFolders | undefined {
  if (!categories.isLoaded || !categories.isSorting || shares.amount("unnamed") > 0) {
    return undefined;
  }
  const folders = shares.keys(FOLDER).map((key) => key.slice(FOLDER.length));
  return folders.length === 0 ? undefined : { folders, names: shares.keys(CATEGORY).map((key) => key.slice(CATEGORY.length)) };
}
