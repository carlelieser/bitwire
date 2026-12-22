// What a failed sign-in asks of the person (FEATURES §5 "Detail pane"): which
// kind of credentials, from which site, and what to warn about.

import type { AuthScheme, JobErrorView } from "../engine/rpc.gen";
import { maySendTo, originOf } from "./origins";

/** The credentials the sheet asks for: a user name and password, or a token. */
export type CredentialKind = "password" | "token";

/** Details whose failure a sign-in can fix; no detail is a plain `auth_required`. */
const SIGNABLE: ReadonlySet<string | undefined> = new Set([undefined, "sign_in_needed", "sign_in_rejected"]);

/**
 * The kinds the schemes offered can be answered with, a password first: a
 * password answers Basic and Digest (the engine picks the strongest), a token
 * answers Bearer. A server that offers nothing Bitwire answers has none.
 */
export function kindsFor(schemes: readonly AuthScheme[]): CredentialKind[] {
  const hasPassword = schemes.some((scheme) => scheme === "basic" || scheme === "digest");
  const kinds: CredentialKind[] = hasPassword ? ["password"] : [];
  return schemes.includes("bearer") ? [...kinds, "token"] : kinds;
}

/** The server asked the job for a sign-in that a person can give: not a proxy's, and not one the job's credentials may not go to. */
export function isSignInRequest(error: JobErrorView | undefined): boolean {
  return error?.kind === "auth_required" && SIGNABLE.has(error.detail);
}

/** The credentials a failed job's sign-in may be given; none when no sign-in fixes it, or when there is no challenge to answer. */
export function askedKinds(error: JobErrorView | undefined): CredentialKind[] {
  if (error?.challenge === undefined || !isSignInRequest(error)) {
    return [];
  }
  return kindsFor(error.challenge.schemes);
}

/** Whom the sheet says receives the sign-in, who asked, and what it warns about. */
export interface Ask {
  /** What the person may choose to give, as offered: one or both, a password first. */
  kinds: CredentialKind[];
  /** The origin of the job's link: the one the credentials are sent to. */
  receiver: string;
  /** The origin that asked, when it is not the receiver but its `https` upgrade. */
  upgradedTo?: string;
  /** The server's own text. */
  realm?: string;
  /** The link is `http`, so anyone on the way can read what is sent. */
  isUnencrypted: boolean;
}

/**
 * Invisible formatting (bidirectional controls, zero-width characters, word
 * joiner, byte order mark, soft hyphen), control characters, and line and
 * paragraph separators: each could reorder, hide, or break up the realm so
 * that it passes for something else.
 */
const UNSHOWN = /[\p{Cf}\p{Cc}\p{Zl}\p{Zp}]/gu;

/** As many characters of a realm as the engine keeps (F-2.6). */
export const MAX_REALM_CHARS = 128;

/** The server's realm as the sheet shows it: without what is not shown, cut to length; nothing when that leaves nothing. */
export function shownRealm(realm: string | undefined): string | undefined {
  const shown = [...(realm ?? "").replace(UNSHOWN, "")].slice(0, MAX_REALM_CHARS).join("").trim();
  return shown === "" ? undefined : shown;
}

/**
 * The sheet's content for a job's failure; `undefined` when no sign-in is
 * offered, which includes a site the link's credentials would never be sent
 * to: a client never asks for a password that could not be sent (F-2.6).
 */
export function askOf(error: JobErrorView | undefined, link: string): Ask | undefined {
  const kinds = askedKinds(error);
  const challenge = error?.challenge;
  const receiver = originOf(link);
  if (kinds.length === 0 || challenge === undefined || receiver === undefined) {
    return undefined;
  }
  if (!maySendTo(link, challenge.origin)) {
    return undefined;
  }
  const asker = originOf(challenge.origin) ?? challenge.origin;
  const realm = shownRealm(challenge.realm);
  return {
    kinds,
    receiver,
    ...(asker === receiver ? {} : { upgradedTo: asker }),
    ...(realm === undefined ? {} : { realm }),
    isUnencrypted: receiver.startsWith("http:"),
  };
}
