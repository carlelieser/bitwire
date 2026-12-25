// FEATURES §5 "Detail pane".

import type { AuthScheme, CredentialsScheme, JobErrorView } from "../engine/rpc.gen";
import { originOf } from "../request/signIn";
import { keep } from "../text/invisible";
import { maySendTo } from "./origins";

/** No detail is a plain `auth_required`. */
const SIGNABLE: ReadonlySet<string | undefined> = new Set([undefined, "sign_in_needed", "sign_in_rejected"]);

/** A password answers Basic and Digest (the engine picks the strongest), a token answers Bearer. */
export function kindsFor(schemes: readonly AuthScheme[]): CredentialsScheme[] {
  const hasPassword = schemes.some((scheme) => scheme === "basic" || scheme === "digest");
  const kinds: CredentialsScheme[] = hasPassword ? ["password"] : [];
  return schemes.includes("bearer") ? [...kinds, "bearer"] : kinds;
}

/** Not a proxy's sign-in, and not one the job's credentials may not go to. */
export function isSignInRequest(error: JobErrorView | undefined): boolean {
  return error?.kind === "auth_required" && SIGNABLE.has(error.detail);
}

export function askedKinds(error: JobErrorView | undefined): CredentialsScheme[] {
  if (error?.challenge === undefined || !isSignInRequest(error)) {
    return [];
  }
  return kindsFor(error.challenge.schemes);
}

export interface Ask {
  /** What the person may choose to give, as offered: one or both, a password first. */
  kinds: CredentialsScheme[];
  /** The origin of the job's link: the one the credentials are sent to. */
  receiver: string;
  /** The origin that asked, when it is not the receiver but its `https` upgrade. */
  upgradedTo?: string;
  /** The server's own text. */
  realm?: string;
  /** The link is `http`, so anyone on the way can read what is sent. */
  isUnencrypted: boolean;
}

/** As many characters of a realm as the engine keeps. */
export const MAX_REALM_CHARS = 128;

/**
 * The server's realm as the sheet shows it: without what the rule for
 * invisible characters removes, which could reorder, hide, or break up the
 * realm so that it passes for something else, cut to length; nothing when
 * that leaves nothing.
 */
export function shownRealm(realm: string | undefined): string | undefined {
  const shown = keep([...keep(realm ?? "")].slice(0, MAX_REALM_CHARS).join("")).trim();
  return shown === "" ? undefined : shown;
}

/**
 * `undefined` when no sign-in is offered, which includes a site the link's
 * credentials would never be sent to: a client never asks for a password that
 * could not be sent.
 */
export function askOf(error: JobErrorView | undefined, link: string): Ask | undefined {
  const kinds = askedKinds(error);
  const challenge = error?.challenge;
  if (kinds.length === 0 || challenge === undefined || !maySendTo(link, challenge.origin)) {
    return undefined;
  }
  const receiver = originOf(link);
  const asker = originOf(challenge.origin);
  const realm = shownRealm(challenge.realm);
  return {
    kinds,
    receiver,
    ...(asker === receiver ? {} : { upgradedTo: asker }),
    ...(realm === undefined ? {} : { realm }),
    isUnencrypted: receiver.startsWith("http:"),
  };
}
