// What the add dialog's alert says when the engine refuses the add (FEATURES
// §5 "Add dialog": Engine rejects the add). A credential store failure is
// worded from its data, and a refused folder from its rule; any other
// refusal shows the engine's reason as sent.

import { fullSentence } from "../engine/dataFolder";
import { engineData, reasonOf } from "../engine/errors";
import type { FailureDetail } from "../engine/rpc.gen";
import type { Words } from "../i18n";
import { folderWords } from "../settings/folderRefusal";

const DETAILS: Readonly<Partial<Record<FailureDetail, string>>> = {
  credentials_unavailable: "Bitwire couldn't reach the system keychain to keep the cookies and headers. Unlock it, then try again.",
  credentials_unreadable: "Bitwire can't keep new cookies and headers: the system keychain holds their key in a form it can't read.",
};

const OVERWRITE_NEEDS_NAME = "Overwrite needs the name of the file to replace. Type it in the row's Name field, or turn Overwrite off.";

/** The text of the alert at the top of the dialog. */
export function addFailure(error: unknown): Words {
  const data = engineData(error);
  if (data?.field === "conflict") {
    return OVERWRITE_NEEDS_NAME;
  }
  const detail = data?.error?.detail;
  const full = fullSentence("add-data-folder-full", error);
  return full ?? (detail === undefined ? undefined : DETAILS[detail]) ?? folderWords(error) ?? reasonOf(error);
}
