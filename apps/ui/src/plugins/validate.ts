// The client's own checks of a field's value (PLUGINS §7.2), before anything
// is sent. The engine and the plugin may still refuse what passes them.

import { matches } from "./patternMatch";
import type { Choice, Field, FieldValue, ListField, MapField, MapRows, NumberField, Pattern, UrlField } from "./schema";

export type FieldProblem =
  | { kind: "required" }
  | { kind: "pattern" }
  | { kind: "tooShort"; min: number }
  | { kind: "tooLong"; max: number }
  | { kind: "notANumber" }
  | { kind: "belowMin"; min: number }
  | { kind: "aboveMax"; max: number }
  | { kind: "notAStep"; step: number }
  | { kind: "notAChoice" }
  | { kind: "tooMany"; max: number }
  | { kind: "itemPattern"; index: number }
  | { kind: "keyPattern"; index: number }
  | { kind: "duplicateKey"; index: number }
  | { kind: "notAUrl" }
  | { kind: "scheme"; schemes: string[] };

const isEmpty = (value: FieldValue): boolean => {
  if (value === undefined || value === "") {
    return true;
  }
  return Array.isArray(value) ? value.length === 0 : typeof value === "object" && Object.keys(value).length === 0;
};

const isStrings = (value: FieldValue): value is string[] => Array.isArray(value) && value.every((item) => typeof item === "string");
const fits = (pattern: Pattern | undefined, text: string) => pattern === undefined || matches(pattern.matcher, text);
const lengthOf = (text: string) => [...text].length;

function checkText(field: { pattern?: Pattern; minLength?: number; maxLength: number }, text: string): FieldProblem | undefined {
  const length = lengthOf(text);
  if (length > field.maxLength) {
    return { kind: "tooLong", max: field.maxLength };
  }
  if (field.minLength !== undefined && length < field.minLength) {
    return { kind: "tooShort", min: field.minLength };
  }
  return fits(field.pattern, text) ? undefined : { kind: "pattern" };
}

/** A step counts from `min` when there is one, else from 0. */
function checkNumber(field: NumberField, value: number): FieldProblem | undefined {
  if (field.min !== undefined && value < field.min) {
    return { kind: "belowMin", min: field.min };
  }
  if (field.max !== undefined && value > field.max) {
    return { kind: "aboveMax", max: field.max };
  }
  const steps = field.step === undefined || field.step <= 0 ? 0 : (value - (field.min ?? 0)) / field.step;
  return Math.abs(steps - Math.round(steps)) < 1e-9 ? undefined : { kind: "notAStep", step: field.step ?? 0 };
}

function checkList(field: ListField, items: string[]): FieldProblem | undefined {
  if (items.length > field.maxItems) {
    return { kind: "tooMany", max: field.maxItems };
  }
  const index = items.findIndex((item) => !fits(field.pattern, item));
  return index < 0 ? undefined : { kind: "itemPattern", index };
}

function checkMap(field: MapField, entries: [string, string][]): FieldProblem | undefined {
  if (entries.length > field.maxItems) {
    return { kind: "tooMany", max: field.maxItems };
  }
  const keys = entries.map(([key]) => key);
  const badKey = keys.findIndex((key) => key === "" || !fits(field.keyPattern, key));
  if (badKey >= 0) {
    return { kind: "keyPattern", index: badKey };
  }
  const duplicate = keys.findIndex((key, index) => keys.indexOf(key) !== index);
  return duplicate < 0 ? undefined : { kind: "duplicateKey", index: duplicate };
}

function checkUrl(field: UrlField, text: string): FieldProblem | undefined {
  if (!URL.canParse(text)) {
    return { kind: "notAUrl" };
  }
  const scheme = new URL(text).protocol.slice(0, -1);
  return field.schemes.includes(scheme) ? undefined : { kind: "scheme", schemes: field.schemes };
}

function checkChoices(choices: readonly Choice[] | undefined, picked: readonly string[]): FieldProblem | undefined {
  const known = choices?.map((choice) => choice.value);
  return known === undefined || picked.every((value) => known.includes(value)) ? undefined : { kind: "notAChoice" };
}

/** A value that is set, checked against its field's rules; `choices` are a select's, when known. */
function checkSet(field: Field, value: FieldValue, choices?: readonly Choice[]): FieldProblem | undefined {
  switch (field.type) {
    case "string":
    case "text":
      return typeof value === "string" ? checkText(field, value) : { kind: "pattern" };
    case "number":
      return typeof value === "number" && Number.isFinite(value) ? checkNumber(field, value) : { kind: "notANumber" };
    case "url":
      return typeof value === "string" ? checkUrl(field, value) : { kind: "notAUrl" };
    case "select":
      return typeof value === "string" ? checkChoices(choices, [value]) : { kind: "notAChoice" };
    case "multiselect":
      return isStrings(value) ? checkChoices(choices, value) : { kind: "notAChoice" };
    case "list":
      return isStrings(value) ? checkList(field, value) : { kind: "pattern" };
    case "map":
      return typeof value === "object" ? checkMap(field, Array.isArray(value) ? (value as MapRows) : Object.entries(value)) : { kind: "keyPattern", index: 0 };
  }
  return undefined;
}

/** The first problem with the value, or `undefined` when it passes. A field that is empty and not required passes. */
export function checkValue(field: Field, value: FieldValue, choices?: readonly Choice[]): FieldProblem | undefined {
  if (isEmpty(value)) {
    return field.isRequired ? { kind: "required" } : undefined;
  }
  return checkSet(field, value, choices);
}
