// The engine's request option rules (bw-core `request_rules`), in its order
// and with its words, so the fake engine refuses what the real one refuses.

import type { EngineError } from "../engine/errors";
import type { CredentialsParams, ErrorField, LimitRule, RequestHeader } from "../engine/rpc.gen";
import { refused } from "./refusals";

const MAX_VALUE_BYTES = 8 * 1024;
const MAX_TOTAL_BYTES = 64 * 1024;
const MAX_HEADERS = 64;
const CONNECTIONS = { min: 1, max: 32 };
const RATES = { min: 1_000, max: 100_000_000_000 };

/** Headers with an option of their own, by lowercase name. */
const OWN_OPTION: ReadonlyMap<string, string> = new Map([
  ["cookie", "cookies"],
  ["user-agent", "userAgent"],
  ["referer", "referrer"],
]);

const SET_BY_BITWIRE: ReadonlySet<string> = new Set([
  "host",
  "range",
  "if-range",
  "accept-encoding",
  "want-repr-digest",
  "content-length",
  "transfer-encoding",
  "connection",
  "keep-alive",
  "te",
  "trailer",
  "upgrade",
  "proxy-authorization",
  "proxy-connection",
]);

const CONDITIONAL: ReadonlySet<string> = new Set(["if-none-match", "if-modified-since", "if-match", "if-unmodified-since", "expect"]);

const TOKEN = /^[A-Za-z0-9!#$%&'*+\-.^_`|~]+$/;
const TOKEN68 = /^[A-Za-z0-9\-._~+/]+=*$/;

/** A control character, as Rust's `char::is_control` finds one. */
const isControl = (letter: string): boolean => {
  const code = letter.codePointAt(0) ?? 0;
  return code < 0x20 || (code >= 0x7f && code <= 0x9f);
};
const PRINTABLE = /^[\t\x20-\x7e]*$/;

/** A refusal of the option at `path`, from the options object. */
export class Refusal {
  constructor(
    readonly field: ErrorField,
    readonly path: string,
    readonly reason: string,
    readonly rule?: LimitRule,
  ) {}

  /** The refusal as the engine sends it, its path under `prefix` when it has one. */
  toError(prefix?: string): EngineError {
    const path = prefix === undefined ? this.path : `${prefix}.${this.path}`;
    return refused({ kind: "invalid_input", field: this.field, path, ...(this.rule === undefined ? {} : { rule: this.rule }) }, this.reason);
  }
}

/** The values of a request context, as the engine checks them. */
export interface Values {
  headers: readonly RequestHeader[];
  cookies?: string;
  userAgent?: string;
  referrer?: string;
  credentials?: CredentialsParams;
}

const bytes = (text: string): number => new TextEncoder().encode(text).length;

function checkPrintable(field: ErrorField, path: string, what: string, value: string): void {
  if (bytes(value) > MAX_VALUE_BYTES) {
    throw new Refusal(field, path, `${what} may hold at most ${MAX_VALUE_BYTES / 1024} KiB`);
  }
  if (!PRINTABLE.test(value)) {
    throw new Refusal(field, path, `${what} may hold only printable ASCII characters`);
  }
}

function checkFilled(field: ErrorField, what: string, value: string, path: string = field): void {
  if (value.trim().length === 0) {
    throw new Refusal(field, path, `${what} must not be empty`);
  }
  checkPrintable(field, path, what, value);
}

function checkLength(path: string, what: string, value: string): void {
  if (bytes(value) > MAX_VALUE_BYTES) {
    throw new Refusal("credentials", path, `${what} may hold at most ${MAX_VALUE_BYTES / 1024} KiB`);
  }
}

/** Refuses credentials as the engine does, by their path under `credentials`. */
function checkCredentials(credentials: CredentialsParams): void {
  if (credentials.scheme === "bearer") {
    checkLength("credentials.token", "the token", credentials.token);
    if (!TOKEN68.test(credentials.token)) {
      throw new Refusal("credentials", "credentials.token", "the token may hold only letters, digits, and -._~+/, then any = signs");
    }
    return;
  }
  if (credentials.userName.trim().length === 0) {
    throw new Refusal("credentials", "credentials.userName", "the user name must not be empty");
  }
  checkText("credentials.userName", "the user name", credentials.userName);
  if (credentials.userName.includes(":")) {
    throw new Refusal("credentials", "credentials.userName", "the user name must not hold a colon");
  }
  checkText("credentials.password", "the password", credentials.password);
}

/** Refuses a user name or password past the length bound or with control characters; any script is taken. */
function checkText(path: string, what: string, value: string): void {
  checkLength(path, what, value);
  if ([...value].some(isControl)) {
    throw new Refusal("credentials", path, `${what} must not hold control characters`);
  }
}

function credentialBytes(credentials: CredentialsParams | undefined): number {
  if (credentials === undefined) {
    return 0;
  }
  return credentials.scheme === "bearer" ? bytes(credentials.token) : bytes(credentials.userName) + bytes(credentials.password);
}

function checkHeader(header: RequestHeader, index: number): void {
  const place = `headers[${index}]`;
  const name = `${place}.name`;
  const lowercase = header.name.toLowerCase();
  if (!TOKEN.test(header.name)) {
    throw new Refusal("headers", name, `the name of ${place} may hold only letters, digits, and !#$%&'*+-.^_\`|~`);
  }
  const option = OWN_OPTION.get(lowercase);
  if (option !== undefined) {
    throw new Refusal("headers", name, `${place} is set with the ${option} option`);
  }
  if (SET_BY_BITWIRE.has(lowercase)) {
    throw new Refusal("headers", name, `${place} is set by Bitwire`);
  }
  if (CONDITIONAL.has(lowercase)) {
    throw new Refusal("headers", name, `${place} would keep the file from being sent`);
  }
  checkPrintable("headers", `${place}.value`, place, header.value);
}

/** Reads a referrer as the engine does: without its fragment, an `http` or `https` URL without a user. */
export function referrerOf(text: string): string {
  const url = URL.parse(text.trim());
  if (url === null) {
    throw new Refusal("referrer", "referrer", "the referrer is not a URL");
  }
  url.hash = "";
  checkReferrer(url.href);
  return url.href;
}

function checkReferrer(text: string): void {
  const url = new URL(text);
  if (bytes(text) > MAX_VALUE_BYTES) {
    throw new Refusal("referrer", "referrer", `the referrer may hold at most ${MAX_VALUE_BYTES / 1024} KiB`);
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    throw new Refusal("referrer", "referrer", "the referrer must be an http or https URL");
  }
  if (url.username !== "" || url.password !== "") {
    throw new Refusal("referrer", "referrer", "the referrer must not hold a user name or password");
  }
}

function checkTotal(values: Values): void {
  const headers = values.headers.reduce((sum, header) => sum + bytes(header.name) + bytes(header.value), 0);
  const others = [values.cookies, values.userAgent, values.referrer].reduce((sum, value) => sum + (value === undefined ? 0 : bytes(value)), 0);
  if (headers + others + credentialBytes(values.credentials) > MAX_TOTAL_BYTES) {
    throw new Refusal("headers", "headers", `the request options may hold at most ${MAX_TOTAL_BYTES / 1024} KiB together`);
  }
}

/** Refuses values the engine would refuse, with the engine's first refusal. */
export function check(values: Values): void {
  if (values.headers.length > MAX_HEADERS) {
    throw new Refusal("headers", "headers", `at most ${MAX_HEADERS} headers may be given`);
  }
  values.headers.forEach(checkHeader);
  checkTotal(values);
  if (values.credentials !== undefined) {
    checkCredentials(values.credentials);
  }
  if (values.cookies !== undefined) {
    checkFilled("cookies", "cookies", values.cookies);
  }
  if (values.userAgent !== undefined) {
    checkFilled("userAgent", "the user agent", values.userAgent);
  }
  if (values.referrer !== undefined) {
    checkReferrer(values.referrer);
  }
}

/** Refuses credentials bound for an `http` link unless the person allowed them to cross the network unencrypted. */
export function checkSentTo(credentials: CredentialsParams | undefined, input: string): void {
  const isPlainHttp = URL.parse(input)?.protocol === "http:";
  if (credentials !== undefined && isPlainHttp && credentials.allowUnencrypted !== true) {
    throw new Refusal(
      "credentials",
      "credentials",
      "the link is http, so the credentials would cross the network unencrypted; set allowUnencrypted to send them anyway",
    );
  }
}

/** What a link with `limit-capped` in it takes as its own limit: the preview's stand-in for an engine that refuses a limit the window sent. */
const CAPPED = { min: RATES.min, max: 2_000_000 };

/** Refuses a limit above what `CAPPED` allows for such a link, with the bounds as the engine sends them. */
export function checkCappedLimit(input: string, limit: number | null | undefined): void {
  if (input.includes("limit-capped") && typeof limit === "number" && limit > CAPPED.max) {
    throw new Refusal("downloadLimit", "downloadLimit", `a speed limit for this input must be from 1KB to 2MB per second`, { name: "outOfRange", ...CAPPED });
  }
}

/** Refuses a job's own download limit outside 1 KB/s to 100 GB/s, as a queue's is refused. */
export function checkDownloadLimit(limit: number | null | undefined): void {
  if (typeof limit === "number" && (limit < RATES.min || limit > RATES.max)) {
    throw new Refusal("downloadLimit", "downloadLimit", "a speed limit must be from 1KB to 100GB per second", { name: "outOfRange", ...RATES });
  }
}

/** Refuses a connection limit outside `connections.per_job`'s range. */
export function checkConnections(count: number | null | undefined): void {
  if (typeof count === "number" && (count < CONNECTIONS.min || count > CONNECTIONS.max)) {
    throw new Refusal("maxConnections", "maxConnections", `connections must be ${CONNECTIONS.min} to ${CONNECTIONS.max}`);
  }
}
