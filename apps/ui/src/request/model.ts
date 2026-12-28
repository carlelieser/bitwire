// Header and cookie values are secrets: they live in a draft only while its
// form is open and are never read back from the engine (FEATURES §5 "Advanced").

import type { CredentialsParams, CredentialsView, JobUpdateParams, JobView, OptionsChange, RequestHeader, RequestParams, RequestView } from "../engine/rpc.gen";
import { message, plain } from "../i18n";
import { checkRate, type RateDraft, rateDraftOf } from "../limits/rateDraft";
import { type Checked, wholeNumber } from "../settings/values";
import { blankSignIn, isSignInComplete, type SignInDraft, signInParams } from "./signIn";

export const CONNECTIONS = { min: 1, max: 32 } as const;

export interface HeaderRow {
  name: string;
  value: string;
}

export type Change<Value> = { kind: "keep" } | { kind: "set"; value: Value } | { kind: "clear" };

export interface RequestDraft {
  headers: Change<HeaderRow[]>;
  cookies: Change<string>;
  /** The sign-in: a saved one is kept until replaced or removed. */
  signIn: Change<SignInDraft>;
  userAgent: string;
  referrer: string;
  /** Blank means the default, `connections.per_job`. */
  connections: string;
  /** The job's own download limit; off means none of its own. */
  downloadLimit: RateDraft;
}

export function blankDraft(): RequestDraft {
  return { headers: { kind: "set", value: [] }, cookies: { kind: "set", value: "" }, signIn: { kind: "set", value: blankSignIn() }, userAgent: "", referrer: "", connections: "", downloadLimit: rateDraftOf(null) };
}

/** Names and counts, never values. */
export interface SavedRequest {
  headerNames: readonly string[];
  cookieNames: readonly string[];
  cookieCount: number;
  /** Of the job's sign-in, only its kind and whether it may go over `http`. */
  signIn?: CredentialsView | undefined;
  userAgent: string;
  referrer: string;
  maxConnections: number | undefined;
  /** Bytes per second. */
  downloadLimit: number | undefined;
}

export function savedOf(job: Pick<JobView, "maxConnections" | "downloadLimit"> | undefined, view: RequestView | undefined): SavedRequest {
  return {
    headerNames: view?.headerNames ?? [],
    cookieNames: view?.cookies?.names ?? [],
    cookieCount: view?.cookies?.count ?? 0,
    signIn: view?.credentials,
    userAgent: view?.userAgent ?? "",
    referrer: view?.referrerOrigin ?? "",
    maxConnections: job?.maxConnections,
    downloadLimit: job?.downloadLimit,
  };
}

/** "2 headers saved: Authorization, X-Api-Key. Values are not shown."; nothing when none is saved. */
export function savedSummary(noun: "header" | "cookie", names: readonly string[], count: number): string | undefined {
  if (count === 0) {
    return undefined;
  }
  const listed = names.length === 0 ? "" : `: ${names.join(", ")}`;
  return count === 1 ? message("request-saved-one", { noun, listed }) : message("request-saved-many", { noun, listed, count });
}

export function draftOf(saved: SavedRequest): RequestDraft {
  return {
    headers: saved.headerNames.length > 0 ? { kind: "keep" } : { kind: "set", value: [] },
    cookies: saved.cookieCount > 0 ? { kind: "keep" } : { kind: "set", value: "" },
    signIn: saved.signIn === undefined ? { kind: "set", value: blankSignIn() } : { kind: "keep" },
    userAgent: saved.userAgent,
    referrer: saved.referrer,
    connections: saved.maxConnections === undefined ? "" : String(saved.maxConnections),
    downloadLimit: rateDraftOf(saved.downloadLimit),
  };
}

export function isFilled(row: HeaderRow): boolean {
  return row.name.trim() !== "" || row.value.trim() !== "";
}

export function filledRows(rows: readonly HeaderRow[]): RequestHeader[] {
  return rows.filter(isFilled).map((row) => ({ name: row.name.trim(), value: row.value.trim() }));
}

export function connectionsOf(text: string): Checked<number | undefined> {
  if (text.trim() === "") {
    return { value: undefined };
  }
  return wholeNumber(text, CONNECTIONS.min, CONNECTIONS.max);
}

export function connectionsProblem(draft: RequestDraft): string | undefined {
  const checked = connectionsOf(draft.connections);
  return "problem" in checked ? plain(checked.problem) : undefined;
}

export function downloadLimitProblem(draft: RequestDraft): string | undefined {
  const checked = checkRate(draft.downloadLimit);
  return "problem" in checked ? checked.problem : undefined;
}

export function problemFields(draft: RequestDraft): string[] {
  return [...(connectionsProblem(draft) === undefined ? [] : ["maxConnections"]), ...(downloadLimitProblem(draft) === undefined ? [] : ["downloadLimit"])];
}

export function draftProblem(draft: RequestDraft): string | undefined {
  return connectionsProblem(draft) ?? downloadLimitProblem(draft);
}

function typed<Value>(change: Change<Value>): Value | undefined {
  return change.kind === "set" ? change.value : undefined;
}

/** The header rows as typed, which the engine's header indices count after the empty ones are left out. */
export function typedHeaders(draft: RequestDraft): readonly HeaderRow[] {
  return typed(draft.headers) ?? [];
}

/** What every `job.probe` carries: the typed headers, cookies, user agent, and referrer. A sign-in is not here, so no half-typed password is tried on a server; `probeParams` adds it when asked. */
export function requestParams(draft: RequestDraft): RequestParams | undefined {
  const headers = filledRows(typed(draft.headers) ?? []);
  const cookies = (typed(draft.cookies) ?? "").trim();
  const userAgent = draft.userAgent.trim();
  const referrer = draft.referrer.trim();
  const params: RequestParams = {
    ...(headers.length === 0 ? {} : { headers }),
    ...(cookies === "" ? {} : { cookies }),
    ...(userAgent === "" ? {} : { userAgent }),
    ...(referrer === "" ? {} : { referrer }),
  };
  return Object.keys(params).length === 0 ? undefined : params;
}

/** What `job.probe` carries: the typed options, and `credentials` when the person asked the probe to sign in. */
export function probeParams(draft: RequestDraft, credentials: CredentialsParams | undefined): RequestParams | undefined {
  const params: RequestParams = { ...requestParams(draft), ...(credentials === undefined ? {} : { credentials }) };
  return Object.keys(params).length === 0 ? undefined : params;
}

function addedConnections(draft: RequestDraft): number | undefined {
  const checked = connectionsOf(draft.connections);
  return "value" in checked ? checked.value : undefined;
}

function addedDownloadLimit(draft: RequestDraft): number | undefined {
  const checked = checkRate(draft.downloadLimit);
  return "value" in checked ? (checked.value ?? undefined) : undefined;
}

/** Whether a whole sign-in is typed: one a probe may carry without trying half of it on a server. */
export function hasWholeSignIn(draft: RequestDraft): boolean {
  return draft.signIn.kind === "set" && isSignInComplete(draft.signIn.value);
}

export function typedSignIn(draft: RequestDraft): CredentialsParams | undefined {
  return draft.signIn.kind === "set" ? signInParams(draft.signIn.value) : undefined;
}

/** The options a row's own `job.add` entry carries: what was typed, which replaces the shared ones for that row alone. */
export function entryOptions(draft: RequestDraft): OptionsChange | undefined {
  const maxConnections = addedConnections(draft);
  const downloadLimit = addedDownloadLimit(draft);
  const credentials = typedSignIn(draft);
  const options: OptionsChange = {
    ...requestParams(draft),
    ...(credentials === undefined ? {} : { credentials }),
    ...(maxConnections === undefined ? {} : { maxConnections }),
    ...(downloadLimit === undefined ? {} : { downloadLimit }),
  };
  return Object.keys(options).length === 0 ? undefined : options;
}

function replaced(typedText: string, saved: string): string | null | undefined {
  const next = typedText.trim();
  if (next === saved) {
    return undefined;
  }
  return next === "" ? null : next;
}

function connectionsChange(draft: RequestDraft, saved: SavedRequest): number | null | undefined {
  const checked = connectionsOf(draft.connections);
  if (!("value" in checked) || checked.value === saved.maxConnections) {
    return undefined;
  }
  return checked.value ?? null;
}

/** The limit to send: the new one, `null` once switched off, nothing when it is what the job has or not yet valid. */
function downloadLimitChange(draft: RequestDraft, saved: SavedRequest): number | null | undefined {
  const checked = checkRate(draft.downloadLimit);
  if (!("value" in checked) || checked.value === (saved.downloadLimit ?? null)) {
    return undefined;
  }
  return checked.value;
}

function headersChange(change: Change<HeaderRow[]>): RequestHeader[] | undefined {
  if (change.kind === "clear") {
    return [];
  }
  const rows = filledRows(typed(change) ?? []);
  return rows.length === 0 ? undefined : rows;
}

function cookiesChange(change: Change<string>): string | null | undefined {
  if (change.kind === "clear") {
    return null;
  }
  const text = (typed(change) ?? "").trim();
  return text === "" ? undefined : text;
}

/** The sign-in to send: the one typed, `null` once removed, nothing while it is kept or has nothing typed. */
function signInChange(change: Change<SignInDraft>): CredentialsParams | null | undefined {
  if (change.kind === "clear") {
    return null;
  }
  return change.kind === "set" ? signInParams(change.value) : undefined;
}

export function requestUpdate(draft: RequestDraft, saved: SavedRequest): Omit<JobUpdateParams, "id"> {
  const headers = headersChange(draft.headers);
  const cookies = cookiesChange(draft.cookies);
  const credentials = signInChange(draft.signIn);
  const userAgent = replaced(draft.userAgent, saved.userAgent);
  const referrer = replaced(draft.referrer, saved.referrer);
  const maxConnections = connectionsChange(draft, saved);
  const downloadLimit = downloadLimitChange(draft, saved);
  return {
    ...(headers === undefined ? {} : { headers }),
    ...(cookies === undefined ? {} : { cookies }),
    ...(credentials === undefined ? {} : { credentials }),
    ...(userAgent === undefined ? {} : { userAgent }),
    ...(referrer === undefined ? {} : { referrer }),
    ...(maxConnections === undefined ? {} : { maxConnections }),
    ...(downloadLimit === undefined ? {} : { downloadLimit }),
  };
}
