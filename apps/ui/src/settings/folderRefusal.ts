// The words for a refused folder (P-102), from the refusal's `data.rule`
// alone and never from the engine's message, which can begin with a
// settings key. The same words are shown wherever a folder is chosen: the
// download folder, the add dialog, a category's, and a queue's.

import { engineData, reasonOf } from "../engine/errors";
import { message, sentence, type Words } from "../i18n";
import { withoutKeys } from "./settingKeys";

const DOWNLOAD_FOLDER = "storage.default_dir";

/** The rules that say a folder cannot be used as it is. */
const UNUSABLE: ReadonlySet<string> = new Set(["notFound", "notADirectory", "notWritable"]);

/** Every rule a folder refusal can carry; any but the two above is worded with the engine's reason. */
const FOLDER_RULES: ReadonlySet<string> = new Set(["notAbsolute", ...UNUSABLE, "backupDisk", "notPrivateCapable"]);

/** Read when a refusal is worded, since the window's language is set just before the first render. */
export const folderUnusable = () => message("settings-folder-unusable");

/** The name of the folder rule a refusal broke; `undefined` when `error` is no refusal of a folder by a rule. */
function folderRuleOf(error: unknown): string | undefined {
  const data = engineData(error);
  const name = data?.rule?.name;
  return data?.kind === "invalid_input" && name !== undefined && FOLDER_RULES.has(name) ? name : undefined;
}

/** Whether `error` refuses a folder: the engine named it by a folder rule, or named the download folder as the field. */
export function isFolderRefusal(error: unknown): boolean {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.locked !== undefined) {
    return false;
  }
  return data.field === DOWNLOAD_FOLDER || folderRuleOf(error) !== undefined;
}

/** The engine's reason for a refusal, with no settings key and no closing period. */
export function reasonWithoutKey(error: unknown): string {
  return withoutKeys(reasonOf(error));
}

/** The words for a refused folder, from its rule: "Enter a full folder path." for one that is not full, "Choose a folder that exists and that Bitwire can save to." for one that is missing, is a file, or cannot be written to, and "Bitwire couldn't use that folder: {reason}." for any other refusal of a folder; `undefined` when `error` refuses no folder. */
export function folderWords(error: unknown): Words | undefined {
  if (!isFolderRefusal(error)) {
    return undefined;
  }
  const rule = folderRuleOf(error);
  if (rule === "notAbsolute") {
    return message("settings-folder-not-full");
  }
  return rule !== undefined && UNUSABLE.has(rule) ? folderUnusable() : sentence("settings-folder-refused", { reason: reasonWithoutKey(error) });
}

/** The wording for a refused change that included the download folder: its rule's words, or, for a refusal that is of no setting's value (a disk fault, say), that the folder could not be used and why; `undefined` when `error` is no engine refusal this words, so the caller words it as any other. */
export function folderRefusal(error: unknown): Words | undefined {
  const data = engineData(error);
  if (data === undefined || data.locked !== undefined) {
    return undefined;
  }
  return data.kind === "invalid_input" ? folderWords(error) : sentence("settings-folder-refused", { reason: reasonWithoutKey(error) });
}
