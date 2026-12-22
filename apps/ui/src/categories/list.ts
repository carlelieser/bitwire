// The categories every part of the window lists (FEATURES §5 "Sidebar"): ids,
// names, extensions and order, as the settings hold them.

import builtinTable from "../../../../api/builtin-categories.json";
import type { CategorySetting, SettingsView } from "../engine/rpc.gen";

export interface CategoryItem {
  id: string;
  name: string;
  /** Without the dot, as the setting lists them. */
  extensions: readonly string[];
  /** One of the eight built-in categories, which can be renamed but not removed. */
  isBuiltin: boolean;
}

export interface LiveCategories {
  /** The built-in categories in the order the setting holds them, then the person's in theirs. */
  items: readonly CategoryItem[];
  /** `false` until the settings have been read: the items are then the built-in ones with Bitwire's wording. */
  isLoaded: boolean;
}

/** The built-in categories as F-3.3's table words them; what shows before the settings are read. */
export const DEFAULT_BUILTIN: readonly CategorySetting[] = builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions }));

function itemOf(isBuiltin: boolean): (setting: CategorySetting) => CategoryItem {
  return ({ id, name, extensions }) => ({ id, name, extensions: extensions ?? [], isBuiltin });
}

export const FALLBACK_CATEGORIES: LiveCategories = { items: DEFAULT_BUILTIN.map(itemOf(true)), isLoaded: false };

/** The categories the settings hold. */
export function categoriesOf(settings: Pick<SettingsView, "categories.builtin" | "categories.user">): LiveCategories {
  return { items: [...settings["categories.builtin"].map(itemOf(true)), ...settings["categories.user"].map(itemOf(false))], isLoaded: true };
}

export function categoryNames(items: readonly CategoryItem[]): ReadonlyMap<string, string> {
  return new Map(items.map((item) => [item.id, item.name]));
}
