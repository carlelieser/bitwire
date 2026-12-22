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

const KIND_WORDS: Readonly<Record<CredentialsScheme, string>> = { password: "A user name and password", bearer: "A token" };

/** What a saved sign-in is, in words, without a value: "A user name and password are saved. Neither is shown." */
export function signInSummary(saved: CredentialsView | undefined): string | undefined {
  if (saved === undefined) {
    return undefined;
  }
  const words = saved.scheme === "bearer" ? "A token is saved. It is not shown." : `${KIND_WORDS.password} are saved. Neither is shown.`;
  return saved.allowUnencrypted ? `${words} It may be sent over an unencrypted link.` : words;
}

/** Whether a link is `http`, which carries a sign-in only when the person allows it. */
export function isUnencrypted(link: string | undefined): boolean {
  return link !== undefined && URL.parse(link)?.protocol === "http:";
}

/** Whether a link holds a user name or password of its own, which the engine moves into the job's sign-in. */
export function hasLinkLogin(link: string): boolean {
  const url = URL.parse(link);
  return url !== null && (url.username !== "" || url.password !== "");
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
