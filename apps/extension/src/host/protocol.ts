/** The extension's side of the native-messaging protocol. */

/** The host's name in its native-messaging manifest. */
export const HOST_NAME = "bitwire.nmhost";

/** One integer; a host and an extension work when theirs are equal. */
export const PROTOCOL_VERSION = 1;

/** The host refuses an inbound frame over 1 MiB. */
export const MAX_FRAME_BYTES = 1_048_576;

/** At most this many requests wait for a reply on one port. */
export const MAX_IN_FLIGHT = 8;

export interface CaptureInput {
  input: string;
  name?: string;
}

export interface RequestHeader {
  name: string;
  value: string;
}

/** The request options a capture may send. */
export interface CaptureOptions {
  cookies?: string;
  headers?: RequestHeader[];
  userAgent?: string;
  referrer?: string;
}

export type SiteRule = "always" | "never" | "default";

/** `main`, `job/<id>` or `add/<intake id>`. */
export type Route = "main" | `job/${string}` | `add/${string}`;

/** Placeholder shape: `probe` has no defined payload and `key` no defined type. */
export interface CaptureBody {
  inputs: CaptureInput[];
  options?: CaptureOptions;
  key?: string;
}

/** A request before the session gives it an id. */
export type RequestBody =
  | { type: "hello"; protocol: number }
  | ({ type: "capture" } & CaptureBody)
  | ({ type: "probe" } & CaptureBody)
  | { type: "listRecent"; limit?: number }
  | { type: "getSettings" }
  | { type: "setSiteRule"; site: string; rule: SiteRule }
  | { type: "open"; route: Route };

export type RequestType = RequestBody["type"];

export type Request = RequestBody & { id: number };

/** The host's answer to `hello`. */
export interface HelloInfo {
  protocol: number;
  app: string;
  engine: string;
}

/** `{ kind, … }`: `invalid`, `unreachable` and `busy` are the named kinds; others pass through. */
export interface HostError {
  kind: string;
  details: Readonly<Record<string, unknown>>;
}

export type Outcome =
  | { type: "result"; result: unknown }
  | { type: "error"; error: HostError };

export interface Reply {
  id: number;
  outcome: Outcome;
}

export type Result<T, E> = { ok: true; value: T } | { ok: false; error: E };

export type EncodeError =
  | { kind: "bad_id"; id: number }
  | { kind: "bad_route"; route: string }
  | { kind: "too_large"; bytes: number }
  | { kind: "unserializable"; reason: string };

export type DecodeError = { kind: "malformed"; reason: string };
