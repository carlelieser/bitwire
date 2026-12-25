import builtinTable from "../../../../api/builtin-categories.json";
import type { AddEntry, CategorySetting, JobView, SettingsView } from "../engine/rpc.gen";
import { itemsOf } from "../categories/list";
import { assignCategory } from "../category/match";
import type { FakeJobs } from "./fakeJobs";
import { refused } from "./refusals";

export const BUILTIN_CATEGORIES: CategorySetting[] = builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions }));

export type CategoryList = () => readonly CategorySetting[];

export function categoryOf(file: SortedFile, categories: readonly CategorySetting[]): string {
  return assignCategory(file.name, file.mime, itemsOf([], categories));
}

export type SortedFile = Pick<JobView, "name" | "mime">;

export function checkCategory(id: string | null | undefined, categories: readonly CategorySetting[], path: string): void {
  const isKnown = id === undefined || id === null || categories.some((category) => category.id === id);
  if (!isKnown) {
    throw refused({ kind: "invalid_input", field: "category", path }, `${path} is not a category`);
  }
}

export function checkAddCategories(inputs: readonly (string | AddEntry)[], shared: string | undefined, categories: readonly CategorySetting[]): void {
  checkCategory(shared, categories, "options.category");
  inputs.forEach((given, index) => checkCategory(typeof given === "string" ? undefined : given.category, categories, `inputs[${index}].category`));
}

export function withCategory(entry: AddEntry, shared: string | undefined): AddEntry {
  const category = entry.category ?? shared;
  return category === undefined ? entry : { ...entry, category };
}

export function categoryFields(chosen: string | undefined, file: SortedFile, categories: readonly CategorySetting[]): Pick<JobView, "category" | "isCategoryChosen"> {
  return { category: chosen ?? categoryOf(file, categories), isCategoryChosen: chosen !== undefined };
}

export function categoryChange(chosen: string | null | undefined, file: SortedFile, categories: readonly CategorySetting[]): Partial<Pick<JobView, "category" | "isCategoryChosen">> {
  if (chosen === undefined) {
    return {};
  }
  return categoryFields(chosen ?? undefined, file, categories);
}

export function regainCategories(jobs: Pick<FakeJobs, "all" | "categories" | "change">, view: SettingsView): SettingsView {
  const categories = jobs.categories();
  const isGone = (entry: JobView) => !categories.some((category) => category.id === entry.category);
  for (const entry of jobs.all().filter(isGone)) {
    jobs.change(entry.id, categoryFields(undefined, entry, categories));
  }
  return view;
}
