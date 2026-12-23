// One set of plugin values a `job.add` carries for an extension (PLUGINS §7.5
// "The add dialog", "What the engine checks", steps 2 to 4): what a form
// sends, and the engine's check of what it is sent. Pure.

import type { JobFacts } from "./evaluate";
import { type FormState, pluginValues, shownFields, startForm } from "./form";
import type { Field, FieldValue } from "./schema";
import { checkValue, type FieldProblem, isEmpty } from "./validate";

/** What the engine refuses a sent value for: beyond a field's own checks, a key no field has. */
export type ValueProblem = FieldProblem | { kind: "unknownField" };

export interface ValueRefusal {
  fieldId: string;
  problem: ValueProblem;
}

const HOLDS_NOTHING: ReadonlySet<string> = new Set(["button", "info"]);
const holdsValue = (field: Field) => !HOLDS_NOTHING.has(field.type);
const STRING_TYPES: ReadonlySet<string> = new Set(["string", "text", "url", "select"]);
const LIST_TYPES: ReadonlySet<string> = new Set(["list", "multiselect"]);

const isStringList = (value: unknown) => Array.isArray(value) && value.every((item) => typeof item === "string");
const isStringObject = (value: unknown) => typeof value === "object" && value !== null && !Array.isArray(value) && Object.values(value).every((item) => typeof item === "string");

/** Whether a wire value is of its field's JSON type; `null` is of none. */
export function isOfType(field: Field, value: unknown): boolean {
  if (STRING_TYPES.has(field.type)) {
    return typeof value === "string";
  }
  if (LIST_TYPES.has(field.type)) {
    return isStringList(value);
  }
  const byType: Readonly<Record<string, (each: unknown) => boolean>> = {
    number: (each) => typeof each === "number" && Number.isFinite(each),
    bool: (each) => typeof each === "boolean",
    map: isStringObject,
  };
  return byType[field.type]?.(value) ?? false;
}

/** Ids in the one order both sides take them: by code point. */
export const sortedIds = (ids: Iterable<string>): string[] => [...ids].sort((left, right) => (left < right ? -1 : left > right ? 1 : 0));

/** Step 2: each key, sorted, names a field that holds a value, and holds that field's type. */
function refusedKey(fields: ReadonlyMap<string, Field>, values: Readonly<Record<string, unknown>>): ValueRefusal | undefined {
  for (const id of sortedIds(Object.keys(values))) {
    const field = fields.get(id);
    if (field === undefined) {
      return { fieldId: id, problem: { kind: "unknownField" } };
    }
    if (!isOfType(field, values[id])) {
      return { fieldId: id, problem: { kind: "wrongType" } };
    }
  }
  return undefined;
}

/** Step 3: the fields shown once empties are dropped, read from the values left and the row. */
function shownOnes(fields: readonly Field[], values: Readonly<Record<string, unknown>>, job: JobFacts | undefined): Field[] {
  const kept = Object.entries(values).filter(([, value]) => !isEmpty(value));
  const state: FormState = { ...startForm(fields), values: new Map(kept as [string, FieldValue][]), ...(job === undefined ? {} : { job }) };
  return shownFields(state).filter(holdsValue);
}

const fixedChoices = (field: Field) => ((field.type === "select" || field.type === "multiselect") && field.options.kind === "fixed" ? field.options.choices : undefined);

/**
 * The engine's check of one set of values against its extension's fields:
 * keys in sorted order (unknown, then of the wrong type), then empties and
 * hidden fields dropped, then each shown field in sorted order (`required`,
 * then its own checks, a source's choices aside). `job` is the row's facts,
 * none for a batch step's values.
 */
export function refusedValues(fields: readonly Field[], values: Readonly<Record<string, unknown>>, job?: JobFacts): ValueRefusal | undefined {
  const holding = new Map(fields.filter(holdsValue).map((field) => [field.id, field]));
  const refused = refusedKey(holding, values);
  if (refused !== undefined) {
    return refused;
  }
  const shown = new Map(shownOnes(fields, values, job).map((field) => [field.id, field]));
  for (const id of sortedIds(shown.keys())) {
    const field = shown.get(id) as Field;
    const value = Object.hasOwn(values, id) ? values[id] : undefined;
    const problem = checkValue(field, value as FieldValue, fixedChoices(field));
    if (problem !== undefined) {
      return { fieldId: id, problem };
    }
  }
  return undefined;
}

/** What a form sends: each shown field that holds a value, never an empty one. */
export function addValues(state: FormState): Record<string, unknown> {
  return Object.fromEntries(Object.entries(pluginValues(state)).filter(([, value]) => !isEmpty(value)));
}
