// What a failed sign-in asks of the person (FEATURES §5 "Detail pane"): which
// kind of credentials, from which site, and what to warn about.

import type { AuthChallenge, AuthScheme, JobErrorView } from "../engine/rpc.gen";

/** The credentials the sheet asks for: a user name and password, or a token. */
export type CredentialKind = "password" | "token";

/** Details whose failure a sign-in can fix; no detail is a plain `auth_required`. */
const SIGNABLE: ReadonlySet<string | undefined> = new Set([undefined, "sign_in_needed", "sign_in_rejected"]);

/**
 * A password answers Basic and Digest, so it is asked for whenever either is
 * offered; a token answers Bearer only, so it is asked for when Bearer is all
 * that is offered. A server that offers nothing Bitwire answers has no kind.
 */
export function kindFor(schemes: readonly AuthScheme[]): CredentialKind | undefined {
  if (schemes.some((scheme) => scheme === "basic" || scheme === "digest")) {
    return "password";
  }
  return schemes.includes("bearer") ? "token" : undefined;
}

/** The server asked the job for a sign-in that a person can give: not a proxy's, and not one the job's credentials may not go to. */
export function isSignInRequest(error: JobErrorView | undefined): boolean {
  return error?.kind === "auth_required" && SIGNABLE.has(error.detail);
}

/** The credentials a failed job's sign-in asks for; none when no sign-in fixes it, or when there is no challenge to answer. */
export function askedKind(error: JobErrorView | undefined): CredentialKind | undefined {
  if (error?.challenge === undefined || !isSignInRequest(error)) {
    return undefined;
  }
  return kindFor(error.challenge.schemes);
}

/** The origin of a link, or `undefined` for text that is no link. */
export function originOf(link: string): string | undefined {
  try {
    const { origin } = new URL(link);
    return origin === "null" ? undefined : origin;
  } catch {
    return undefined;
  }
}

/** Whom the sheet says is asking, and what it warns about. */
export interface Ask {
  kind: CredentialKind;
  /** The origin that asked, as the engine reported it; absent without a challenge. */
  origin?: string;
  /** The server's own text. */
  realm?: string;
  /** The origin of the job's link, which is the only one that is sent credentials. */
  linkOrigin?: string;
  /** The origin that asked is not the link's, as after a redirect. */
  isOtherSite: boolean;
  /** The link is `http`, so anyone on the way can read what is sent. */
  isUnencrypted: boolean;
}

/** Characters that reorder the text around them, which would let a realm pass for something else. */
const BIDI_CONTROLS = /[\u061C\u200E\u200F\u202A-\u202E\u2066-\u2069]/g;

function challengeOrigin(challenge: AuthChallenge | undefined): string | undefined {
  return challenge === undefined ? undefined : (originOf(challenge.origin) ?? challenge.origin);
}

/** The sheet's content for a job's failure; `undefined` when no sign-in is offered. */
export function askOf(error: JobErrorView | undefined, link: string): Ask | undefined {
  const kind = askedKind(error);
  if (kind === undefined) {
    return undefined;
  }
  const origin = challengeOrigin(error?.challenge);
  const linkOrigin = originOf(link);
  return {
    kind,
    ...(origin === undefined ? {} : { origin }),
    ...(error?.challenge?.realm === undefined ? {} : { realm: error.challenge.realm.replace(BIDI_CONTROLS, "") }),
    ...(linkOrigin === undefined ? {} : { linkOrigin }),
    isOtherSite: origin !== undefined && origin !== linkOrigin,
    isUnencrypted: linkOrigin?.startsWith("http:") === true,
  };
}
