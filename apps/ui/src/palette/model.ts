// What the palette lists for a query (FEATURES §5 "Command palette"), as
// pure steps over the items its sources offer.

import { rank } from "./match";

/** `Top` is the typed link, listed first with no heading. */
export type GroupName = "Top" | "Recent" | "Selection" | "Downloads" | "Go to" | "Commands";

export interface Item {
  id: string;
  group: GroupName;
  label: string;
  /** A shortcut, shown right-aligned. */
  hint?: string;
  /** Other words that find the item. */
  aliases?: readonly string[];
  run: () => void;
}

export interface Sources {
  selection: readonly Item[];
  goTo: readonly Item[];
  commands: readonly Item[];
  /** Up to five jobs whose names match. */
  downloads: (query: string) => Item[];
  /** The item that adds a link the person typed. */
  addLink: (url: string) => Item;
}

const URL_PATTERN = /^[a-z][a-z0-9+.-]*:\/\/\S+$/i;

const texts = (item: Item) => [item.label, ...(item.aliases ?? [])];

/** Recent commands, then every command; a command is listed once. */
export function whenEmpty(sources: Sources, recent: readonly string[]): Item[] {
  const recents = recent.flatMap((id) => sources.commands.find((command) => command.id === id) ?? []);
  const listed = new Set(recents.map((item) => item.id));
  return [...recents.map((item): Item => ({ ...item, group: "Recent" })), ...sources.commands.filter((item) => !listed.has(item.id))];
}

/** A link first, then each group's matches in the spec's order. */
export function results(query: string, sources: Sources, recent: readonly string[]): Item[] {
  const text = query.trim();
  if (text === "") {
    return whenEmpty(sources, recent);
  }
  const link = URL_PATTERN.test(text) ? [sources.addLink(text)] : [];
  return [...link, ...rank(sources.selection, text, texts), ...sources.downloads(text), ...rank(sources.goTo, text, texts), ...rank(sources.commands, text, texts)];
}
