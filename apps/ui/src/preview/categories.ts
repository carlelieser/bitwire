// The engine's built-in categories, from the table it is checked against,
// and how the fake engine sorts a job by its name.

import builtinTable from "../../../../api/builtin-categories.json";
import type { AddEntry, CategorySetting, JobView } from "../engine/rpc.gen";
import { refused } from "./refusals";

export const OTHER = "other";

export const BUILTIN_CATEGORIES: CategorySetting[] = builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions }));

/** The categories in effect, the person's first, as the engine matches them. */
export type CategoryList = () => readonly CategorySetting[];

/** The first category listing the name's extension, the person's before the built-in ones; the fake has no media types. */
export function categoryOf(name: string, categories: readonly CategorySetting[]): string {
  const dot = name.lastIndexOf(".");
  const extension = dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
  return categories.find((category) => extension !== "" && (category.extensions ?? []).includes(extension))?.id ?? OTHER;
}

/** Refuses an id that names no category, as the engine does, naming where it was given. */
export function checkCategory(id: string | null | undefined, categories: readonly CategorySetting[], path: string): void {
  const isKnown = id === undefined || id === null || categories.some((category) => category.id === id);
  if (!isKnown) {
    throw refused({ kind: "invalid_input", field: "category", path }, `${path} is not a category`);
  }
}

/** Refuses an entry's category, or the shared one, that names no category. */
export function checkAddCategories(inputs: readonly (string | AddEntry)[], shared: string | undefined, categories: readonly CategorySetting[]): void {
  checkCategory(shared, categories, "options.category");
  inputs.forEach((given, index) => checkCategory(typeof given === "string" ? undefined : given.category, categories, `inputs[${index}].category`));
}

/** The entry with its own category, else the shared one. */
export function withCategory(entry: AddEntry, shared: string | undefined): AddEntry {
  const category = entry.category ?? shared;
  return category === undefined ? entry : { ...entry, category };
}

/** A new job's category: the one chosen, else the one its name gives. */
export function categoryFields(chosen: string | undefined, name: string, categories: readonly CategorySetting[]): Pick<JobView, "category" | "isCategoryChosen"> {
  return { category: chosen ?? categoryOf(name, categories), isCategoryChosen: chosen !== undefined };
}

/** `job.update`'s category: one set by hand, or `null` for the one the name gives. */
export function categoryChange(chosen: string | null | undefined, name: string, categories: readonly CategorySetting[]): Partial<Pick<JobView, "category" | "isCategoryChosen">> {
  if (chosen === undefined) {
    return {};
  }
  return categoryFields(chosen ?? undefined, name, categories);
}
