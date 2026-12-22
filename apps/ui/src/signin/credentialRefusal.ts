// Where the engine refused credentials, and what the window says about it. The
// engine names the field (`data.field`) and where in the call it sits
// (`data.path`), never the value; the sentences are the window's own.

import { engineData, reasonOf } from "../engine/errors";

/** A credential field, or the permission to send them unencrypted. */
export type RefusedPlace = "userName" | "password" | "token" | "unencrypted";

export interface CredentialRefusal {
  /** The field the sentence belongs under; absent for one that belongs to the whole sheet. */
  place?: RefusedPlace;
  text: string;
}

const PATH = /^(?:options\.)?credentials(?:\.(userName|password|token))?$/;

const FIELD_TEXT: Readonly<Record<Exclude<RefusedPlace, "unencrypted">, string>> = {
  userName: "This user name can't be used. It can't be empty or hold a colon or a control character, and is at most 8 KiB.",
  password: "This password can't be used. It can't hold a control character and is at most 8 KiB.",
  token: "This token can't be used. Use letters, digits, and -._~+/ only, then any = signs, at most 8 KiB.",
};

const UNENCRYPTED_TEXT = "This link is not encrypted, so a sign-in can only be sent to it if you allow that.";
const KEYCHAIN_LOCKED = "Bitwire couldn't reach the system keychain to keep the sign-in. Unlock it, then try again.";
const KEYCHAIN_UNREADABLE = "Bitwire can't keep the sign-in: the system keychain holds its key in a form it can't read.";

/** The place a refusal of `credentials` names, from its path. */
function placeOf(path: string | undefined): RefusedPlace | undefined {
  const found = path === undefined ? null : PATH.exec(path);
  if (found === null) {
    return undefined;
  }
  return (found[1] as RefusedPlace | undefined) ?? "unencrypted";
}

function keychainText(detail: string | undefined): string | undefined {
  if (detail === "credentials_unavailable") {
    return KEYCHAIN_LOCKED;
  }
  return detail === "credentials_unreadable" ? KEYCHAIN_UNREADABLE : undefined;
}

/** What to say of a failed `job.update`: by field and path, or by the keychain's detail, else the engine's reason. */
export function refusalOf(error: unknown): CredentialRefusal {
  const data = engineData(error);
  const place = data?.field === "credentials" ? placeOf(data.path) : undefined;
  if (place !== undefined) {
    return { place, text: place === "unencrypted" ? UNENCRYPTED_TEXT : FIELD_TEXT[place] };
  }
  return { text: keychainText(data?.error?.detail) ?? reasonOf(error) };
}
