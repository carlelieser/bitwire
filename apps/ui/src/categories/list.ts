// The categories every part of the window lists (FEATURES §5 "Sidebar"): ids,
// names, extensions and order, as the settings hold them.

import builtinTable from "../../../../api/builtin-categories.json";
import type { CategorySetting, SettingsView } from "../engine/rpc.gen";

export interface CategoryItem {
  id: string;
  name: string;
  /** Without the dot, as the setting lists them. */
  extensions: readonly string[];
  /** The folder the category's downloads go to when sorting by category is on; none puts them in a folder of its name. */
  folder?: string | undefined;
  /** One of the eight built-in categories, which can be renamed but not removed. */
  isBuiltin: boolean;
}

export interface LiveCategories {
  /** The built-in categories in the order the setting holds them, then the person's in theirs. */
  items: readonly CategoryItem[];
  /** `false` until the settings have been read: the items are then the built-in ones with Bitwire's wording. */
  isLoaded: boolean;
  /** `storage.sort_by_category`. */
  isSorting: boolean;
  /** `storage.default_dir`, where a category without a folder of its own gets one. */
  downloadFolder: string;
  /** Why the first read failed, as the engine put it, until one succeeds; each place that shows it words it. */
  failure?: string | undefined;
}

/** The settings the list is made of. */
export type CategorySettingsView = Pick<SettingsView, "categories.builtin" | "categories.user" | "storage.sort_by_category" | "storage.default_dir">;

/** The built-in categories as F-3.3's table words them; what shows before the settings are read. */
export const DEFAULT_BUILTIN: readonly CategorySetting[] = builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions }));

function itemOf(isBuiltin: boolean): (setting: CategorySetting) => CategoryItem {
  return ({ id, name, extensions, folder }) => ({ id, name, extensions: extensions ?? [], folder, isBuiltin });
}

export const FALLBACK_CATEGORIES: LiveCategories = { items: itemsOf(DEFAULT_BUILTIN, []), isLoaded: false, isSorting: false, downloadFolder: "" };

/** The categories as a window lists them: the built-in ones in their order, then the person's. */
export function itemsOf(builtin: readonly CategorySetting[], user: readonly CategorySetting[]): CategoryItem[] {
  return [...builtin.map(itemOf(true)), ...user.map(itemOf(false))];
}

/** The categories the settings hold, and how downloads are sorted into folders. */
export function categoriesOf(settings: CategorySettingsView): LiveCategories {
  return {
    items: itemsOf(settings["categories.builtin"], settings["categories.user"]),
    isLoaded: true,
    isSorting: settings["storage.sort_by_category"],
    downloadFolder: settings["storage.default_dir"],
  };
}

export function categoryNames(items: readonly CategoryItem[]): ReadonlyMap<string, string> {
  return new Map(items.map((item) => [item.id, item.name]));
}
