// The Advanced section's request options (FEATURES §5 "Advanced"): what was
// typed, and the parameters it is sent as to `job.probe`, `job.add`, and
// `job.update`. Header and cookie values are secrets: they live in a draft
// only while its form is open and are never read back from the engine.

import { engineData, reasonOf } from "../engine/errors";
import type { JobUpdateParams, OptionField, RequestHeader, RequestParams, RequestView } from "../engine/rpc.gen";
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

/** The headers worth sending: a row with neither name nor value is an empty row. */
export function filledRows(rows: readonly HeaderRow[]): RequestHeader[] {
  return rows
    .map((row) => ({ name: row.name.trim(), value: row.value.trim() }))
    .filter((row) => row.name !== "" || row.value !== "");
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

/** The connection limit `job.add` takes, when one was typed and is valid. */
export function addedConnections(draft: RequestDraft): number | undefined {
  const checked = connectionsOf(draft.connections);
  return "value" in checked ? checked.value : undefined;
}

/** A key that tells whether two drafts send the same options, so their rows can share one `job.add`. */
export function optionsKey(draft: RequestDraft): string {
  return JSON.stringify([requestParams(draft) ?? null, addedConnections(draft) ?? null]);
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

/** The engine's refusals of request options, by the option they concern, in its own words. */
export type RequestRefusals = Partial<Record<OptionField, string>>;

/** The option a refusal is about, with the engine's message as sent; `undefined` for any other failure. */
export function requestRefusal(error: unknown): RequestRefusals | undefined {
  const field = engineData(error)?.field;
  return field === undefined ? undefined : { [field]: reasonOf(error) };
}

/** The refusals left after a field is edited: its own is stale. */
export function withoutRefusal(refusals: RequestRefusals, field: OptionField): RequestRefusals {
  const { [field]: _stale, ...rest } = refusals;
  return rest;
}
