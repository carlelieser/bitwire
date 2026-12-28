// The engine names the option (`data.field`) and where in the call it sits
// (`data.path`), never the value; the sentences are the window's own (FEATURES §5 "Advanced").

import { endSentence, engineData, reasonOf } from "../engine/errors";
import type { ErrorField } from "../engine/rpc.gen";
import { limitRefusal } from "../limits/refusal";
import { type HeaderRow, isFilled } from "./model";
import { allowUnencrypted } from "./signIn";
import { message } from "../i18n";

/** The request options a refusal can name; `ErrorField` also holds the limits' and the download's. */
export type OptionField = Extract<ErrorField, "headers" | "cookies" | "credentials" | "userAgent" | "referrer" | "maxConnections" | "downloadLimit">;

export type HeaderPart = "name" | "value";

/** What of a sign-in the engine refused: one of its values, or the link's own login; none names the sign-in as a whole. */
export type SignInPart = "userName" | "password" | "token" | "link";

export interface FieldRefusal {
  text: string;
  /** For `headers`: the row in the list as shown, and which of its two fields. */
  header?: { row: number; part?: HeaderPart };
  /** For `credentials`: the value or the link login that was refused. */
  signIn?: SignInPart;
}

export type RequestRefusals = Partial<Record<OptionField, FieldRefusal>>;

export type Scope = "entry" | "shared" | "own";

interface Where {
  scope: Scope;
  entry?: number;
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
  headers: message("request-headers-unusable"),
  cookies: message("request-cookies-unusable"),
  credentials: message("request-credentials-unusable", { allow: allowUnencrypted() }),
  userAgent: message("request-user-agent-unusable"),
  referrer: message("request-referrer-unusable"),
  maxConnections: message("request-connections-unusable"),
};

const HEADER_TEXT: Readonly<Record<HeaderPart | "row", (number: number) => string>> = {
  name: (number) => message("request-header-name-unusable", { number }),
  value: (number) => message("request-header-value-unusable", { number }),
  row: (number) => message("request-header-row-unusable", { number }),
};

const SIGN_IN_TEXT: Readonly<Record<SignInPart, string>> = {
  userName: message("request-sign-in-user-name-unusable"),
  password: message("request-sign-in-password-unusable"),
  token: message("request-sign-in-token-unusable"),
  link: message("request-sign-in-link-unusable"),
};

/** What a refused option shared by the whole call means: the options of several sites cannot be shared. */
const SHARED_TEXT: Readonly<Partial<Record<OptionField, string>>> = {
  credentials: message("request-shared-credentials"),
  headers: message("request-shared-headers"),
  cookies: message("request-shared-cookies"),
};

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

export function withoutRefusal(refusals: RequestRefusals, field: OptionField): RequestRefusals {
  const { [field]: _stale, ...rest } = refusals;
  return rest;
}
