// The Advanced section's request options (FEATURES §5 "Advanced"): what was
// typed, and the parameters it is sent as to `job.probe`, `job.add`, and
// `job.update`. Header and cookie values are secrets: they live in a draft
// only while its form is open and are never read back from the engine.

import type { JobUpdateParams, OptionsChange, RequestHeader, RequestParams, RequestView } from "../engine/rpc.gen";
import { wholeNumber } from "../settings/values";

export const CONNECTIONS = { min: 1, max: 32 } as const;

export interface HeaderRow {
  name: string;
  value: string;
}

/** What a saved option becomes on Save: left alone, replaced by what was typed, or removed. */
export type Change<Value> = { kind: "keep" } | { kind: "set"; value: Value } | { kind: "clear" };

export interface RequestDraft {
  headers: Change<HeaderRow[]>;
  cookies: Change<string>;
  userAgent: string;
  referrer: string;
  /** Blank means the default, `connections.per_job`. */
  connections: string;
}

/** Nothing saved, nothing typed: the add dialog's start. */
export function blankDraft(): RequestDraft {
  return { headers: { kind: "set", value: [] }, cookies: { kind: "set", value: "" }, userAgent: "", referrer: "", connections: "" };
}

/** What a job already has, as far as the engine reports it: names and counts, never values. */
export interface SavedRequest {
  headerNames: readonly string[];
  cookieNames: readonly string[];
  cookieCount: number;
  userAgent: string;
  referrer: string;
  maxConnections: number | undefined;
}

export function savedOf(maxConnections: number | undefined, view: RequestView | undefined): SavedRequest {
  return {
    headerNames: view?.headerNames ?? [],
    cookieNames: view?.cookies?.names ?? [],
    cookieCount: view?.cookies?.count ?? 0,
    userAgent: view?.userAgent ?? "",
    referrer: view?.referrerOrigin ?? "",
    maxConnections,
  };
}

/** "2 headers saved: Authorization, X-Api-Key. Values are not shown."; nothing when none is saved. */
export function savedSummary(noun: "header" | "cookie", names: readonly string[], count: number): string | undefined {
  if (count === 0) {
    return undefined;
  }
  const listed = names.length === 0 ? "" : `: ${names.join(", ")}`;
  return `${count} ${noun}${count === 1 ? "" : "s"} saved${listed}. ${count === 1 ? "Its value is" : "Values are"} not shown.`;
}

/** The editor's start: what is saved is kept until the person replaces or removes it. */
export function draftOf(saved: SavedRequest): RequestDraft {
  return {
    headers: saved.headerNames.length > 0 ? { kind: "keep" } : { kind: "set", value: [] },
    cookies: saved.cookieCount > 0 ? { kind: "keep" } : { kind: "set", value: "" },
    userAgent: saved.userAgent,
    referrer: saved.referrer,
    connections: saved.maxConnections === undefined ? "" : String(saved.maxConnections),
  };
}

/** Whether a header row has something to send: a row with neither name nor value is an empty row. */
export function isFilled(row: HeaderRow): boolean {
  return row.name.trim() !== "" || row.value.trim() !== "";
}

/** The headers worth sending. */
export function filledRows(rows: readonly HeaderRow[]): RequestHeader[] {
  return rows.filter(isFilled).map((row) => ({ name: row.name.trim(), value: row.value.trim() }));
}

/** The number of connections typed, `undefined` for the default, or why it is not a number. */
export function connectionsOf(text: string): { value: number | undefined } | { problem: string } {
  if (text.trim() === "") {
    return { value: undefined };
  }
  return wholeNumber(text, CONNECTIONS.min, CONNECTIONS.max);
}

export function connectionsProblem(draft: RequestDraft): string | undefined {
  const checked = connectionsOf(draft.connections);
  return "problem" in checked ? checked.problem : undefined;
}

function typed<Value>(change: Change<Value>): Value | undefined {
  return change.kind === "set" ? change.value : undefined;
}

/** The header rows as typed, which the engine's header indices count after the empty ones are left out. */
export function typedHeaders(draft: RequestDraft): readonly HeaderRow[] {
  return typed(draft.headers) ?? [];
}

/** What `job.probe` and `job.add` carry for the typed headers, cookies, user agent, and referrer. */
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

/** The connection limit typed, when there is one and it is valid. */
function addedConnections(draft: RequestDraft): number | undefined {
  const checked = connectionsOf(draft.connections);
  return "value" in checked ? checked.value : undefined;
}

/** The options a row's own `job.add` entry carries: what was typed, which replaces the shared ones for that row alone. */
export function entryOptions(draft: RequestDraft): OptionsChange | undefined {
  const maxConnections = addedConnections(draft);
  const options: OptionsChange = { ...requestParams(draft), ...(maxConnections === undefined ? {} : { maxConnections }) };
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

/** What `job.update` is to change: only what differs from what is saved. */
export function requestUpdate(draft: RequestDraft, saved: SavedRequest): Omit<JobUpdateParams, "id"> {
  const headers = headersChange(draft.headers);
  const cookies = cookiesChange(draft.cookies);
  const userAgent = replaced(draft.userAgent, saved.userAgent);
  const referrer = replaced(draft.referrer, saved.referrer);
  const maxConnections = connectionsChange(draft, saved);
  return {
    ...(headers === undefined ? {} : { headers }),
    ...(cookies === undefined ? {} : { cookies }),
    ...(userAgent === undefined ? {} : { userAgent }),
    ...(referrer === undefined ? {} : { referrer }),
    ...(maxConnections === undefined ? {} : { maxConnections }),
  };
}
