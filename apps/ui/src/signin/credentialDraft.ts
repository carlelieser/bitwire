// What is typed into the credential fields, and the credentials it makes.
// Self-contained: the sign-in sheet uses it, and the add dialog and the
// editor can take it as it is.

import type { CredentialsParams } from "../engine/rpc.gen";
import type { CredentialKind } from "./ask";

export interface CredentialDraft {
  userName: string;
  password: string;
  token: string;
}

export const EMPTY_DRAFT: CredentialDraft = { userName: "", password: "", token: "" };

/** Whether enough is typed to send: a user name, or a token. A password may be empty. */
export function isFilled(kind: CredentialKind, draft: CredentialDraft): boolean {
  return kind === "password" ? draft.userName.trim().length > 0 : draft.token.trim().length > 0;
}

/** The credentials the draft stands for; `allowUnencrypted` is sent only when the person allowed it. */
export function credentialsOf(kind: CredentialKind, draft: CredentialDraft, isUnencryptedAllowed: boolean): CredentialsParams {
  const allow = isUnencryptedAllowed ? { allowUnencrypted: true } : {};
  if (kind === "token") {
    return { scheme: "bearer", token: draft.token.trim(), ...allow };
  }
  return { scheme: "password", userName: draft.userName, password: draft.password, ...allow };
}
