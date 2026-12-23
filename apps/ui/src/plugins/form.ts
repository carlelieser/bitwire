// A plugin form's values as pure steps (PLUGINS §7.2): where they start,
// which fields show, what each shown field's problem is, and what is sent.
// Settings forms, `show-form` and `needs-input` forms all use it. Field ids
// are the plugin's to choose, so everything keyed by one is a `Map`, and a
// saved value is read only when the engine sent it as its own key.

import { holds, type JobFacts, type PredicateSettings } from "./evaluate";
import type { Choice, Field, FieldValue, FormValues, MapRows } from "./schema";
import { urlOrigin } from "./urlOrigin";
import { checkValue, type FieldProblem, isEmpty } from "./validate";

export interface FormState {
  fields: readonly Field[];
  values: FormValues;
  /** Secrets the engine holds; an empty field keeps one. */
  savedSecrets: ReadonlySet<string>;
  /** Fields edited since the form opened; a problem shows once a field is edited or the form was sent. */
  touched: ReadonlySet<string>;
  isSubmitted: boolean;
  /** The engine's words for a refused value, by field id, until the field changes. */
  refusals: ReadonlyMap<string, string>;
  /** What `job.*` reads in `visibleWhen`, for a form about one row of the add dialog (PLUGINS §7.5). */
  job?: JobFacts;
  /** Fields that start with the value the engine saved; one the client's check refuses stops no send until it is edited (PLUGINS §7.5). */
  fromSaved: ReadonlySet<string>;
  /** `url` fields whose saved user name and password the engine took out before sending the value. */
  userInfoRemoved: ReadonlySet<string>;
}

/** Fields that hold no value. */
const HOLDS_NOTHING: ReadonlySet<string> = new Set(["button", "info"]);

const holdsValue = (field: Field) => !HOLDS_NOTHING.has(field.type);

/** A value the engine sent under `id`, never one an object inherits. */
export const savedValue = (saved: Readonly<Record<string, unknown>>, id: string): unknown => (Object.hasOwn(saved, id) ? saved[id] : undefined);

function startValue(field: Field, saved: Readonly<Record<string, unknown>>): FieldValue {
  const stored = savedValue(saved, field.id);
  const isStored = stored !== undefined && field.type !== "secret";
  const value = (isStored ? stored : "default" in field ? field.default : undefined) as FieldValue;
  const isMapObject = field.type === "map" && typeof value === "object" && !Array.isArray(value);
  return isMapObject ? Object.entries(value) : value;
}

/** A saved value to keep: an empty one keeps nothing, so a required field left empty still stops a send. */
function isFromSaved(field: Field, saved: Readonly<Record<string, unknown>>): boolean {
  const value = savedValue(saved, field.id) as FieldValue;
  return holdsValue(field) && field.type !== "secret" && !isEmpty(value);
}

/** Values from what is saved, else each field's default; secrets start empty, and a saved one is marked. */
export function startForm(fields: readonly Field[], saved: Readonly<Record<string, unknown>> = {}, userInfoRemoved: readonly string[] = []): FormState {
  const values = new Map(fields.filter(holdsValue).map((field) => [field.id, startValue(field, saved)]));
  const savedSecrets = new Set(fields.filter((field) => field.type === "secret" && savedValue(saved, field.id) === true).map((field) => field.id));
  const fromSaved = new Set(fields.filter((field) => isFromSaved(field, saved)).map((field) => field.id));
  const removed = new Set(userInfoRemoved.filter((id) => fromSaved.has(id)));
  return { fields, values, savedSecrets, touched: new Set(), isSubmitted: false, refusals: new Map(), fromSaved, userInfoRemoved: removed };
}

/** The field still holds the value the engine saved: it was not edited since the form opened. */
export const isAsSaved = (state: FormState, id: string) => state.fromSaved.has(id) && !state.touched.has(id);

/** A new value: the field counts as edited, and the engine's refusal of it goes. */
export function edit(state: FormState, id: string, value: FieldValue): FormState {
  const refusals = new Map([...state.refusals].filter(([refusedId]) => refusedId !== id));
  return { ...state, values: new Map([...state.values, [id, value]]), touched: new Set([...state.touched, id]), refusals };
}

function predicateValue(field: Field, value: FieldValue, savedSecrets: ReadonlySet<string>): string | number | boolean | undefined {
  if (field.type === "secret") {
    return value === "" || value === undefined ? (savedSecrets.has(field.id) ? "saved" : "") : "saved";
  }
  if (field.type === "url") {
    return typeof value === "string" ? urlOrigin(value) : undefined;
  }
  const isScalar = typeof value === "string" || typeof value === "number" || typeof value === "boolean";
  return isScalar ? value : undefined;
}

/** What `settings.<id>` reads in `visibleWhen` (PLUGINS §7.5): a `url` its origin, as in every predicate. */
export function predicateSettings(state: FormState): PredicateSettings {
  const entries = state.fields.flatMap((field) => {
    const value = predicateValue(field, state.values.get(field.id), state.savedSecrets);
    return value === undefined ? [] : [[field.id, value] as const];
  });
  return Object.fromEntries(entries);
}

/** Fields whose `visibleWhen` holds now, in order. */
export function shownFields(state: FormState): Field[] {
  const scope = { settings: predicateSettings(state), ...(state.job === undefined ? {} : { job: state.job }) };
  return state.fields.filter((field) => field.visibleWhen === undefined || holds(field.visibleWhen, scope));
}

/** Choices of select fields, by field id, once loaded. */
export type LoadedChoices = ReadonlyMap<string, readonly Choice[]>;

function choicesOf(field: Field, loaded: LoadedChoices): readonly Choice[] | undefined {
  if (field.type !== "select" && field.type !== "multiselect") {
    return undefined;
  }
  return field.options.kind === "fixed" ? field.options.choices : loaded.get(field.id);
}

/** Every shown field's problem, the client's own check first; a secret that is saved passes empty. */
export function problemsOf(state: FormState, loaded: LoadedChoices = new Map()): Map<string, FieldProblem> {
  const entries = shownFields(state).flatMap((field) => {
    const isKept = field.type === "secret" && state.savedSecrets.has(field.id);
    const problem = isKept ? undefined : checkValue(field, state.values.get(field.id), choicesOf(field, loaded));
    return problem === undefined ? [] : [[field.id, problem] as const];
  });
  return new Map(entries);
}

/** The problems that stop a send: a saved value the person has not changed is left as saved instead (PLUGINS §7.5). */
export function blockingProblems(state: FormState, loaded: LoadedChoices = new Map()): Map<string, FieldProblem> {
  return new Map([...problemsOf(state, loaded)].filter(([id]) => !isAsSaved(state, id)));
}

/** The problems a person should see now: on fields edited or holding a saved value, or on all once the form was sent. */
export function shownProblems(state: FormState, loaded: LoadedChoices = new Map()): Map<string, FieldProblem> {
  const all = problemsOf(state, loaded);
  return new Map([...all].filter(([id]) => state.isSubmitted || state.touched.has(id) || isAsSaved(state, id)));
}

/** A value as it is sent: a map's rows become an object. */
function wireValue(field: Field, value: FieldValue): unknown {
  return field.type === "map" && Array.isArray(value) ? Object.fromEntries(value as MapRows) : value;
}

/** The shown fields' values, without fields that hold nothing; a secret left empty is left out, keeping a saved one. */
function shownValues(state: FormState): Record<string, unknown> {
  const entries = shownFields(state).flatMap((field) => {
    const value = state.values.get(field.id);
    const isKeptSecret = field.type === "secret" && (value === "" || value === undefined);
    return !holdsValue(field) || isKeptSecret || value === undefined ? [] : [[field.id, wireValue(field, value)] as const];
  });
  return Object.fromEntries(entries);
}

/**
 * What a settings form saves through `plugin.setSettings`, the one call a
 * secret goes to (PLUGINS §7.5): the shown fields' values, but a saved
 * value the client's check refuses and the person left as it was, which the
 * engine keeps as saved.
 */
export function sentValues(state: FormState, loaded: LoadedChoices = new Map()): Record<string, unknown> {
  const problems = problemsOf(state, loaded);
  return Object.fromEntries(Object.entries(shownValues(state)).filter(([id]) => !(problems.has(id) && isAsSaved(state, id))));
}

/** What the plugin itself may see, in `plugin.invoke` and `plugin.options`: the values, never a secret (PLUGINS §7.5). */
export function pluginValues(state: FormState): Record<string, unknown> {
  const isSecret = new Set(state.fields.filter((field) => field.type === "secret").map((field) => field.id));
  return Object.fromEntries(Object.entries(shownValues(state)).filter(([id]) => !isSecret.has(id)));
}

/** The form for new fields after an update: values of fields that kept their id and type stay. */
export function carryOver(state: FormState, fields: readonly Field[]): FormState {
  const before = new Map(state.fields.map((field) => [field.id, field.type]));
  const next = startForm(fields);
  const isKept = (field: Field) => before.get(field.id) === field.type && state.values.has(field.id);
  const values = new Map([...next.values, ...fields.filter(isKept).map((field) => [field.id, state.values.get(field.id)] as const)]);
  const touched = new Set([...state.touched].filter((id) => values.has(id)));
  const kept = new Set(fields.filter(isKept).map((field) => field.id));
  const fromSaved = new Set([...state.fromSaved].filter((id) => kept.has(id)));
  const userInfoRemoved = new Set([...state.userInfoRemoved].filter((id) => kept.has(id)));
  return { ...next, values, savedSecrets: state.savedSecrets, touched, fromSaved, userInfoRemoved };
}

/** The form after a send was refused for these fields; the problems show on every field from now on. */
export function refused(state: FormState, refusals: ReadonlyMap<string, string>): FormState {
  return { ...state, isSubmitted: true, refusals };
}

/** The form marked as sent, so every problem shows. */
export function submitted(state: FormState): FormState {
  return { ...state, isSubmitted: true };
}
