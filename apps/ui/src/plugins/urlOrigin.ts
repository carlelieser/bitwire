// What a `url` setting reads as outside the settings an `admin` client
// edits (PLUGINS §7.3, §7.5): its origin alone. A path, query, or fragment
// can carry a token (a webhook address, `?token=`), so a client without
// `admin` scope is given no more, and every client's predicates read this
// same form so that they agree.

import { grantedHost } from "./grants";

/** `scheme://host`, with `:port` when the address names one, the host as a grant names it (§4); `''` for text with no host. */
export function urlOrigin(text: string): string {
  if (!URL.canParse(text)) {
    return "";
  }
  const url = new URL(text);
  const host = grantedHost(url);
  if (host === undefined) {
    return "";
  }
  return url.port === "" ? `${url.protocol}//${host}` : `${url.protocol}//${host}:${url.port}`;
}
