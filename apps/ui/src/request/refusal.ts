// Where the engine refused a request option, and what the window says about
// it (FEATURES §5 "Advanced"). The engine names the option (`data.field`) and
// where in the call it sits (`data.path`), never the value; the sentences are
// the window's own, built from those two.

import { endSentence, engineData, reasonOf } from "../engine/errors";
import type { ErrorField } from "../engine/rpc.gen";
import { limitProblem, limitRefusal } from "../limits/refusal";
import { type HeaderRow, isFilled } from "./model";

/** The request options a refusal can name; `ErrorField` also holds the limits' and the download's. */
export type OptionField = Extract<ErrorField, "headers" | "cookies" | "userAgent" | "referrer" | "maxConnections" | "downloadLimit">;

export type HeaderPart = "name" | "value";

/** What the window says of a refused option, and the header row it concerns. */
export interface FieldRefusal {
  text: string;
  /** For `headers`: the row in the list as shown, and which of its two fields. */
  header?: { row: number; part?: HeaderPart };
}

/** The engine's refusals of request options, by the option they concern. */
export type RequestRefusals = Partial<Record<OptionField, FieldRefusal>>;

/**
 * Whose option the path names: an entry's own (`inputs[i].options…`), the
 * options shared by the whole call (`options…`), or the call's only subject
 * (`job.update` and `job.probe` name no entry).
 */
export type Scope = "entry" | "shared" | "own";

export interface Place {
  field: OptionField;
  scope: Scope;
  /** The index in the call's `inputs`, for an entry's own option. */
  entry?: number;
  /** The header, by its index in the list that was sent. */
  header?: { index: number; part?: HeaderPart };
  /** For a speed limit: its wording, from the refusal's rule, or the engine's message for a rule the window does not know. */
  limitText?: string;
}

const OPTION_FIELDS: ReadonlySet<string> = new Set<OptionField>(["headers", "cookies", "userAgent", "referrer", "maxConnections", "downloadLimit"]);

/** Whether `field` names a request option the Advanced section holds. */
export const isOptionField = (field: string | undefined): field is OptionField => field !== undefined && OPTION_FIELDS.has(field);

const limitTextOf = (error: unknown): string => limitRefusal(error) ?? endSentence(reasonOf(error));

const PATH = /^(?:inputs\[(\d+)\]\.)?(options\.)?(\w+)(?:\[(\d+)\](?:\.(name|value))?)?$/;

function scopeOf(isEntry: boolean, hasOptions: boolean): Scope {
  if (isEntry) {
    return "entry";
  }
  return hasOptions ? "shared" : "own";
}

/** The option and place a refusal names; `undefined` when it is not about a request option. */
export function placeOf(error: unknown): Place | undefined {
  const data = engineData(error);
  if (data === undefined || !isOptionField(data.field)) {
    return undefined;
  }
  const found = data.path === undefined ? null : PATH.exec(data.path);
  const limit = data.field === "downloadLimit" ? { limitText: limitTextOf(error) } : {};
  if (found === null || found[3] !== data.field) {
    return { field: data.field, scope: "own", ...limit };
  }
  const [, entry, options, , index, part] = found;
  return {
    field: data.field,
    scope: scopeOf(entry !== undefined, options !== undefined),
    ...limit,
    ...(entry === undefined ? {} : { entry: Number(entry) }),
    ...(index === undefined ? {} : { header: { index: Number(index), ...(part === undefined ? {} : { part: part as HeaderPart }) } }),
  };
}

/** The row of the list as shown that the engine's header index means: empty rows are not sent, so the index counts the rest. */
export function rowOfSent(rows: readonly HeaderRow[], index: number): number | undefined {
  return rows.flatMap((row, position) => (isFilled(row) ? [position] : []))[index];
}

const FIELD_TEXT: Readonly<Record<OptionField, string>> = {
  headers: "These headers can't be used: at most 64, and 64 KiB together with the other options.",
  cookies: "These cookies can't be used: they must be printable ASCII, at most 8 KiB.",
  userAgent: "This user agent can't be used: it must be printable ASCII, at most 8 KiB.",
  referrer: "This referrer can't be used: it must be an http or https address without a user name or password, at most 8 KiB.",
  maxConnections: "Enter a whole number from 1 to 32.",
  downloadLimit: limitProblem("downloadLimit", { name: "notARate" }),
};

const HEADER_TEXT: Readonly<Record<HeaderPart | "row", (number: number) => string>> = {
  name: (number) =>
    `Header ${number}'s name can't be used. Use letters, digits, and !#$%&'*+-.^_\`|~ only, and not a header that Bitwire or another option sets, such as Host, Range, or Cookie.`,
  value: (number) => `Header ${number}'s value can't be used: it must be printable ASCII, at most 8 KiB.`,
  row: (number) => `Header ${number} can't be used.`,
};

/** What a refused option shared by the whole call means: the options of several sites cannot be shared. */
const SHARED_TEXT: Readonly<Partial<Record<OptionField, string>>> = {
  headers: "The headers set for all of these links would reach more than one site. Give each link its own.",
  cookies: "The cookies set for all of these links would reach more than one site. Give each link its own.",
};

/** The refusal at `place`, with `rows` the header list it was sent from. */
export function refusalAt(place: Place, rows: readonly HeaderRow[] = []): RequestRefusals {
  const row = place.header === undefined ? undefined : rowOfSent(rows, place.header.index);
  if (place.header !== undefined && row !== undefined) {
    const text = HEADER_TEXT[place.header.part ?? "row"](row + 1);
    return { headers: { text, header: { row, ...(place.header.part === undefined ? {} : { part: place.header.part }) } } };
  }
  if (place.limitText !== undefined) {
    return { [place.field]: { text: place.limitText } };
  }
  return { [place.field]: { text: (place.scope === "shared" ? SHARED_TEXT[place.field] : undefined) ?? FIELD_TEXT[place.field] } };
}

/** The refusals left after a field is edited: its own is stale. */
export function withoutRefusal(refusals: RequestRefusals, field: OptionField): RequestRefusals {
  const { [field]: _stale, ...rest } = refusals;
  return rest;
}
