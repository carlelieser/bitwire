// Worded from the refusal's `data.rule` alone, never the engine's message, which
// can begin with a settings key. Shared by every place a folder is chosen.

import { engineData, reasonOf } from "../engine/errors";
import { message, sentence, type Words } from "../i18n";
import { withoutKeys } from "./settingKeys";

const DOWNLOAD_FOLDER = "storage.default_dir";

const UNUSABLE: ReadonlySet<string> = new Set(["notFound", "notADirectory", "notWritable"]);

/** Rules outside `UNUSABLE` are worded with the engine's reason. */
const FOLDER_RULES: ReadonlySet<string> = new Set(["notAbsolute", ...UNUSABLE, "backupDisk", "notPrivateCapable"]);

/** Read when a refusal is worded: the window's language is set just before the first render. */
export const folderUnusable = () => message("settings-folder-unusable");

function folderRuleOf(error: unknown): string | undefined {
  const data = engineData(error);
  const name = data?.rule?.name;
  return data?.kind === "invalid_input" && name !== undefined && FOLDER_RULES.has(name) ? name : undefined;
}

export function isFolderRefusal(error: unknown): boolean {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.locked !== undefined) {
    return false;
  }
  return data.field === DOWNLOAD_FOLDER || folderRuleOf(error) !== undefined;
}

export function reasonWithoutKey(error: unknown): string {
  return withoutKeys(reasonOf(error));
}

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

/** A refusal that is of no setting's value (a disk fault, say) says the folder could not be used, and why. */
export function folderRefusal(error: unknown): Words | undefined {
  const data = engineData(error);
  if (data === undefined || data.locked !== undefined) {
    return undefined;
  }
  return data.kind === "invalid_input" ? folderWords(error) : sentence("settings-folder-refused", { reason: reasonWithoutKey(error) });
}
