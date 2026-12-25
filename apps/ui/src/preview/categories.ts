// The engine's built-in categories, from the table it is checked against,
// and how the fake engine sorts a job by its name.

import builtinTable from "../../../../api/builtin-categories.json";
import type { AddEntry, CategorySetting, JobView, SettingsView } from "../engine/rpc.gen";
import { itemsOf } from "../categories/list";
import { assignCategory } from "../category/match";
import type { FakeJobs } from "./fakeJobs";
import { refused } from "./refusals";

export const BUILTIN_CATEGORIES: CategorySetting[] = builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions }));

/** The categories in effect, the person's first, as the engine matches them. */
export type CategoryList = () => readonly CategorySetting[];

/** The category the engine's rules give a name, the person's before the built-in ones; the fake's sources report the media types its probe knows. */
export function categoryOf(file: SortedFile, categories: readonly CategorySetting[]): string {
  return assignCategory(file.name, file.mime, itemsOf([], categories));
}

/** What sorts a file: its name, and the media type its source reported. */
export type SortedFile = Pick<JobView, "name" | "mime">;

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
export function categoryFields(chosen: string | undefined, file: SortedFile, categories: readonly CategorySetting[]): Pick<JobView, "category" | "isCategoryChosen"> {
  return { category: chosen ?? categoryOf(file, categories), isCategoryChosen: chosen !== undefined };
}

/** `job.update`'s category: one set by hand, or `null` for the one the name gives. */
export function categoryChange(chosen: string | null | undefined, file: SortedFile, categories: readonly CategorySetting[]): Partial<Pick<JobView, "category" | "isCategoryChosen">> {
  if (chosen === undefined) {
    return {};
  }
  return categoryFields(chosen ?? undefined, file, categories);
}

/** Hands each job whose category is gone back to the rules, as the engine does when a category is removed; answers `view`. */
export function regainCategories(jobs: Pick<FakeJobs, "all" | "categories" | "change">, view: SettingsView): SettingsView {
  const categories = jobs.categories();
  const isGone = (entry: JobView) => !categories.some((category) => category.id === entry.category);
  for (const entry of jobs.all().filter(isGone)) {
    jobs.change(entry.id, categoryFields(undefined, entry, categories));
  }
  return view;
}
