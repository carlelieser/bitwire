// What the main window keeps while the welcome flow, run again, takes its
// place: the search and the selected downloads (the view is kept by the
// sidebar's own storage), so the window comes back as the person left it.

import { createSignal } from "solid-js";

import { createSearchInput } from "../jobs/searchLive";
import { EMPTY, type Selection } from "../jobs/selection";

export function createWindowMemory() {
  return { search: createSearchInput(), selection: createSignal<Selection>(EMPTY) };
}

export type WindowMemory = ReturnType<typeof createWindowMemory>;
