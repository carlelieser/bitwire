// The Advanced section's sign-in (FEATURES F-2.6, §5 "Advanced"): a user name
// and password, or a bearer token. What is typed lives in a draft while its
// form is open; of a saved sign-in the engine reports only its kind and
// whether it may cross an unencrypted link, never a value.

import type { CredentialsParams, CredentialsScheme, CredentialsView } from "../engine/rpc.gen";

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

/** The sign-in to send, as typed and untrimmed; nothing while the chosen kind has nothing typed. */
export function signInParams(draft: SignInDraft): CredentialsParams | undefined {
  const allow = draft.allowUnencrypted ? { allowUnencrypted: true } : {};
  if (draft.scheme === "bearer") {
    return draft.token === "" ? undefined : { scheme: "bearer", token: draft.token, ...allow };
  }
  return draft.userName === "" && draft.password === "" ? undefined : { scheme: "password", userName: draft.userName, password: draft.password, ...allow };
}

/** Whether what is typed could be a whole sign-in: a user name and a password, or a token. */
export function isSignInComplete(draft: SignInDraft): boolean {
  return draft.scheme === "bearer" ? draft.token !== "" : draft.userName !== "" && draft.password !== "";
}

export const SAVED_WORD = "Saved";

/** The box that lets a sign-in cross an `http` link, worded alike wherever it or its refusal is said. */
export const ALLOW_UNENCRYPTED = "Allow sending it unencrypted";

/** The warning wherever a sign-in is typed for an `http` link. */
export const UNENCRYPTED_WARNING = `This link uses http, so anyone on the network could read the sign-in. It is sent only if you choose ${ALLOW_UNENCRYPTED}.`;

/** What a saved sign-in that may cross an unencrypted link says of it. */
export const ALLOWED_UNENCRYPTED = "It may be sent over an unencrypted link.";

/** Whether a link is `http`, which carries a sign-in only when the person allows it. */
export function isUnencrypted(link: string | undefined): boolean {
  return link !== undefined && URL.parse(link)?.protocol === "http:";
}

/** The site a link goes to (scheme, host, and port); a link that has none is its own. */
export function originOf(link: string): string {
  const origin = URL.parse(link)?.origin;
  return origin === undefined || origin === "null" ? link : origin;
}

/** What the field says of a link that holds its own login. */
export const LINK_LOGIN_NOTE = "This link holds a user name and password. Bitwire signs in with them unless you type a sign-in here, and keeps them out of the link it saves.";

/** The same, for an `http` link: the engine sends that login unencrypted whatever the box says, since the person wrote it into the link. */
export const LINK_LOGIN_UNENCRYPTED_NOTE = `This link holds a user name and password and uses http, so Bitwire will send them unencrypted, and anyone on the network could read them. Use an https link, or type a sign-in here, and the ${ALLOW_UNENCRYPTED} box then decides.`;

/** Whether a link holds a user name of its own, with or without a password: the engine moves that login into the job's sign-in, and drops a password that has no user name. */
export function hasLinkLogin(link: string): boolean {
  const url = URL.parse(link);
  return url !== null && url.username !== "";
}

/** The link as it may be shown: without the user name and password it holds. */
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
