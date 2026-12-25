// Where the engine refused a category setting, and what the window says of it
// (FEATURES §5 "Settings", Categories). The engine names the list in
// `data.field` and the place in `data.path`, such as `categories.user[2].name`,
// never a reason, so the sentence is the window's, from the list and the
// field alone.

import { engineData, isOutcomeUnknown, reasonOf, unknownOutcome } from "../../engine/errors";
import { lockedRefusal } from "../../engine/locked";
import type { CategorySetting } from "../../engine/rpc.gen";
import { plain, type Words } from "../../i18n";
import { folderUnusable, folderWords } from "../folderRefusal";
import { MAX_EXTENSIONS, MAX_NAME_CHARS, MAX_USER_CATEGORIES } from "./rules";

export type ListKey = "builtin" | "user";
export type Leaf = "name" | "extensions" | "folder";

/** A refusal, on the field of the category it is about; on the category as a whole, or the list, when the engine names no field. */
export interface Problem {
  list: ListKey;
  /** Absent when the refusal is about the list as a whole. */
  id?: string;
  /** The name of the category `id` stands for, as the refused list had it. */
  name?: string;
  leaf?: Leaf;
  text: Words;
  /** The change may have been made before the connection closed (P-122): the text is P-122's, shown as a warning. */
  isUnknown?: boolean;
}

/** The lists as the refused change would have left them, for the engine's indexes to read. */
export type Lists = Record<ListKey, readonly CategorySetting[]>;

export const LIST_KEYS = { builtin: "categories.builtin", user: "categories.user" } as const;

const FIELD_LISTS: Record<string, ListKey> = { "categories.builtin": "builtin", "categories.user": "user" };
const PATH = /^categories\.(?:builtin|user)(?:\[(\d+)\](?:\.(\w+))?)?$/;

const LEAF_TEXT: Record<Exclude<Leaf, "folder">, string> = {
  name: `The engine didn't accept this name. Use 1 to ${MAX_NAME_CHARS} characters that can name a folder, and no name another category has.`,
  extensions: `The engine didn't accept these extensions. Use letters and digits, up to 16 each, and at most ${MAX_EXTENSIONS}.`,
};

/** The words under a category's field, which the engine refused: a folder's from its rule (P-102), the others' as the window words them. */
function leafText(leaf: Leaf, error: unknown): Words {
  return leaf === "folder" ? (folderWords(error) ?? folderUnusable()) : LEAF_TEXT[leaf];
}

/** What is wrong with a category, for a message about one the person is not editing, which names it. */
const LEAF_ABOUT: Record<Leaf, (name: string) => string> = {
  name: (name) => `The name of ${name} isn't one the engine accepts.`,
  extensions: (name) => `The extensions of ${name} aren't ones the engine accepts.`,
  folder: (name) => `The folder of ${name} doesn't exist, or Bitwire can't write to it.`,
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
  if (isOutcomeUnknown(error)) {
    return { list: change, text: unknownOutcome(), isUnknown: true };
  }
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
  const name = lists[list][Number(index)]?.name;
  return isLeaf(leaf) ? { list, id, name, leaf, text: leafText(leaf, error) } : { list, id, name, text: reasonOf(error) };
}

/** What `problem` says when it is about a category other than the one being worked on: it names the category. */
export function aboutOther(problem: Problem): string {
  return problem.leaf === undefined || problem.name === undefined ? plain(problem.text) : LEAF_ABOUT[problem.leaf](problem.name);
}

/** Whether `problem` is about a category, not the list or the change as a whole. */
export function isAboutCategory(problem: Problem): problem is Problem & { id: string } {
  return problem.id !== undefined;
}
