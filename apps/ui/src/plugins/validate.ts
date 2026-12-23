// The client's own checks of a field's value (PLUGINS §7.2), before anything
// is sent. The engine and the plugin may still refuse what passes them.

import { checkList, checkMap, Meter } from "./fieldEntries";
import type { FieldProblem } from "./fieldProblem";
import { grantedHost, grantedPort, hasPortZero } from "./grants";
import type { Choice, Field, FieldValue, MapRows, MultiselectField, NumberField, Pattern, SelectField, UrlField } from "./schema";

export type { FieldProblem } from "./fieldProblem";

/** `""`, no value, or an empty list or map; a `bool` is never empty, and `null` is a value of the wrong type, not an empty one. */
export const isEmpty = (value: unknown): boolean => {
  if (value === undefined || value === "") {
    return true;
  }
  if (Array.isArray(value)) {
    return value.length === 0;
  }
  return typeof value === "object" && value !== null && Object.keys(value).length === 0;
};

const WRONG_TYPE: FieldProblem = { kind: "wrongType" };

const isStrings = (value: FieldValue): value is string[] => Array.isArray(value) && value.every((item) => typeof item === "string");

/** A form's rows, or an object of strings as the wire holds a map. */
function isMapValue(value: FieldValue): value is MapRows | Record<string, string> {
  if (Array.isArray(value)) {
    return value.every((row) => Array.isArray(row) && row.length === 2 && row.every((part) => typeof part === "string"));
  }
  return typeof value === "object" && value !== null && Object.values(value).every((item) => typeof item === "string");
}

const checkFinite = (field: NumberField, value: number): FieldProblem | undefined => (Number.isFinite(value) ? checkNumber(field, value) : { kind: "notANumber" });
const lengthOf = (text: string) => [...text].length;

function checkText(field: { pattern?: Pattern; minLength?: number; maxLength: number }, text: string, meter: Meter): FieldProblem | undefined {
  const length = lengthOf(text);
  if (length > field.maxLength) {
    return { kind: "tooLong", max: field.maxLength };
  }
  if (field.minLength !== undefined && length < field.minLength) {
    return { kind: "tooShort", min: field.minLength };
  }
  return meter.fits(field.pattern, text) === true ? undefined : { kind: "pattern" };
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

/**
 * An address with a host names one that reads as a host (PLUGINS §4), no
 * user name or password, which only a secret field holds (§7.5), and a
 * port above 0; a socket grant reaches a host on one port, so an address
 * whose scheme has no default port names one.
 */
function checkAddress(field: UrlField, url: URL): FieldProblem | undefined {
  const hasHost = url.host !== "" || field.grant !== undefined;
  if (hasHost && grantedHost(url) === undefined) {
    return { kind: "notAUrl" };
  }
  if (url.username !== "" || url.password !== "") {
    return { kind: "userInfo" };
  }
  if (hasPortZero(url)) {
    return { kind: "portZero" };
  }
  const isPortMissing = field.grant === "sockets" && grantedPort(url) === undefined;
  return isPortMissing ? { kind: "portRequired" } : undefined;
}

function checkUrl(field: UrlField, text: string): FieldProblem | undefined {
  if (!URL.canParse(text)) {
    return { kind: "notAUrl" };
  }
  const url = new URL(text);
  if (!field.schemes.includes(url.protocol.slice(0, -1))) {
    return { kind: "scheme", schemes: field.schemes };
  }
  return checkAddress(field, url);
}

function checkChoices(choices: readonly Choice[] | undefined, picked: readonly string[]): FieldProblem | undefined {
  const known = choices?.map((choice) => choice.value);
  return known === undefined || picked.every((value) => known.includes(value)) ? undefined : { kind: "notAChoice" };
}

/** A select's or multiselect's value that is set, against its `choices` when known. */
function checkChosen(field: SelectField | MultiselectField, value: FieldValue, choices: readonly Choice[] | undefined): FieldProblem | undefined {
  if (field.type === "select") {
    return typeof value === "string" ? checkChoices(choices, [value]) : WRONG_TYPE;
  }
  return isStrings(value) ? checkChoices(choices, value) : WRONG_TYPE;
}

/** A value that is set, checked against the rules of a field without choices. */
function checkSet(field: Exclude<Field, SelectField | MultiselectField>, value: FieldValue, meter: Meter): FieldProblem | undefined {
  switch (field.type) {
    case "string":
    case "text":
      return typeof value === "string" ? checkText(field, value, meter) : WRONG_TYPE;
    case "number":
      return typeof value === "number" ? checkFinite(field, value) : WRONG_TYPE;
    case "url":
      return typeof value === "string" ? checkUrl(field, value) : WRONG_TYPE;
    case "list":
      return isStrings(value) ? checkList(field, value, meter) : WRONG_TYPE;
    case "map":
      return isMapValue(value) ? checkMap(field, Array.isArray(value) ? value : Object.entries(value), meter) : WRONG_TYPE;
    case "bool":
      return typeof value === "boolean" ? undefined : WRONG_TYPE;
  }
  return undefined;
}

/** A field's check and the pattern steps it took. */
export interface CheckedValue {
  problem?: FieldProblem;
  steps: number;
}

/** The value's first problem, if any, and the work it took; every match of one field shares one budget of steps. */
export function checkValueCounted(field: Field, value: FieldValue, choices?: readonly Choice[]): CheckedValue {
  if (isEmpty(value)) {
    return field.isRequired ? { problem: { kind: "required" }, steps: 0 } : { steps: 0 };
  }
  if (value === null) {
    return { problem: WRONG_TYPE, steps: 0 };
  }
  if (field.type === "select" || field.type === "multiselect") {
    const chosen = checkChosen(field, value, choices);
    return chosen === undefined ? { steps: 0 } : { problem: chosen, steps: 0 };
  }
  const meter = new Meter();
  const problem = checkSet(field, value, meter);
  return problem === undefined ? { steps: meter.steps } : { problem, steps: meter.steps };
}

/** The first problem with the value, or `undefined` when it passes. A field that is empty and not required passes. */
export function checkValue(field: Field, value: FieldValue, choices?: readonly Choice[]): FieldProblem | undefined {
  return checkValueCounted(field, value, choices).problem;
}
