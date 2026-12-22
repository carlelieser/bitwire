// The categories the sidebar and the Filter popover list (FEATURES §5
// "Sidebar"): the eight built-in ones, then the person's.

import type { CategorySetting } from "../engine/rpc.gen";

export interface CategoryItem {
  id: string;
  name: string;
  /** One of the eight built-in categories, whose name is Bitwire's wording. */
  isBuiltin: boolean;
}

/** The built-in categories in the order the sidebar lists them (F-3.3). */
export const BUILTIN_CATEGORIES: readonly CategoryItem[] = [
  { id: "documents", name: "Documents", isBuiltin: true },
  { id: "archives", name: "Archives", isBuiltin: true },
  { id: "audio", name: "Audio", isBuiltin: true },
  { id: "video", name: "Video", isBuiltin: true },
  { id: "images", name: "Images", isBuiltin: true },
  { id: "programs", name: "Programs", isBuiltin: true },
  { id: "disk_images", name: "Disk images", isBuiltin: true },
  { id: "other", name: "Other", isBuiltin: true },
];

/** Every built-in category, then the person's own in their order, each with the name it has. */
export function categoryItems(user: readonly CategorySetting[]): CategoryItem[] {
  return [...BUILTIN_CATEGORIES, ...user.map(({ id, name }) => ({ id, name, isBuiltin: false }))];
}

export function categoryNames(items: readonly CategoryItem[]): ReadonlyMap<string, string> {
  return new Map(items.map((item) => [item.id, item.name]));
}
