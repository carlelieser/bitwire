// What the palette lists for a query (FEATURES §5 "Command palette"), as
// pure steps over the items its sources offer.

import type { Words } from "../i18n";
import { queryOf } from "../jobs/search";
import { parseRate } from "../limits/rate";
import { rank } from "./match";

/** `Top` is the typed link, listed first with no heading. */
export type GroupName = "Top" | "Recent" | "Selection" | "Downloads" | "Go to" | "Commands" | "Plugin actions";

export interface Item {
  id: string;
  group: GroupName;
  label: string;
  /** The label with its values apart, when it names another party's text: shown in its place, while `label` is what a query matches. */
  words?: Words;
  /** A shortcut, shown right-aligned. */
  hint?: string;
  /** The group whose icon the row shows, when not its own: a typed command is `Top` but still a command. */
  iconOf?: GroupName;
  /** The row offered when nothing matches: it is an action, not a match. */
  isFallback?: boolean;
  /** A note in a group's place: shown, never chosen, and skipped by the arrow keys. */
  isDisabled?: boolean;
  /** Other words that find the item. */
  aliases?: readonly string[];
  run: () => void;
}

export interface Sources {
  selection: readonly Item[];
  goTo: readonly Item[];
  commands: readonly Item[];
  /** Plugins' global actions with placement `palette`, each prefixed by its plugin's name. */
  pluginActions?: readonly Item[];
  /** Up to five jobs the engine finds for the query, read when the text changes; none while the engine can't be asked or refuses. */
  findDownloads: (query: string) => Promise<Item[]>;
  /** The note that stands in the Downloads group's place while the engine is away. */
  downloadsAway?: Item;
  /** The item that adds a link the person typed. */
  addLink: (url: string) => Item;
  /** The item that sets the limit the person typed, `null` for none; absent while the engine can't be asked. */
  speedLimit: (bytesPerSecond: number | null) => Item | undefined;
  /** The one item a query that matches nothing else offers: it fills the job list's search field. */
  searchDownloads: (query: string) => Item;
}

const URL_PATTERN = /^[a-z][a-z0-9+.-]*:\/\/\S+$/i;

/** `limit 5`, `limit 500k`, `limit off`: what follows is read as a rate. */
const LIMIT_PATTERN = /^limit\s+(.+)$/i;

function typedLimit(text: string, sources: Sources): Item[] {
  const rate = parseRate(LIMIT_PATTERN.exec(text)?.[1] ?? "");
  const item = rate === undefined ? undefined : sources.speedLimit(rate);
  return item === undefined ? [] : [item];
}

const texts = (item: Item) => [item.label, ...(item.aliases ?? [])];

/** Recent commands, then every command; a command is listed once. */
export function whenEmpty(sources: Sources, recent: readonly string[]): Item[] {
  const recents = recent.flatMap((id) => sources.commands.find((command) => command.id === id) ?? []);
  const listed = new Set(recents.map((item) => item.id));
  return [...recents.map((item): Item => ({ ...item, group: "Recent" })), ...sources.commands.filter((item) => !listed.has(item.id)), ...(sources.pluginActions ?? [])];
}

/** A link first, then each group's matches in the spec's order, with `downloads` the engine's answer for this query; when nothing matches, the search fallback. */
export function results(query: string, sources: Sources, recent: readonly string[], downloads: readonly Item[]): Item[] {
  const text = queryOf(query);
  if (text === "") {
    return whenEmpty(sources, recent);
  }
  const top = [...(URL_PATTERN.test(text) ? [sources.addLink(text)] : []), ...typedLimit(text, sources)];
  const listed = new Set(top.map((item) => item.id));
  const rest = [...rank(sources.selection, text, texts), ...(sources.downloadsAway === undefined ? downloads : [sources.downloadsAway]), ...rank(sources.goTo, text, texts), ...rank(sources.commands, text, texts), ...rank(sources.pluginActions ?? [], text, texts)];
  const listing = [...top, ...rest.filter((item) => !listed.has(item.id))];
  return listing.every((item) => item.isDisabled) ? [sources.searchDownloads(text), ...listing] : listing;
}

/** The index of the first item that can be chosen, from `from` by `step` and wrapping; -1 when none can. */
export function nextEnabled(items: readonly Item[], from: number, step: 1 | -1): number {
  const count = items.length;
  for (let offset = 1; offset <= count; offset += 1) {
    const index = (((from + offset * step) % count) + count) % count;
    if (items[index]?.isDisabled !== true) {
      return index;
    }
  }
  return -1;
}
