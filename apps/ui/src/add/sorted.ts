// Where the rows go when sorting by category is on and no folder is typed
// (FEATURES §5 "Add dialog", "Folder resolution").

import { categoryFolder, categoryName } from "../category/match";
import type { CategorySettings } from "../category/settings";
import { automaticCategory, type Entry, toAdd } from "./model";

/** The folders of the checked rows' categories, and the categories' names, each once, in the rows' order. */
export interface SortedFolders {
  folders: string[];
  names: string[];
}

/** The category folders the checked rows will go to; none while sorting is off, the settings are unknown, or nothing is checked. */
export function sortedFolders(entries: readonly Entry[], settings: CategorySettings | undefined): SortedFolders | undefined {
  if (settings === undefined || !settings.isSorting) {
    return undefined;
  }
  const { lists, downloadFolder } = settings;
  const ids = toAdd(entries).map((entry) => entry.category ?? automaticCategory(entry, lists));
  const folders = ids.flatMap((id) => categoryFolder(id, lists, downloadFolder) ?? []);
  return folders.length === 0 ? undefined : { folders: [...new Set(folders)], names: [...new Set(ids.map((id) => categoryName(id, lists)))] };
}
