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

/** The media type a link with a word in it reports, which sorts a name without an extension; any other link reports none that sorts. */
const TYPE_BY_WORD: readonly (readonly [string, string])[] = [
  ["by-type-pdf", "application/pdf"],
  ["by-type-video", "video/x-matroska"],
];

const UNSORTED_TYPE = "application/octet-stream";

/** The SHA-256 of the empty file, which the fake server publishes. */
const PUBLISHED_SHA256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/** A `.sha256` file beside a link with "published" in it. */
function published(input: string, isDiscovering: boolean): Pick<ProbeResult, "publishedChecksum"> {
  const url = URL.parse(input);
  if (!isDiscovering || url === null || !input.includes("published")) {
    return {};
  }
  return { publishedChecksum: { checksum: `sha256:${PUBLISHED_SHA256}`, url: `${url.origin}${url.pathname}.sha256` } };
}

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

export function probeOf(input: string, isDiscovering = false, options?: RequestParams): ProbeResult {
  const hasCookie = (options?.cookies ?? "") !== "";
  const failure = FAILURES.find(([word]) => input.includes(word) && !(word === COOKIE_WALL && hasCookie));
  if (failure !== undefined) {
    const [, cause, message] = failure;
    throw refused({ kind: "invalid_input", error: cause }, message(URL.parse(input)?.host ?? input));
  }
  const found = BY_WORD.find(([word]) => input.includes(word));
  const size = found === undefined ? DEFAULT_SIZE : found[1];
  const mime = TYPE_BY_WORD.find(([word]) => input.includes(word))?.[1] ?? UNSORTED_TYPE;
  const suggestedName = URL.parse(input)?.pathname.split("/").filter((part) => part.length > 0).pop();
  const named = suggestedName === undefined ? {} : { suggestedName };
  return { hasRanges: true, mime, ...(size === undefined ? {} : { size }), ...named, ...published(input, isDiscovering) };
}
