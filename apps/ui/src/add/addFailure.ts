// What the add dialog's alert says when the engine refuses the add (FEATURES
// §5 "Add dialog": Engine rejects the add). A credential store failure is
// worded from its data; any other refusal shows the engine's reason as sent.

import { engineData, reasonOf } from "../engine/errors";
import type { FailureDetail } from "../engine/rpc.gen";

const DETAILS: Readonly<Partial<Record<FailureDetail, string>>> = {
  credentials_unavailable: "Bitwire couldn't reach the system keychain to keep the cookies and headers. Unlock it, then try again.",
  credentials_unreadable: "Bitwire can't keep new cookies and headers: the key for the saved ones is missing from the system keychain.",
};

/** The text of the alert at the top of the dialog. */
export function addFailure(error: unknown): string {
  const detail = engineData(error)?.error?.detail;
  return (detail === undefined ? undefined : DETAILS[detail]) ?? reasonOf(error);
}
