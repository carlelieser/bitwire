// Fields of settings, forms, add-dialog and step options (PLUGINS §7.2),
// read from a plugin's JSON. A field of a type this client does not know is
// left out, as a newer minor version may add types (PLUGINS §10).

import { contradiction } from "./fieldBounds";
import { isBoolean, isNumber, isObject, isString, JsonReader, Malformed, UNKNOWN_CHOICE } from "./json";
import { compilePattern } from "./patternMatch";
import type { Choice, ChoiceSource, Field, FieldType, Pattern, UrlField } from "./schema";
import { shownText, TEXT_BOUNDS } from "./text";

export const FIELD_BOUNDS = {
  /** Fields in one list: settings, a form, or one extension's fields. */
  fields: 64,
  /** Fixed choices of a select. */
  choices: 500,
  /** Entries a list or map may declare as its most. */
  items: 1_000,
  /** Entries when `maxItems` is not given. */
  defaultItems: 100,
} as const;

const SCHEME = /^[a-z][a-z0-9+.-]{0,31}$/;
const GRANTS: readonly NonNullable<UrlField["grant"]>[] = ["network", "sockets"];

const isStrings = (value: unknown): value is string[] => Array.isArray(value) && value.length <= FIELD_BOUNDS.items && value.every(isString);
const isStringMap = (value: unknown): value is Record<string, string> => isObject(value) && Object.values(value).every(isString);

/** A pattern compiled for texts of up to `maxLength`; a list entry or map key is at most 4,096 (PLUGINS §7.5). */
function patternAt(read: JsonReader, key: string, maxLength: number = TEXT_BOUNDS.input): Pattern | undefined {
  const source = read.optional(key, isString);
  if (source === undefined) {
    return undefined;
  }
  const matcher = compilePattern(source, maxLength);
  if (matcher === undefined) {
    throw new Malformed(`${read.path}.${key}`);
  }
  return { source, matcher };
}

function choiceOf(entry: unknown, path: string): Choice {
  if (typeof entry === "string") {
    return { value: entry, label: shownText(entry, "label") };
  }
  const read = new JsonReader(entry, path);
  const value = read.optional("value", isString);
  if (value === undefined) {
    throw new Malformed(`${path}.value`);
  }
  return { value, label: read.text("label", "label") };
}

function choicesAt(read: JsonReader): ChoiceSource {
  const source = read.optionalId("optionsFrom");
  return source === undefined ? { kind: "fixed", choices: read.list("options", { max: FIELD_BOUNDS.choices, read: choiceOf }) } : { kind: "source", name: source };
}

function schemesAt(read: JsonReader): string[] {
  const schemes = read.optional("schemes", isStrings) ?? ["https"];
  if (schemes.length === 0 || !schemes.every((scheme) => SCHEME.test(scheme))) {
    throw new Malformed(`${read.path}.schemes`);
  }
  return schemes;
}

/** Read only once `fieldOf` has left out a field whose grant this client does not know. */
function grantOf(read: JsonReader): UrlField["grant"] {
  const grant = read.choice("grant", GRANTS);
  return grant === UNKNOWN_CHOICE ? undefined : grant;
}

/** The entries whose value is set. */
function defined(entries: Record<string, unknown>): object {
  return Object.fromEntries(Object.entries(entries).filter(([, value]) => value !== undefined));
}

const lengthOf = (read: JsonReader) => read.count("maxLength", TEXT_BOUNDS.input) ?? TEXT_BOUNDS.input;
const itemsOf = (read: JsonReader) => read.count("maxItems", FIELD_BOUNDS.items) ?? FIELD_BOUNDS.defaultItems;

/** What each type adds to the common properties. */
const EXTRAS: Readonly<Record<FieldType, (read: JsonReader) => object>> = {
  string: (read) => {
    const maxLength = lengthOf(read);
    return defined({ default: read.optional("default", isString), pattern: patternAt(read, "pattern", maxLength), minLength: read.count("minLength", TEXT_BOUNDS.input), maxLength });
  },
  text: (read) => defined({ default: read.optional("default", isString), maxLength: lengthOf(read) }),
  number: (read) => defined({ default: read.optional("default", isNumber), min: read.optional("min", isNumber), max: read.optional("max", isNumber), step: read.optional("step", isNumber) }),
  bool: (read) => defined({ default: read.optional("default", isBoolean) }),
  select: (read) => defined({ default: read.optional("default", isString), options: choicesAt(read) }),
  multiselect: (read) => defined({ default: read.optional("default", isStrings), options: choicesAt(read) }),
  list: (read) => defined({ default: read.optional("default", isStrings), pattern: patternAt(read, "pattern"), maxItems: itemsOf(read) }),
  map: (read) => defined({ default: read.optional("default", isStringMap), keyPattern: patternAt(read, "keyPattern"), maxItems: itemsOf(read) }),
  secret: (read) => defined({ credentialKey: read.optionalId("credentialKey") }),
  url: (read) => defined({ default: read.optional("default", isString), schemes: schemesAt(read), grant: grantOf(read) }),
  path: (read) => defined({ default: read.optional("default", isString) }),
  button: (read) => ({ action: read.id("action") }),
  info: () => ({}),
};

const isFieldType = (value: unknown): value is FieldType => typeof value === "string" && Object.hasOwn(EXTRAS, value);

/** The field at `path`, or `undefined` for a type, or a `url` field's `grant`, this client does not know. */
export function fieldOf(entry: unknown, path: string): Field | undefined {
  const read = new JsonReader(entry, path);
  const type = read.optional("type", isString);
  const isUnknownGrant = type === "url" && read.choice("grant", GRANTS) === UNKNOWN_CHOICE;
  if (!isFieldType(type) || isUnknownGrant) {
    return undefined;
  }
  const common = defined({
    id: read.id("id"),
    type,
    label: read.text("label", "label"),
    description: read.optionalText("description", type === "info" ? "long" : "prose"),
    group: read.optionalId("group"),
    isRequired: read.optional("required", isBoolean) ?? false,
    placeholder: read.optionalText("placeholder", "label"),
    visibleWhen: read.predicate("visibleWhen"),
  });
  const field = { ...common, ...EXTRAS[type](read) } as Field;
  const wrong = contradiction(field);
  if (wrong !== undefined) {
    throw new Malformed(`${path}.${wrong}`);
  }
  return field;
}

/** A list of fields; two with one id are refused, as a form keys its values by id. */
export function fieldsAt(read: JsonReader, key: string): Field[] {
  const fields = read.list(key, { max: FIELD_BOUNDS.fields, read: fieldOf });
  if (new Set(fields.map((field) => field.id)).size !== fields.length) {
    throw new Malformed(`${read.path}.${key}`);
  }
  return fields;
}
