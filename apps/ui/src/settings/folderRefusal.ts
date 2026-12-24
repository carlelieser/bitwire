// The words for a refused download folder, from the shape of the refusal and
// never from the engine's message, which starts with the setting's key.

import { engineData, reasonOf } from "../engine/errors";

export const FOLDER_UNUSABLE = "Choose a folder that exists and that Bitwire can save to.";

/** The wording for a refused change that included the download folder; `undefined` when `error` is not an engine refusal this words, so the caller shows its reason as before. */
export function folderRefusal(error: unknown): string | undefined {
  const data = engineData(error);
  if (data === undefined || data.locked !== undefined) {
    return undefined;
  }
  if (data.kind === "invalid_input") {
    const isStructured = data.allowed !== undefined || data.rule !== undefined || data.field !== undefined || data.path !== undefined;
    return isStructured ? undefined : FOLDER_UNUSABLE;
  }
  return `Bitwire couldn't use that folder: ${reasonOf(error)}`;
}
