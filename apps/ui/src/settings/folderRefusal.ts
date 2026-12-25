// The words for a refused download folder, from the shape of the refusal and
// never from the engine's message, which starts with the setting's key.

import { endSentence, engineData, reasonOf } from "../engine/errors";
import { message } from "../i18n";

const FOLDER_KEY = "storage.default_dir";

/** Read when a refusal is worded, since the window's language is set just before the first render. */
export const folderUnusable = () => message("settings-folder-unusable");

/** An `invalid_input` the engine gives with no structure, or naming the download folder, is a folder that is not usable: the engine sends no rule for it yet (issue #400), so nothing else tells it from another stored setting failing its re-check. Any other kind of refusal, or one naming another setting, is not the folder's. */
export function isFolderRefusal(error: unknown): boolean {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.locked !== undefined) {
    return false;
  }
  const isNamed = data.rule !== undefined || data.field !== undefined;
  const isStructured = isNamed || data.allowed !== undefined;
  return !isStructured && (data.path === undefined || data.path === FOLDER_KEY);
}

/** The wording for a refused change that included the download folder; `undefined` when `error` is not an engine refusal this words, so the caller shows its reason as before. */
export function folderRefusal(error: unknown): string | undefined {
  const data = engineData(error);
  if (data === undefined || data.locked !== undefined) {
    return undefined;
  }
  if (data.kind === "invalid_input") {
    return isFolderRefusal(error) ? folderUnusable() : undefined;
  }
  return message("settings-folder-refused", { reason: endSentence(reasonOf(error)) });
}
