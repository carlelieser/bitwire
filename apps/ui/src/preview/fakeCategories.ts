// The fake engine's reading of `categories.builtin` and `categories.user`, by
// the engine's rules (FEATURES F-3.3): what it keeps, and what it refuses,
// with `data.field` the list and `data.path` the place in it, never a rule.

import { sanitizeName } from "../category/filename";
import type { CategorySetting, SettingsPatchParams, SettingsView } from "../engine/rpc.gen";
import { refused } from "./refusals";

const BUILTIN_IDS = ["documents", "archives", "audio", "video", "images", "programs", "disk_images", "other"];
const MAX_USER = 64;
const MAX_EXTENSIONS = 64;
const DEVICE = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i;

type ListKey = "categories.builtin" | "categories.user";

/** Why the engine would refuse a folder, chosen by words in its path, as for `storage.default_dir`. */
const FOLDER_REFUSALS: readonly (readonly [string, string])[] = [
  ["missing", "is not an existing folder"],
  ["read-only", "is not writable"],
];

function refuse(list: ListKey, place: string, reason: string): never {
  const path = `${list}${place}`;
  throw refused({ kind: "invalid_input", field: list, path }, `${path} ${reason}`);
}

/** How the engine compares names: as the folder they give, in NFC, ignoring case. */
function folderKey(name: string): string {
  return sanitizeName(name).toUpperCase().toLowerCase().normalize("NFC");
}

function isDevice(name: string): boolean {
  return DEVICE.test((name.split(".")[0] ?? "").trimEnd());
}

function extensionsOf(list: ListKey, index: number, given: readonly string[] | undefined): string[] {
  const words = given ?? [];
  if (words.length > MAX_EXTENSIONS) {
    refuse(list, `[${index}].extensions`, `must have at most ${MAX_EXTENSIONS} extensions`);
  }
  const kept = words.map((word) => word.trim().replace(/^\.+/, "").toLowerCase());
  const wrong = kept.findIndex((word) => !/^[a-z0-9]{1,16}$/.test(word));
  if (wrong >= 0) {
    refuse(list, `[${index}].extensions`, `has ${JSON.stringify(words[wrong])}, which is not a file extension`);
  }
  return [...new Set(kept)];
}

function entryOf(list: ListKey, index: number, setting: CategorySetting): CategorySetting {
  const name = setting.name.trim();
  if (Array.from(name).length < 1 || Array.from(name).length > 64) {
    refuse(list, `[${index}].name`, "must be 1 to 64 characters");
  }
  if (sanitizeName(name) !== name || isDevice(name)) {
    refuse(list, `[${index}].name`, "cannot be a folder's name as it is");
  }
  const extensions = extensionsOf(list, index, setting.extensions);
  if (setting.folder !== undefined && !/^(\/|[A-Za-z]:[\\/])/.test(setting.folder)) {
    refuse(list, `[${index}].folder`, "is not an absolute path");
  }
  return { id: setting.id, name, extensions, ...(setting.folder === undefined ? {} : { folder: setting.folder }) };
}

function readList(list: ListKey, given: readonly CategorySetting[]): CategorySetting[] {
  const ids = new Set<string>();
  const names = new Set<string>();
  return given.map((setting, index) => {
    const entry = entryOf(list, index, setting);
    if (ids.has(entry.id)) {
      refuse(list, `[${index}].id`, "repeats another category's id");
    }
    if (names.has(folderKey(entry.name))) {
      refuse(list, `[${index}].name`, "repeats another category's name");
    }
    ids.add(entry.id);
    names.add(folderKey(entry.name));
    return entry;
  });
}

function checkedBuiltin(given: readonly CategorySetting[]): CategorySetting[] {
  const kept = readList("categories.builtin", given);
  const wrong = kept.findIndex((entry) => !BUILTIN_IDS.includes(entry.id));
  if (wrong >= 0) {
    refuse("categories.builtin", `[${wrong}].id`, "is not a built-in category");
  }
  if (BUILTIN_IDS.some((id) => !kept.some((entry) => entry.id === id))) {
    refuse("categories.builtin", "", "must list every built-in category");
  }
  return kept;
}

function checkedUser(given: readonly CategorySetting[]): CategorySetting[] {
  if (given.length > MAX_USER) {
    refuse("categories.user", "", `must have at most ${MAX_USER} categories`);
  }
  const kept = readList("categories.user", given);
  kept.forEach((entry, index) => {
    if (BUILTIN_IDS.includes(entry.id)) {
      refuse("categories.user", `[${index}].id`, "is a built-in category's id");
    }
    if (!/^[a-z0-9][a-z0-9-]{0,63}$/.test(entry.id)) {
      refuse("categories.user", `[${index}].id`, "must be 1 to 64 lowercase letters, digits, and -");
    }
  });
  return kept;
}

function checkedFolders(list: ListKey, entries: readonly CategorySetting[]): void {
  entries.forEach((entry, index) => {
    const found = FOLDER_REFUSALS.find(([word]) => entry.folder?.includes(word) === true);
    if (found !== undefined) {
      refuse(list, `[${index}].folder`, found[1]);
    }
  });
}

/** Refuses a person's category whose name would give it a built-in one's folder, as every change to the settings does once the lists are read together. */
export function checkDistinctNames(builtin: readonly CategorySetting[], user: readonly CategorySetting[]): void {
  const taken = new Set(builtin.map((entry) => folderKey(entry.name)));
  const repeated = user.findIndex((entry) => taken.has(folderKey(entry.name)));
  if (repeated >= 0) {
    refuse("categories.user", `[${repeated}].name`, "repeats a built-in category's name");
  }
}

/** The categories a patch leaves, normalized as the engine keeps them, or the engine's refusal; the lists a patch leaves out stay as they are. */
export function patchedCategories(params: SettingsPatchParams, view: SettingsView): Pick<SettingsView, ListKey> {
  const builtin = params["categories.builtin"] === undefined ? view["categories.builtin"] : checkedBuiltin(params["categories.builtin"]);
  const user = params["categories.user"] === undefined ? view["categories.user"] : checkedUser(params["categories.user"]);
  checkDistinctNames(builtin, user);
  if (params["categories.builtin"] !== undefined) {
    checkedFolders("categories.builtin", builtin);
  }
  if (params["categories.user"] !== undefined) {
    checkedFolders("categories.user", user);
  }
  return { "categories.builtin": builtin, "categories.user": user };
}
