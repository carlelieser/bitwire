// Where the engine refused a request option, and what the window says about
// it (FEATURES §5 "Advanced"). The engine names the option (`data.field`) and
// where in the call it sits (`data.path`), never the value; the sentences are
// the window's own, built from those two.

import { endSentence, engineData, reasonOf } from "../engine/errors";
import type { ErrorField } from "../engine/rpc.gen";
import { limitRefusal } from "../limits/refusal";
import { type HeaderRow, isFilled } from "./model";
import { ALLOW_UNENCRYPTED } from "./signIn";

/** The request options a refusal can name; `ErrorField` also holds the limits' and the download's. */
export type OptionField = Extract<ErrorField, "headers" | "cookies" | "credentials" | "userAgent" | "referrer" | "maxConnections" | "downloadLimit">;

export type HeaderPart = "name" | "value";

/** What of a sign-in the engine refused: one of its values, or the link's own login; none names the sign-in as a whole. */
export type SignInPart = "userName" | "password" | "token" | "link";

/** What the window says of a refused option, and the header row it concerns. */
export interface FieldRefusal {
  text: string;
  /** For `headers`: the row in the list as shown, and which of its two fields. */
  header?: { row: number; part?: HeaderPart };
  /** For `credentials`: the value or the link login that was refused. */
  signIn?: SignInPart;
}

/** The engine's refusals of request options, by the option they concern. */
export type RequestRefusals = Partial<Record<OptionField, FieldRefusal>>;

/**
 * Whose option the path names: an entry's own (`inputs[i].options…`), the
 * options shared by the whole call (`options…`), or the call's only subject
 * (`job.update` and `job.probe` name no entry).
 */
export type Scope = "entry" | "shared" | "own";

interface Where {
  scope: Scope;
  /** The index in the call's `inputs`, for an entry's own option. */
  entry?: number;
  /** The header, by its index in the list that was sent. */
  header?: { index: number; part?: HeaderPart };
  signIn?: SignInPart;
}

/** A speed limit's refusal comes with its wording, from the refusal's rule, or the engine's message for a rule the window does not know. */
export type Place = (Where & { field: Exclude<OptionField, "downloadLimit"> }) | (Where & { field: "downloadLimit"; limitText: string });

const OPTION_FIELDS: ReadonlySet<string> = new Set<OptionField>(["headers", "cookies", "credentials", "userAgent", "referrer", "maxConnections", "downloadLimit"]);

/** Whether `field` names a request option, wherever its field sits: the editor shows connections and the speed limit outside Advanced. */
export const isOptionField = (field: string | undefined): field is OptionField => field !== undefined && OPTION_FIELDS.has(field);

const limitTextOf = (error: unknown): string => limitRefusal(error) ?? endSentence(reasonOf(error));

const PATH = /^(?:inputs\[(\d+)\]\.)?(options\.)?(\w+)(?:\[(\d+)\](?:\.(name|value))?|\.(userName|password|token))?$/;

/** A login the link itself holds, refused at the link's place in the params: `inputs[0]`, `inputs[1].input`, or `input` for a probe. */
const LINK = /^(?:inputs\[(\d+)\](?:\.input)?|input)$/;

function scopeOf(isEntry: boolean, hasOptions: boolean): Scope {
  if (isEntry) {
    return "entry";
  }
  return hasOptions ? "shared" : "own";
}

/** Where in the call the refusal of `field` sits, read from its path; the option's own when the path names another option or none. */
function whereOf(path: string | undefined, field: OptionField): Where {
  const link = field === "credentials" && path !== undefined ? LINK.exec(path) : null;
  if (link !== null) {
    const [, entry] = link;
    return entry === undefined ? { scope: "own", signIn: "link" } : { scope: "entry", entry: Number(entry), signIn: "link" };
  }
  const found = path === undefined ? null : PATH.exec(path);
  if (found === null || found[3] !== field) {
    return { scope: "own" };
  }
  const [, entry, options, , index, part, value] = found;
  return {
    scope: scopeOf(entry !== undefined, options !== undefined),
    ...(entry === undefined ? {} : { entry: Number(entry) }),
    ...(index === undefined ? {} : { header: { index: Number(index), ...(part === undefined ? {} : { part: part as HeaderPart }) } }),
    ...(value === undefined ? {} : { signIn: value as SignInPart }),
  };
}

/** The option and place a refusal names; `undefined` when it is not about a request option. */
export function placeOf(error: unknown): Place | undefined {
  const data = engineData(error);
  if (data === undefined || !isOptionField(data.field)) {
    return undefined;
  }
  const where = whereOf(data.path, data.field);
  return data.field === "downloadLimit" ? { ...where, field: data.field, limitText: limitTextOf(error) } : { ...where, field: data.field };
}

/** The row of the list as shown that the engine's header index means: empty rows are not sent, so the index counts the rest. */
export function rowOfSent(rows: readonly HeaderRow[], index: number): number | undefined {
  return rows.flatMap((row, position) => (isFilled(row) ? [position] : []))[index];
}

const FIELD_TEXT: Readonly<Record<Exclude<OptionField, "downloadLimit">, string>> = {
  headers: "These headers can't be used: at most 64, and 64 KiB together with the other options.",
  cookies: "These cookies can't be used: they must be printable ASCII, at most 8 KiB.",
  credentials: `This sign-in can't go to an http link unless you choose ${ALLOW_UNENCRYPTED}. Choose it, or use an https link.`,
  userAgent: "This user agent can't be used: it must be printable ASCII, at most 8 KiB.",
  referrer: "This referrer can't be used: it must be an http or https address without a user name or password, at most 8 KiB.",
  maxConnections: "Enter a whole number from 1 to 32.",
};

const HEADER_TEXT: Readonly<Record<HeaderPart | "row", (number: number) => string>> = {
  name: (number) =>
    `Header ${number}'s name can't be used. Use letters, digits, and !#$%&'*+-.^_\`|~ only, and not a header that Bitwire or another option sets, such as Host, Range, or Cookie.`,
  value: (number) => `Header ${number}'s value can't be used: it must be printable ASCII, at most 8 KiB.`,
  row: (number) => `Header ${number} can't be used.`,
};

const SIGN_IN_TEXT: Readonly<Record<SignInPart, string>> = {
  userName: "This user name can't be used: it can't be empty, hold a colon or a control character, or be over 8 KiB.",
  password: "This password can't be used: it can't hold a control character or be over 8 KiB.",
  token: "This token can't be used: letters, digits, and -._~+/, then any = signs, at most 8 KiB.",
  link: "The user name or password in this link can't be used. Take them out of the link and type them under Sign-in.",
};

/** What a refused option shared by the whole call means: the options of several sites cannot be shared. */
const SHARED_TEXT: Readonly<Partial<Record<OptionField, string>>> = {
  credentials: "The sign-in set for all of these links would reach more than one site. Give each link its own.",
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
  if (place.field === "downloadLimit") {
    return { downloadLimit: { text: place.limitText } };
  }
  if (place.field === "credentials" && place.signIn !== undefined) {
    return { credentials: { text: SIGN_IN_TEXT[place.signIn], signIn: place.signIn } };
  }
  return { [place.field]: { text: (place.scope === "shared" ? SHARED_TEXT[place.field] : undefined) ?? FIELD_TEXT[place.field] } };
}

/** The refusals left after a field is edited: its own is stale. */
export function withoutRefusal(refusals: RequestRefusals, field: OptionField): RequestRefusals {
  const { [field]: _stale, ...rest } = refusals;
  return rest;
}
