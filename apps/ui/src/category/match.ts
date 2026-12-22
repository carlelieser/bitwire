// Which category a file will be in, as the engine decides it (FEATURES
// F-3.3): the name's extension first, the person's categories before the
// built-in ones, then the media type the source reports, else Other. The
// built-in media types are the table the engine's tests check, shared in
// `api/builtin-categories.json`.

import builtinTable from "../../../../api/builtin-categories.json";
import type { CategorySetting } from "../engine/rpc.gen";

export const OTHER = "other";

/** The select's value for "let the rules decide"; no category id can be written like it. */
export const AUTOMATIC = "@automatic";

/** The categories in effect: the built-in ones as the settings hold them, and the person's. */
export interface CategoryLists {
  builtin: readonly CategorySetting[];
  user: readonly CategorySetting[];
}

const TYPES = builtinTable.map(({ id, mediaTypes }) => ({ id, patterns: mediaTypes }));
const BUILTIN_NAMES = new Map(builtinTable.map(({ id, name }) => [id, name]));

/** The name's extension in lower case; none for a name that only starts with a dot or ends with one. */
function extensionOf(name: string): string | undefined {
  const dot = name.lastIndexOf(".");
  const extension = dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
  return extension === "" ? undefined : extension;
}

function builtinForType(mediaType: string): string | undefined {
  const essence = (mediaType.split(";")[0] ?? "").trim().toLowerCase();
  const matches = (pattern: string) => (pattern.endsWith("*") ? essence.startsWith(pattern.slice(0, -1)) : essence === pattern);
  return TYPES.find((type) => type.patterns.some(matches))?.id;
}

function everyCategory(lists: CategoryLists): CategorySetting[] {
  return [...lists.user, ...lists.builtin];
}

/** The id of the category a file of this name and media type is in. */
export function assignCategory(name: string, mediaType: string | undefined, lists: CategoryLists): string {
  const all = everyCategory(lists);
  const extension = extensionOf(name);
  const byExtension = extension === undefined ? undefined : all.find((category) => (category.extensions ?? []).includes(extension));
  const typeId = mediaType === undefined ? undefined : builtinForType(mediaType);
  const byType = typeId === undefined ? undefined : all.find((category) => category.id === typeId);
  return (byExtension ?? byType)?.id ?? OTHER;
}

/** What the window calls a category: the name the settings give it; the spec's name only for a built-in one the settings do not list. */
export function categoryName(id: string, lists: CategoryLists): string {
  return everyCategory(lists).find((category) => category.id === id)?.name ?? BUILTIN_NAMES.get(id) ?? id;
}

/** Every category to choose from, by the settings' names: the built-in ones in their order, then the person's. */
export function categoryChoices(lists: CategoryLists): { id: string; name: string }[] {
  return [...lists.builtin, ...lists.user].map(({ id, name }) => ({ id, name }));
}

/** Joins with the separator the folder already uses. */
function inside(folder: string, name: string): string {
  const separator = folder.includes("\\") && !folder.includes("/") ? "\\" : "/";
  return `${folder.replace(/[\\/]+$/, "")}${separator}${name}`;
}

/** The category's folder: its own, else a folder of its name in the download folder; none for an id that is no category. */
export function categoryFolder(id: string, lists: CategoryLists, downloadFolder: string): string | undefined {
  const category = everyCategory(lists).find((entry) => entry.id === id);
  return category === undefined ? undefined : (category.folder ?? inside(downloadFolder, category.name));
}
