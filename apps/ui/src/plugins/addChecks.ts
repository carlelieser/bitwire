// The engine's check of the plugin values one `job.add` carries (PLUGINS §7.5
// "The add dialog", "What the engine checks"), in its order: the call's
// `options.stepOptions`, then each entry's `answers` and then `stepOptions`;
// keys sorted; each set as a whole, then its values. The cases shared with
// the engine (`addChecks`) run it, and the preview's engine refuses with it.
// Pure.

import { type AddPlace, addPath } from "./addPath";
import { rowFacts } from "./addFields";
import { refusedValues, sortedIds, type ValueProblem } from "./addValues";
import type { JobFacts } from "./evaluate";
import { isObject } from "./json";
import { extensionKey, extensionOfKey, type ExtensionRef } from "./pluginId";
import type { Description, Field } from "./schema";
import type { AddEntryPluginFields, StepScope } from "./wire";

/** The most keys an entry's `answers`, a `stepOptions`, and one set's values hold. */
export const ADD_BOUNDS = { answers: 1, stepOptions: 16, values: 64 } as const;

/** An extension a running plugin has, as its manifest declares it. */
export type DeclaredExtension = { kind: "resolver"; name: string } | { kind: "postProcessor"; name: string; scope: StepScope };

/** A running plugin as the engine holds it when the add is made; no description when the engine refused it. */
export interface RunningPlugin {
  extensions: readonly DeclaredExtension[];
  description?: Description;
}

/** What the engine knows when it checks an add. */
export interface AddWorld {
  plugins: ReadonlyMap<string, RunningPlugin>;
  /** The resolver the registry selects first for an input and probed type, as `plugin:<id>/<name>`; none when it is no running plugin's. */
  firstResolver: (input: string, mime: string | undefined) => string | undefined;
  defaultQueue: string;
}

export type SetProblem = { kind: "tooManyKeys" } | { kind: "notAStepName" } | { kind: "unknownPlugin" } | { kind: "unknownExtension" } | { kind: "notItsResolver" } | { kind: "wrongScope" } | { kind: "descriptionRefused" } | { kind: "notAnObject" };

export interface AddRefusal {
  path: string;
  field: AddPlace["field"];
  problem: SetProblem | ValueProblem;
}

/** The fields a set's extension takes, or why it takes none. */
type Taken = { fields: readonly Field[] } | SetProblem;

/** One map of sets: where it is, its bound, what its keys may name, and the row its values are about. */
interface MapCheck {
  place: Pick<AddPlace, "entry" | "field">;
  bound: number;
  world: AddWorld;
  takes: (ref: ExtensionRef, plugin: RunningPlugin) => Taken;
  job?: JobFacts;
}

function refusal(check: MapCheck, problem: AddRefusal["problem"], at: Pick<AddPlace, "key" | "fieldId"> = {}): AddRefusal {
  return { path: addPath({ ...check.place, ...at }), field: check.place.field, problem };
}

function fieldsOf(plugin: RunningPlugin, list: "addDialog" | "stepOptions", name: string): Taken {
  if (plugin.description === undefined) {
    return { kind: "descriptionRefused" };
  }
  return { fields: plugin.description[list].find((each) => each.extension === name)?.fields ?? [] };
}

function checkSet(check: MapCheck, key: string, values: unknown): AddRefusal | undefined {
  const ref = extensionOfKey(key);
  if (ref === undefined) {
    return refusal(check, { kind: "notAStepName" });
  }
  const plugin = check.world.plugins.get(ref.pluginId);
  if (plugin === undefined) {
    return refusal(check, { kind: "unknownPlugin" }, { key });
  }
  const taken = check.takes(ref, plugin);
  if (!("fields" in taken)) {
    return refusal(check, taken, { key });
  }
  if (!isObject(values)) {
    return refusal(check, { kind: "notAnObject" }, { key });
  }
  if (Object.keys(values).length > ADD_BOUNDS.values) {
    return refusal(check, { kind: "tooManyKeys" }, { key });
  }
  const found = refusedValues(taken.fields, values, check.job);
  return found === undefined ? undefined : refusal(check, found.problem, { key, fieldId: found.fieldId });
}

function checkMap(check: MapCheck, map: unknown): AddRefusal | undefined {
  if (map === undefined) {
    return undefined;
  }
  if (!isObject(map) || Object.keys(map).length > check.bound) {
    return refusal(check, { kind: "tooManyKeys" });
  }
  for (const key of sortedIds(Object.keys(map))) {
    const found = checkSet(check, key, map[key]);
    if (found !== undefined) {
      return found;
    }
  }
  return undefined;
}

/** A post-processor's options: of a `batch` step only in the call, of any other only in an entry. */
function stepTakes(isCall: boolean) {
  return (ref: ExtensionRef, plugin: RunningPlugin): Taken => {
    const step = plugin.extensions.find((each) => each.kind === "postProcessor" && each.name === ref.extension);
    if (step?.kind !== "postProcessor") {
      return { kind: "unknownExtension" };
    }
    return (step.scope === "batch") === isCall ? fieldsOf(plugin, "stepOptions", ref.extension) : { kind: "wrongScope" };
  };
}

/** An entry's answers: only for the resolver its input and probed type are given to first. */
function answersTake(first: string | undefined) {
  return (ref: ExtensionRef, plugin: RunningPlugin): Taken => {
    const isResolver = plugin.extensions.some((each) => each.kind === "resolver" && each.name === ref.extension);
    if (!isResolver) {
      return { kind: "unknownExtension" };
    }
    return extensionKey(ref) === first ? fieldsOf(plugin, "addDialog", ref.extension) : { kind: "notItsResolver" };
  };
}

/** A `job.add` entry as the check reads it. */
export type CheckedEntry = string | ({ input: string; name?: string } & AddEntryPluginFields);

export interface CheckedAdd {
  inputs: readonly CheckedEntry[];
  options?: { queue?: string; stepOptions?: unknown };
}

function checkEntry(entry: CheckedEntry, entryIndex: number, context: { world: AddWorld; queue: string }): AddRefusal | undefined {
  if (typeof entry === "string") {
    return undefined;
  }
  const job = rowFacts({ input: entry.input, name: entry.name, suggestedName: entry.suggestedName, mime: entry.mime, size: entry.size, queue: context.queue });
  const base = { world: context.world, job };
  const answers = { ...base, place: { entry: entryIndex, field: "answers" as const }, bound: ADD_BOUNDS.answers, takes: answersTake(context.world.firstResolver(entry.input, entry.mime)) };
  const steps = { ...base, place: { entry: entryIndex, field: "stepOptions" as const }, bound: ADD_BOUNDS.stepOptions, takes: stepTakes(false) };
  return checkMap(answers, entry.answers) ?? checkMap(steps, entry.stepOptions);
}

/** The first plugin value the engine refuses in a `job.add`, in its order; none when it takes them all. */
export function refusedAdd(params: CheckedAdd, world: AddWorld): AddRefusal | undefined {
  const call: MapCheck = { world, place: { field: "stepOptions" }, bound: ADD_BOUNDS.stepOptions, takes: stepTakes(true) };
  const context = { world, queue: params.options?.queue ?? world.defaultQueue };
  return checkMap(call, params.options?.stepOptions) ?? params.inputs.reduce<AddRefusal | undefined>((found, entry, index) => found ?? checkEntry(entry, index, context), undefined);
}
