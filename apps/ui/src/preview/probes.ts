// What the fake server says about a link, chosen by words in it.

import type { ErrorCause, ProbeResult, RequestParams } from "../engine/rpc.gen";
import { refused } from "./refusals";

const MB = 1_000_000;
const GB = 1_000 * MB;

/** The first word found in the link decides; any other link is 700 MB. */
const BY_WORD: readonly (readonly [string, number | undefined])[] = [
  ["huge", 40 * GB],
  ["big", 4.7 * GB],
  ["small", 3 * MB],
  ["unknown-size", undefined],
];

const DEFAULT_SIZE = 700 * MB;

/** How the HTTP adapter fails a probe, by a word in the link: its data, then its message for the host. */
const FAILURES: readonly (readonly [string, ErrorCause, (host: string) => string])[] = [
  ["broken", { kind: "no_source", status: 404 }, (host) => `${host} answered 404 Not Found`],
  [
    "unresolvable",
    { kind: "network", detail: "unresolved_host" },
    (host) => `request to ${host} failed: client error (Connect): dns error: failed to lookup address information: nodename nor servname provided, or not known`,
  ],
  ["needs-cookie", { kind: "no_source", status: 403 }, (host) => `${host} answered 403 Forbidden`],
  [
    "untrusted",
    { kind: "tls", detail: "untrusted_certificate" },
    (host) => `TLS with ${host} failed: client error (Connect): invalid peer certificate: UnknownIssuer`,
  ],
];

/** The word of a link the server answers 403 to until the probe sends a cookie. */
const COOKIE_WALL = "needs-cookie";

export function probeOf(input: string, options?: RequestParams): ProbeResult {
  const hasCookie = (options?.cookies ?? "") !== "";
  const failure = FAILURES.find(([word]) => input.includes(word) && !(word === COOKIE_WALL && hasCookie));
  if (failure !== undefined) {
    const [, cause, message] = failure;
    throw refused({ kind: "invalid_input", error: cause }, message(URL.parse(input)?.host ?? input));
  }
  const found = BY_WORD.find(([word]) => input.includes(word));
  const size = found === undefined ? DEFAULT_SIZE : found[1];
  const suggestedName = URL.parse(input)?.pathname.split("/").filter((part) => part.length > 0).pop();
  return { hasRanges: true, mime: "application/octet-stream", ...(size === undefined ? {} : { size }), ...(suggestedName === undefined ? {} : { suggestedName }) };
}
