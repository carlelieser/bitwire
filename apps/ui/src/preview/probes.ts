// What the fake server says about a link, chosen by words in it.

import type { ErrorCause, ErrorData, ProbeResult, RequestParams } from "../engine/rpc.gen";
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
  ["needs-sign-in", { kind: "auth_required", status: 401 }, (host) => `${host} answered 401 Unauthorized`],
  [
    "untrusted",
    { kind: "tls", detail: "untrusted_certificate" },
    (host) => `TLS with ${host} failed: client error (Connect): invalid peer certificate: UnknownIssuer`,
  ],
  ["withdrawn", { kind: "tls", detail: "revoked_certificate" }, (host) => `the certificate of ${host} was withdrawn by the authority that issued it`],
  ["revocation-unknown", { kind: "tls", detail: "revocation_unknown" }, (host) => `bitwire couldn't check whether the certificate of ${host} is still valid`],
];

/** How long the engine waits for a connection before it answers `connections_in_use`. */
const PROBE_WAIT_MS = 5000;

/** How long a quiet host asks to be left alone, in seconds. */
const QUIET_S = 30;

/** A probe the engine does not send, by a word in the link: its refusal's data, the engine's message, and how long the engine waits first. */
const BUSY: readonly (readonly [string, () => ErrorData, string, number])[] = [
  ["host-busy", () => ({ kind: "connections_in_use", limit: "host" }), "every connection the host's limit allows stayed in use", PROBE_WAIT_MS],
  ["all-busy", () => ({ kind: "connections_in_use", limit: "global" }), "every connection the global limit allows stayed in use", PROBE_WAIT_MS],
  ["host-quiet", () => ({ kind: "host_busy", retryAt: Math.floor(Date.now() / 1000) + QUIET_S }), "the host asked to wait", 0],
];

/** How long the engine holds a probe of `input` before it answers: a busy host's connections are waited for. */
export function probeWaitMs(input: string): number {
  return BUSY.find(([word]) => input.includes(word))?.[3] ?? 0;
}

/** The words of the links a probe gets past: the 403 with a cookie, the 401 with a sign-in. */
const OPENED_BY: readonly (readonly [string, (options: RequestParams | undefined) => boolean])[] = [
  ["needs-cookie", (options) => (options?.cookies ?? "") !== ""],
  ["needs-sign-in", (options) => options?.credentials !== undefined],
];

export function probeOf(input: string, isDiscovering = false, options?: RequestParams): ProbeResult {
  const isOpened = (word: string) => OPENED_BY.some(([opened, opens]) => opened === word && opens(options));
  const busy = BUSY.find(([word]) => input.includes(word));
  if (busy !== undefined) {
    throw refused(busy[1](), busy[2]);
  }
  const failure = FAILURES.find(([word]) => input.includes(word) && !isOpened(word));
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

/** What the engine knows of a link it adds: it adds without probing, so a link a probe would refuse is added knowing nothing, to fail when it runs. */
export function factsAtAdd(input: string): Partial<ProbeResult> {
  try {
    return probeOf(input);
  } catch {
    return {};
  }
}
