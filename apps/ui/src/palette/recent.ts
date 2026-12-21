// The commands run last, so an empty palette offers them first.

const KEY = "palette-recent";
export const RECENT_COUNT = 5;

type RecentStorage = Pick<Storage, "getItem" | "setItem">;

export function loadRecent(storage: RecentStorage): string[] {
  try {
    const stored: unknown = JSON.parse(storage.getItem(KEY) ?? "[]");
    return Array.isArray(stored) ? stored.filter((id): id is string => typeof id === "string").slice(0, RECENT_COUNT) : [];
  } catch {
    return [];
  }
}

/** Puts `id` first; it is not listed twice. */
export function remember(storage: RecentStorage, id: string): void {
  const next = [id, ...loadRecent(storage).filter((known) => known !== id)].slice(0, RECENT_COUNT);
  storage.setItem(KEY, JSON.stringify(next));
}
