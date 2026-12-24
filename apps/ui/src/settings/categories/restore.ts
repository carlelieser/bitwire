// Restoring the built-in categories gives them Bitwire's names back, and the
// engine refuses a person's category that has one of them (FEATURES F-3.3). The
// window says so before it asks, and words the engine's refusal from its data.

import { DEFAULT_BUILTIN } from "../../categories/list";
import { engineData } from "../../engine/errors";
import { lockedRefusal } from "../../engine/locked";
import type { SettingsView } from "../../engine/rpc.gen";
import { folderKey } from "../../category/folderKey";

const LIST = new Intl.ListFormat("en", { style: "long", type: "conjunction" });
const USER_NAME = /^categories\.user\[(\d+)\]\.name$/;

/** The names, among `user`, that a built-in category would have again. */
export function repeatedByRestore(user: readonly { name: string }[]): string[] {
  const taken = new Set(DEFAULT_BUILTIN.map((entry) => folderKey(entry.name)));
  return user.filter((entry) => taken.has(folderKey(entry.name))).map((entry) => entry.name);
}

/** What stops a restore, in words; `undefined` when nothing does. `fixedBy` is what fixes the person's list, when something does: then the person cannot rename them here. */
export function restoreBlock(user: readonly { name: string }[], fixedBy: string | undefined): string | undefined {
  const names = repeatedByRestore(user);
  if (names.length === 0) {
    return undefined;
  }
  const list = LIST.format(names);
  const isOne = names.length === 1;
  if (fixedBy === undefined) {
    return `Restore unavailable until you rename ${list} in Your categories: ${isOne ? "it has" : "they have"} the name of a built-in category this would restore.`;
  }
  return `Restore unavailable: ${list} in Your categories ${isOne ? "has" : "have"} the name of a built-in category this would restore, and that list can't be changed here. ${fixedBy}`;
}

/** What stops **Restore defaults** of the section: it resets the person's list too, unless something fixes it. */
export function sectionRestoreBlock(view: SettingsView | undefined, fixedBy: string | undefined): string | undefined {
  return fixedBy === undefined || view === undefined ? undefined : restoreBlock(view["categories.user"], fixedBy);
}

/** The refusal of a reset as the window words it, from the engine's data; `undefined` when it is none the window has words for. */
export function resetRefusal(error: unknown, view: SettingsView | undefined): string | undefined {
  const locked = lockedRefusal(error);
  if (locked !== undefined) {
    return locked;
  }
  const data = engineData(error);
  const index = data?.field === "categories.user" ? USER_NAME.exec(data.path ?? "")?.[1] : undefined;
  const name = index === undefined ? undefined : view?.["categories.user"][Number(index)]?.name;
  return name === undefined ? undefined : `Nothing was restored. ${name} in Your categories has the name of a built-in category. Rename it first.`;
}
