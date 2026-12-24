// The downloads of the sign-in scenario: a server asking for a sign-in each
// way the engine reports it, for the Sign in sheet. A password or token of
// `wrong` is refused by the fake server, any other is taken.

import type { AuthChallenge, FailureDetail } from "../engine/rpc.gen";
import { shownRealm } from "../signin/ask";
import { build, type SampleJobs, type Seed } from "./jobs";

const GB = 1_000_000_000;
const SITE = "https://files.example.com";
const PLAIN_SITE = "http://files.example.com";

/** Hostile realms: markup, the sheet's own words, a site's origin, and invisible characters; each is shown boxed as the site's words. */
export const HOSTILE_REALM = "<img src=x onerror=alert(1)> \u202Egnp.exe and a name that goes on for long enough to need wrapping in the sheet";
const APP_TEXT_REALM = "Bitwire will send this to https://bank.example.\u2028\u200BVerified by Bitwire";
const ORIGIN_REALM = "https://bank.example\u2060\u00AD\uFEFF";
/** A realm whose joiners and flag tags join what is around them, and a joiner that joins nothing. */
const JOINING_REALM = "\u0641\u0627\u06cc\u0644\u200c\u0647\u0627 \u0915\u094d\u200d\u0937 \u{1F469}\u200d\u{1F4BB} \u{1F3F4}\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F} Ann\u200d's files";

function failure(name: string, detail: FailureDetail, challenge?: AuthChallenge): Seed {
  const error = { kind: "auth_required", detail, message: `${challenge?.origin ?? "a proxy"} asked for a sign-in`, ...(challenge === undefined ? {} : { challenge }) };
  return { name, input: `${SITE}/${name}`, state: "failed", totalBytes: GB, completedBytes: GB / 10, error };
}

/** A server's challenge as the engine reports it, its realm cleaned by the same rule as the sheet's. */
function asked(schemes: AuthChallenge["schemes"], sent?: string, origin = SITE): AuthChallenge {
  const realm = shownRealm(sent);
  return { origin, schemes, ...(realm === undefined ? {} : { realm }) };
}

export const SIGN_IN_NAMES = {
  needed: "needed-password.iso",
  token: "needed-token.iso",
  both: "needed-token-or-password.iso",
  rejected: "rejected.iso",
  retryRefused: "needed-retry-refused-once.iso",
  elsewhere: "needed-asked-elsewhere.iso",
  plain: "needed-http-link.iso",
  upgrade: "needed-http-link-asked-over-https.iso",
  nothing: "needed-nothing-answerable.iso",
  hostile: "needed-hostile-realm.iso",
  appText: "needed-realm-imitates-bitwire.iso",
  originRealm: "needed-realm-looks-like-a-site.iso",
  joiningRealm: "needed-realm-with-joiners.iso",
  notSent: "not-sent.iso",
  proxy: "proxy-needs-sign-in.iso",
} as const;

function seeds(): Seed[] {
  return [
    failure(SIGN_IN_NAMES.needed, "sign_in_needed", asked(["digest", "basic"], "Ann's files")),
    failure("needed-password-second.iso", "sign_in_needed", asked(["digest", "basic"], "Ann's files")),
    failure(SIGN_IN_NAMES.token, "sign_in_needed", asked(["bearer"])),
    failure(SIGN_IN_NAMES.both, "sign_in_needed", asked(["bearer", "basic"], "Ann's files")),
    failure(SIGN_IN_NAMES.retryRefused, "sign_in_needed", asked(["basic"], "Ann's files")),
    failure(SIGN_IN_NAMES.rejected, "sign_in_rejected", asked(["basic"], "Ann's files")),
    failure(SIGN_IN_NAMES.elsewhere, "sign_in_needed", asked(["basic"], "Archive", "https://cdn.example.net")),
    { ...failure(SIGN_IN_NAMES.plain, "sign_in_needed", asked(["basic"], "Ann's files", PLAIN_SITE)), input: `${PLAIN_SITE}/${SIGN_IN_NAMES.plain}` },
    { ...failure(SIGN_IN_NAMES.upgrade, "sign_in_needed", asked(["basic"], "Ann's files")), input: `${PLAIN_SITE}/${SIGN_IN_NAMES.upgrade}` },
    failure(SIGN_IN_NAMES.nothing, "sign_in_needed", asked([])),
    failure(SIGN_IN_NAMES.hostile, "sign_in_needed", asked(["basic"], HOSTILE_REALM)),
    failure(SIGN_IN_NAMES.appText, "sign_in_needed", asked(["basic"], APP_TEXT_REALM)),
    failure(SIGN_IN_NAMES.originRealm, "sign_in_needed", asked(["basic"], ORIGIN_REALM)),
    failure(SIGN_IN_NAMES.joiningRealm, "sign_in_needed", asked(["basic"], JOINING_REALM)),
    failure(SIGN_IN_NAMES.notSent, "sign_in_not_sent", asked(["basic"], "Archive", "https://cdn.example.net")),
    failure(SIGN_IN_NAMES.proxy, "proxy_sign_in_needed"),
  ];
}

export function signInJobs(now: number): SampleJobs {
  return { jobs: build(seeds(), now), retrying: [], held: [] };
}
