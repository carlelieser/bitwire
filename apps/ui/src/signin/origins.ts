// Where a job's credentials may go, as the engine decides it
// (`request_rules::may_send_to`, FEATURES F-2.6): the origin of the job's own
// link, or, from an `http` link, the same host upgraded to `https`, both on
// their scheme's default port. No other origin gets them.

/** The origin of a link, or `undefined` for text that is no link. */
export function originOf(link: string): string | undefined {
  const origin = URL.parse(link)?.origin;
  return origin === undefined || origin === "null" ? undefined : origin;
}

function isUpgrade(bound: URL, hop: URL): boolean {
  const isSecured = bound.protocol === "http:" && hop.protocol === "https:";
  const isDefaultPort = bound.port === "" && hop.port === "";
  return isSecured && isDefaultPort && bound.hostname === hop.hostname;
}

/**
 * Whether credentials given for `link` may be sent to `origin`. Over `http`
 * the engine also needs `allowUnencrypted`, which the sign-in sheet asks for
 * before it sends anything, so an `http` link's own origin counts as one.
 */
export function maySendTo(link: string, origin: string): boolean {
  const bound = URL.parse(link);
  const hop = URL.parse(origin);
  if (bound === null || hop === null || originOf(link) === undefined) {
    return false;
  }
  return hop.origin === bound.origin || isUpgrade(bound, hop);
}
