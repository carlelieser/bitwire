// The view is kept by the sidebar's own storage, so only the search and selection are held here.

import { createSignal } from "solid-js";

import { createSearchInput } from "../jobs/searchLive";
import { EMPTY, type Selection } from "../jobs/selection";

export function createWindowMemory() {
  return { search: createSearchInput(), selection: createSignal<Selection>(EMPTY) };
}

export type WindowMemory = ReturnType<typeof createWindowMemory>;
