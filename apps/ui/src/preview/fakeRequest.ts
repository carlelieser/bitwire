// The fake engine's per-job request options: the checks bw-core's request
// rules make, the limits, and what `job.get` reports of them. Only names and
// counts are kept, as the real engine reports; a value is checked and let go.

import type { JobUpdateParams, RequestField, RequestHeader, RequestParams, RequestView } from "../engine/rpc.gen";
import { refused } from "./refusals";

const KIB = 1024;
export const MAX_VALUE_BYTES = 8 * KIB;
export const MAX_TOTAL_BYTES = 64 * KIB;
export const MAX_HEADERS = 64;
export const MAX_CONNECTIONS = 32;

const OWN_OPTION: Readonly<Record<string, string>> = { cookie: "cookies", "user-agent": "userAgent", referer: "referrer" };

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

const CONDITIONAL: ReadonlySet<string> = new Set(["if-match", "if-none-match", "if-modified-since", "if-unmodified-since"]);

const TOKEN = /^[A-Za-z0-9!#$%&'*+\-.^_`|~]+$/;
const PRINTABLE = /^[\t\x20-\x7e]*$/;

function refuse(field: RequestField, reason: string): never {
  throw refused({ kind: "invalid_input", field }, reason);
}

function checkValue(field: RequestField, what: string, value: string): void {
  if (!PRINTABLE.test(value)) {
    refuse(field, `${what} may hold only printable ASCII characters`);
  }
  if (value.length > MAX_VALUE_BYTES) {
    refuse(field, `${what} may hold at most 8 KiB`);
  }
}

function checkHeader(header: RequestHeader): void {
  const { name } = header;
  const lowercase = name.toLowerCase();
  if (!TOKEN.test(name)) {
    refuse("headers", "a header name may hold only letters, digits, and !#$%&'*+-.^_`|~");
  }
  if (OWN_OPTION[lowercase] !== undefined) {
    refuse("headers", `the ${name} header is set with the ${OWN_OPTION[lowercase]} option`);
  }
  if (SET_BY_BITWIRE.has(lowercase)) {
    refuse("headers", `the ${name} header is set by Bitwire`);
  }
  if (CONDITIONAL.has(lowercase)) {
    refuse("headers", `the ${name} header makes the request conditional, which a download cannot use`);
  }
  checkValue("headers", `the ${name} header`, header.value);
}

function checkFilled(field: RequestField, what: string, value: string): void {
  if (value.trim() === "") {
    refuse(field, `${what} must not be empty`);
  }
  checkValue(field, what, value);
}

function checkReferrer(text: string): void {
  const url = URL.parse(text.trim());
  if (url === null) {
    refuse("referrer", "the referrer is not a URL");
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    refuse("referrer", "the referrer must be an http or https URL");
  }
  if (url.username !== "" || url.password !== "") {
    refuse("referrer", "the referrer must not hold a user name or password");
  }
}

function checkSizes(params: RequestParams): void {
  const headers = params.headers ?? [];
  if (headers.length > MAX_HEADERS) {
    refuse("headers", "at most 64 headers may be set");
  }
  const total = headers.reduce((sum, header) => sum + header.name.length + header.value.length, 0) + (params.cookies?.length ?? 0) + (params.userAgent?.length ?? 0) + (params.referrer?.length ?? 0);
  if (total > MAX_TOTAL_BYTES) {
    refuse("headers", "the request options may hold at most 64 KiB in all");
  }
}

/** Refuses what the engine would, before anything is stored or sent. */
export function checkRequest(params: RequestParams): void {
  checkSizes(params);
  params.headers?.forEach(checkHeader);
  if (params.cookies !== undefined) {
    checkFilled("cookies", "cookies", params.cookies);
  }
  if (params.userAgent !== undefined) {
    checkFilled("userAgent", "the user agent", params.userAgent);
  }
  if (params.referrer !== undefined) {
    checkReferrer(params.referrer);
  }
}

export function checkConnections(count: number | null | undefined): void {
  if (typeof count === "number" && (!Number.isInteger(count) || count < 1 || count > MAX_CONNECTIONS)) {
    refuse("maxConnections", "maxConnections must be from 1 to 32");
  }
}

/** The names in a `Cookie` value; a pair without a name is counted only. */
function cookieView(cookies: string): RequestView["cookies"] {
  const pairs = cookies.split(";").map((pair) => pair.trim()).filter((pair) => pair !== "");
  const names = pairs.map((pair) => pair.split("=")[0]?.trim() ?? "").filter((name) => name !== "");
  return { count: pairs.length, names };
}

/** A referrer as `job.get` shows it: without its query, where tokens travel. */
function referrerView(text: string): string {
  const url = new URL(text.trim());
  url.search = "";
  url.hash = "";
  return url.toString();
}

export function viewOf(params: RequestParams): RequestView {
  const headers = params.headers ?? [];
  return {
    ...(headers.length === 0 ? {} : { headerNames: headers.map((header) => header.name) }),
    ...(params.cookies === undefined ? {} : { cookies: cookieView(params.cookies) }),
    ...(params.userAgent === undefined ? {} : { userAgent: params.userAgent.trim() }),
    ...(params.referrer === undefined ? {} : { referrer: referrerView(params.referrer) }),
  };
}

function without(view: RequestView, key: keyof RequestView): RequestView {
  const { [key]: _removed, ...rest } = view;
  return rest;
}

/** What `job.update` does to one option: replace it, or remove it with `null`; absent leaves it. */
function applied(view: RequestView, key: "cookies" | "userAgent" | "referrer", next: string | null | undefined): RequestView {
  if (next === undefined) {
    return view;
  }
  return next === null ? without(view, key) : { ...view, ...viewOf({ [key]: next }) };
}

/** The view after an update; the headers list is replaced whole. */
export function updatedView(view: RequestView, changes: JobUpdateParams): RequestView {
  const { headers } = changes;
  const withHeaders = headers === undefined ? view : { ...without(view, "headerNames"), ...viewOf({ headers }) };
  const withCookies = applied(withHeaders, "cookies", changes.cookies);
  return applied(applied(withCookies, "userAgent", changes.userAgent), "referrer", changes.referrer);
}

/** The request options of an update, as `RequestParams` for checking. */
export function paramsOf(changes: JobUpdateParams): RequestParams {
  return {
    ...(changes.headers === undefined ? {} : { headers: changes.headers }),
    ...(typeof changes.cookies === "string" ? { cookies: changes.cookies } : {}),
    ...(typeof changes.userAgent === "string" ? { userAgent: changes.userAgent } : {}),
    ...(typeof changes.referrer === "string" ? { referrer: changes.referrer } : {}),
  };
}

/** What each job's request options look like to `job.get`, by job id. */
export class RequestViews {
  private readonly views = new Map<string, RequestView>();

  seed(views: ReadonlyMap<string, RequestView>): void {
    views.forEach((view, id) => this.views.set(id, view));
  }

  put(id: string, params: RequestParams): void {
    this.views.set(id, viewOf(params));
  }

  update(id: string, changes: JobUpdateParams): void {
    this.views.set(id, updatedView(this.of(id), changes));
  }

  of(id: string): RequestView {
    return this.views.get(id) ?? {};
  }

  forget(id: string): void {
    this.views.delete(id);
  }
}
