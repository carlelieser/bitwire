// How a window gives its one live category list to the forms below it.

import { type Accessor, createContext, useContext } from "solid-js";

import { FALLBACK_CATEGORIES, type LiveCategories } from "./list";

const Categories = createContext<Accessor<LiveCategories>>(() => FALLBACK_CATEGORIES);

/** Provides the window's live list to the add dialog, the job editor, and the detail pane. */
export const CategoriesProvider = Categories.Provider;

/** The window's live list; the built-in categories, not yet read, where none is provided. */
export function useCategories(): Accessor<LiveCategories> {
  return useContext(Categories);
}
