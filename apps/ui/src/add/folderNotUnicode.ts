// A folder whose name is not valid text (#598, P-146): worded from the
// refusal's kind and field alone, never from the engine's message, and
// never with the folder's path.

import { engineData } from "../engine/errors";
import { message } from "../i18n";
import { AddFailure } from "./submit";

/** The Folder field's words for `error` when it is the engine's `folder_not_unicode`; `undefined` for any other refusal. */
export function folderNotUnicodeText(error: unknown): string | undefined {
  const data = engineData(error instanceof AddFailure ? error.cause : error);
  if (data?.kind !== "invalid_input" || data.detail !== "folder_not_unicode") {
    return undefined;
  }
  return data.field === "storage.default_dir" ? message("add-system-folder-not-unicode") : message("add-folder-not-unicode");
}
