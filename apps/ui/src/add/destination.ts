import type { LiveCategories } from "../categories/list";
import { categoryFolder } from "../category/match";
import type { QueueView } from "../engine/rpc.gen";
import { automaticCategory, type Entry, isAbsoluteFolder } from "./model";

export interface Place {
  /** What is typed in the Folder field. */
  folder: string;
  queue: QueueView | undefined;
  categories: LiveCategories;
}

/** The row's category folder while sorting is on and the settings are read; none while the probe that names the row is still running. */
function sortedFolder(entry: Entry, categories: LiveCategories): string | undefined {
  const id = entry.category ?? automaticCategory(entry, categories.items);
  return id === undefined ? undefined : categoryFolder(id, categories.items, categories.downloadFolder);
}

export function savedFolder(entry: Entry, place: Place): string | undefined {
  const typed = place.folder.trim();
  if (typed !== "") {
    return isAbsoluteFolder(typed) ? typed : undefined;
  }
  if (place.queue?.directory !== undefined) {
    return place.queue.directory;
  }
  if (!place.categories.isLoaded) {
    return undefined;
  }
  return place.categories.isSorting ? sortedFolder(entry, place.categories) : place.categories.downloadFolder || undefined;
}
