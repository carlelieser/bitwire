// What is typed lives in a draft while its form is open; of a saved sign-in the
// engine reports only its kind and whether it may cross an unencrypted link,
// never a value (FEATURES §5 "Advanced").

import type { CredentialsParams, CredentialsScheme, CredentialsView } from "../engine/rpc.gen";
import { message } from "../i18n";

/** What was typed for a sign-in; both kinds are kept so switching back loses nothing, and only the chosen one is sent. */
export interface SignInDraft {
  scheme: CredentialsScheme;
  userName: string;
  password: string;
  token: string;
  allowUnencrypted: boolean;
}

export function blankSignIn(): SignInDraft {
  return { scheme: "password", userName: "", password: "", token: "", allowUnencrypted: false };
}

/** The start of a replacement for a saved sign-in: the same kind, and the same say on `http`, with nothing typed. */
export function replacementOf(saved: CredentialsView | undefined): SignInDraft {
  return saved === undefined ? blankSignIn() : { ...blankSignIn(), scheme: saved.scheme, allowUnencrypted: saved.allowUnencrypted };
}

export function signInParams(draft: SignInDraft): CredentialsParams | undefined {
  const allow = draft.allowUnencrypted ? { allowUnencrypted: true } : {};
  if (draft.scheme === "bearer") {
    return draft.token === "" ? undefined : { scheme: "bearer", token: draft.token, ...allow };
  }
  return draft.userName === "" && draft.password === "" ? undefined : { scheme: "password", userName: draft.userName, password: draft.password, ...allow };
}

export function isSignInComplete(draft: SignInDraft): boolean {
  return draft.scheme === "bearer" ? draft.token !== "" : draft.userName !== "" && draft.password !== "";
}

export function savedWord(): string {
  return message("request-saved");
}

/** The box that lets a sign-in cross an `http` link, worded alike wherever it or its refusal is said. */
export function allowUnencrypted(): string {
  return message("request-allow-unencrypted");
}

export function unencryptedWarning(): string {
  return message("request-unencrypted-warning", { allow: allowUnencrypted() });
}

export function allowedUnencrypted(): string {
  return message("request-allowed-unencrypted");
}

export function isUnencrypted(link: string | undefined): boolean {
  return link !== undefined && URL.parse(link)?.protocol === "http:";
}

export function originOf(link: string): string {
  const origin = URL.parse(link)?.origin;
  return origin === undefined || origin === "null" ? link : origin;
}

export function linkLoginNote(): string {
  return message("request-link-login-note");
}

/** The same, for an `http` link: the engine sends that login unencrypted whatever the box says, since the person wrote it into the link. */
export function linkLoginUnencryptedNote(): string {
  return message("request-link-login-unencrypted-note", { allow: allowUnencrypted() });
}

/** Whether a link holds a user name of its own, with or without a password: the engine moves that login into the job's sign-in, and drops a password that has no user name. */
export function hasLinkLogin(link: string): boolean {
  const url = URL.parse(link);
  return url !== null && url.username !== "";
}

export function linkWithoutLogin(link: string): string {
  const url = URL.parse(link);
  if (url === null || (url.username === "" && url.password === "")) {
    return link;
  }
  url.username = "";
  url.password = "";
  return url.href;
}

/** Whether the link's own login is what signs in, over `http`: nothing typed replaces it, and the engine sends it unencrypted. */
export function isLoginSentUnencrypted(link: string | undefined, draft: SignInDraft | undefined): boolean {
  const isTyped = draft !== undefined && signInParams(draft) !== undefined;
  return link !== undefined && !isTyped && isUnencrypted(link) && hasLinkLogin(link);
}
