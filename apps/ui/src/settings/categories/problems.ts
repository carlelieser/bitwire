// Where the engine refused a category setting, and what the window says of it
// (FEATURES §5 "Settings", Categories). The engine names the list in
// `data.field` and the place in `data.path`, such as `categories.user[2].name`,
// never a reason, so the sentence is the window's, from the list and the
// field alone.

import { engineData, reasonOf } from "../../engine/errors";
import { lockedRefusal } from "../../engine/locked";
import type { CategorySetting } from "../../engine/rpc.gen";
import { MAX_EXTENSIONS, MAX_NAME_CHARS, MAX_USER_CATEGORIES } from "./rules";

export type ListKey = "builtin" | "user";
export type Leaf = "name" | "extensions" | "folder";

/** A refusal, on the field of the category it is about; on the category as a whole, or the list, when the engine names no field. */
export interface Problem {
  list: ListKey;
  /** Absent when the refusal is about the list as a whole. */
  id?: string;
  leaf?: Leaf;
  text: string;
}

/** The lists as the refused change would have left them, for the engine's indexes to read. */
export type Lists = Record<ListKey, readonly CategorySetting[]>;

export const LIST_KEYS = { builtin: "categories.builtin", user: "categories.user" } as const;

const FIELD_LISTS: Record<string, ListKey> = { "categories.builtin": "builtin", "categories.user": "user" };
const PATH = /^categories\.(?:builtin|user)(?:\[(\d+)\](?:\.(\w+))?)?$/;

const LEAF_TEXT: Record<Leaf, string> = {
  name: `The engine didn't accept this name. Use 1 to ${MAX_NAME_CHARS} characters that can name a folder, and no name another category has.`,
  extensions: `The engine didn't accept these extensions. Use letters and digits, up to 16 each, and at most ${MAX_EXTENSIONS}.`,
  folder: "This folder doesn't exist, or Bitwire can't write to it.",
};

const LIST_TEXT: Record<ListKey, string> = {
  builtin: "The engine didn't accept the built-in categories.",
  user: `The engine didn't accept your categories. There can be at most ${MAX_USER_CATEGORIES}.`,
};

function isLeaf(name: string | undefined): name is Leaf {
  return name === "name" || name === "extensions" || name === "folder";
}

/** The refusal of a change to `change`'s list as the window words it: a lock from its layer, a place from the list and field; one it cannot place keeps the engine's message. */
export function problemOf(error: unknown, lists: Lists, change: ListKey): Problem {
  const locked = lockedRefusal(error);
  if (locked !== undefined) {
    return { list: change, text: locked };
  }
  const data = engineData(error);
  const list = FIELD_LISTS[data?.field ?? ""];
  if (list === undefined) {
    return { list: change, text: reasonOf(error) };
  }
  const found = data?.path === undefined ? null : PATH.exec(data.path);
  const index = found?.[1];
  const id = index === undefined ? undefined : lists[list][Number(index)]?.id;
  if (id === undefined) {
    return { list, text: LIST_TEXT[list] };
  }
  const leaf = found?.[2];
  return isLeaf(leaf) ? { list, id, leaf, text: LEAF_TEXT[leaf] } : { list, id, text: reasonOf(error) };
}
