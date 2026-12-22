// What the Categories section checks before it sends a list, which is what
// the engine checks again and has the last word on (FEATURES F-3.3).

import { isAbsoluteFolder } from "../../add/model";
import { sanitizeName } from "../../category/filename";
import type { CategoryItem } from "../../categories/list";

export const MAX_USER_CATEGORIES = 64;
export const MAX_NAME_CHARS = 64;
export const MAX_EXTENSIONS = 64;
const MAX_EXTENSION_LENGTH = 16;
const MAX_ID_CHARS = 64;

const EXTENSION = /^[a-z0-9]+$/;
const DEVICES: ReadonlySet<string> = new Set(["CON", "PRN", "AUX", "NUL"]);
const NUMBERED_DEVICE = /^(COM|LPT)[1-9]$/;

/** The extension a typed word stands for: without dots in front, in lower case; `undefined` when it is none. */
export function normalizeExtension(word: string): string | undefined {
  const extension = word.trim().replace(/^\.+/, "").toLowerCase();
  const isShort = extension.length >= 1 && extension.length <= MAX_EXTENSION_LENGTH;
  return isShort && EXTENSION.test(extension) ? extension : undefined;
}

export interface Tags {
  extensions: string[];
  /** Why a word was left out. */
  problem?: string;
}

/** The extensions after a tag list changed: each word normalized, the invalid ones left out and named, repeats and anything past the most dropped. */
export function applyTags(next: readonly string[]): Tags {
  const extensions: string[] = [];
  let problem: string | undefined;
  for (const word of next) {
    const extension = normalizeExtension(word);
    if (extension === undefined) {
      problem ??= `"${word}" isn't a file extension. Use letters and digits, up to ${MAX_EXTENSION_LENGTH}.`;
    } else if (!extensions.includes(extension)) {
      extensions.push(extension);
    }
  }
  if (extensions.length > MAX_EXTENSIONS) {
    problem ??= `Keep at most ${MAX_EXTENSIONS} extensions.`;
    extensions.length = MAX_EXTENSIONS;
  }
  return problem === undefined ? { extensions } : { extensions, problem };
}

function isDeviceName(name: string): boolean {
  const stem = (name.split(".")[0] ?? "").trimEnd().toUpperCase();
  return DEVICES.has(stem) || NUMBERED_DEVICE.test(stem);
}

/** The name two categories may not share: how their folders are named, compared in NFC and ignoring case. */
export function folderKey(name: string): string {
  return sanitizeName(name).toUpperCase().toLowerCase().normalize("NFC");
}

/** Why `name`, as typed, cannot name a category among `others`; `undefined` when it can. */
export function nameProblem(name: string, others: readonly Pick<CategoryItem, "name">[]): string | undefined {
  const trimmed = name.trim().normalize("NFC");
  const length = Array.from(trimmed).length;
  if (length < 1 || length > MAX_NAME_CHARS) {
    return `Use 1 to ${MAX_NAME_CHARS} characters.`;
  }
  if (sanitizeName(trimmed) !== trimmed || isDeviceName(trimmed)) {
    return "This can't be a folder's name. Leave out / and \\, control characters, trailing dots or spaces, and names such as CON.";
  }
  const key = folderKey(trimmed);
  return others.some((other) => folderKey(other.name) === key) ? "Another category has this name." : undefined;
}

const POSIX_ROOT = /^\//;

/** Whether `folder` is a full path where the engine runs, which is where this window does: a drive or `\\` on Windows, the root everywhere else. */
export function isFullPath(folder: string, platform: string): boolean {
  const text = folder.trim();
  return /^win/i.test(platform) ? isAbsoluteFolder(text) && !POSIX_ROOT.test(text) : POSIX_ROOT.test(text);
}

/** Why `folder`, as typed, is no folder to use on `platform`; a blank one is none, which is allowed. */
export function folderProblem(folder: string, platform: string): string | undefined {
  return folder.trim() === "" || isFullPath(folder, platform) ? undefined : "Enter a full path.";
}

/** The id for a new category of the person's: its name's letters and digits, made unique among `taken`. */
export function newCategoryId(name: string, taken: ReadonlySet<string>): string {
  const slug = name
    .normalize("NFKD")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, MAX_ID_CHARS - 4)
    .replace(/-+$/, "");
  const base = slug === "" ? "category" : slug;
  let id = base;
  for (let count = 2; taken.has(id); count += 1) {
    id = `${base}-${count}`;
  }
  return id;
}

/** Every other category that lists one of `extensions`, with which; the engine allows this, and the first one in the match order takes the download. */
export function sharedExtensions(extensions: readonly string[], others: readonly CategoryItem[]): { name: string; extensions: string[] }[] {
  return others.flatMap((other) => {
    const shared = extensions.filter((extension) => other.extensions.includes(extension));
    return shared.length === 0 ? [] : [{ name: other.name, extensions: shared }];
  });
}
