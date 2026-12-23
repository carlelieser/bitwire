// The plugin fields of the add dialog's rows (PLUGINS §7.5 "The add
// dialog"): which sections a row shows from what its probe says, what its
// predicates read, how the values go with `job.add`, and the engine's own
// check of them. Pure.

import type { AddInput } from "../engine/rpc.gen";
import { type PluginEntry, RUNNING } from "./contributions";
import type { JobFacts } from "./evaluate";
import { extensionOf, urlParts } from "./facts";
import { isId, isObject } from "./json";
import type { Field, FieldValue, Group } from "./schema";
import { checkValue, type FieldProblem } from "./validate";
import type { AddEntryPluginFields, PluginValues, ProbePluginFields, ProbeStep } from "./wire";

/** The most steps one probe answer names. */
export const MAX_PROBE_STEPS = 16;

const SCOPES: ReadonlySet<string> = new Set(["resource", "job", "batch"]);

function stepOf(raw: unknown): ProbeStep[] {
  if (!isObject(raw)) {
    return [];
  }
  const { pluginId, extension, scope } = raw;
  const isStep = isId(pluginId) && isId(extension) && typeof scope === "string" && SCOPES.has(scope);
  return isStep ? [{ pluginId, extension, scope: scope as ProbeStep["scope"] }] : [];
}

/** A probe answer's plugin fields, as the engine sent them; anything malformed is left out. */
export function probePluginFields(probe: unknown): ProbePluginFields {
  const raw = isObject(probe) ? probe : {};
  const plugin = isObject(raw["plugin"]) ? raw["plugin"] : undefined;
  const isPlugin = plugin !== undefined && isId(plugin["id"]) && isId(plugin["extension"]);
  const steps = Array.isArray(raw["steps"]) ? raw["steps"].slice(0, MAX_PROBE_STEPS).flatMap(stepOf) : [];
  return { ...(isPlugin ? { plugin: { id: plugin["id"] as string, extension: plugin["extension"] as string } } : {}), ...(steps.length === 0 ? {} : { steps }) };
}

/** One plugin's fields for a row: its resolver's answers, or one step's options. */
export interface Section {
  /** Unique in the dialog: `answers:<plugin id>`, or the step's name. */
  key: string;
  pluginId: string;
  pluginName: string;
  /** `plugin:<id>/<name>` for a step's options; none for answers. */
  step?: string;
  /** A `batch` step's: shown once for every row that runs it. */
  isShared: boolean;
  fields: readonly Field[];
  groups: readonly Group[];
}

/** What a row shows of plugins: its sections, and the names of plugins its probe named that are turned off. */
export interface RowPlugins {
  sections: Section[];
  off: string[];
}

export const stepName = (pluginId: string, extension: string) => `plugin:${pluginId}/${extension}`;

type Found = { kind: "on"; entry: PluginEntry & { description: NonNullable<PluginEntry["description"]> } } | { kind: "off"; name: string } | { kind: "none" };

function find(entries: ReadonlyMap<string, PluginEntry>, id: string): Found {
  const entry = entries.get(id);
  if (entry === undefined || entry.isLoading === true) {
    return { kind: "none" };
  }
  const description = entry.description;
  const isOn = RUNNING.has(entry.plugin.status) && description !== undefined;
  return isOn ? { kind: "on", entry: { ...entry, description } } : { kind: "off", name: entry.plugin.name };
}

/** The sections a row shows, in order: its resolver's answers, then each step's options. */
export function rowSections(entries: readonly PluginEntry[], probe: ProbePluginFields): RowPlugins {
  const byId = new Map(entries.map((entry) => [entry.plugin.id, entry]));
  const wanted = [...(probe.plugin === undefined ? [] : [{ pluginId: probe.plugin.id, extension: probe.plugin.extension, step: undefined }]), ...(probe.steps ?? []).map((step) => ({ ...step, step }))];
  const sections: Section[] = [];
  const off = new Set<string>();
  for (const want of wanted) {
    const found = find(byId, want.pluginId);
    if (found.kind === "off") {
      off.add(found.name);
    }
    if (found.kind !== "on") {
      continue;
    }
    const lists = want.step === undefined ? found.entry.description.addDialog : found.entry.description.stepOptions;
    const fields = lists.find((each) => each.extension === want.extension)?.fields ?? [];
    const name = want.step === undefined ? undefined : stepName(want.pluginId, want.extension);
    const key = name ?? `answers:${want.pluginId}`;
    const isNew = fields.length > 0 && !sections.some((section) => section.key === key);
    if (isNew) {
      sections.push({ key, pluginId: want.pluginId, pluginName: found.entry.plugin.name, ...(name === undefined ? {} : { step: name }), isShared: want.step?.scope === "batch", fields, groups: found.entry.description.groups });
    }
  }
  return { sections, off: [...off] };
}

/** What a row is, as its plugin fields' `job.*` reads it before any job exists. */
export interface RowFactsInput {
  input: string;
  /** The name it will be saved under. */
  name: string;
  mime?: string | undefined;
  size?: number | undefined;
  queue?: string | undefined;
}

export function rowFacts(row: RowFactsInput): JobFacts {
  const ext = extensionOf(row.name);
  const known = { ...(ext === undefined ? {} : { ext }), ...(row.mime === undefined ? {} : { mime: row.mime }), ...(row.size === undefined ? {} : { size: row.size }) };
  return { queue: row.queue ?? "", tags: [], meta: {}, ...urlParts(row.input), ...known };
}

/** A section and the values it sends. */
export interface SentSection {
  section: Section;
  values: PluginValues;
}

/** The `answers` and `stepOptions` of a row's `job.add` entry; a section that sends nothing is left out. */
export function entryPluginFields(sent: readonly SentSection[]): AddEntryPluginFields {
  const holding = sent.filter((each) => Object.keys(each.values).length > 0);
  const answers = holding.filter((each) => each.section.step === undefined).map((each) => [each.section.pluginId, each.values] as const);
  const steps = holding.flatMap((each) => (each.section.step === undefined ? [] : [[each.section.step, each.values] as const]));
  return { ...(answers.length === 0 ? {} : { answers: Object.fromEntries(answers) }), ...(steps.length === 0 ? {} : { stepOptions: Object.fromEntries(steps) }) };
}

/** A `job.add` input with its row's plugin fields; one that carries none is as it was. */
export function withPluginFields(input: AddInput, fields: AddEntryPluginFields): AddInput {
  if (Object.keys(fields).length === 0) {
    return input;
  }
  return typeof input === "string" ? { input, ...fields } : { ...input, ...fields };
}

/** What the engine refuses a sent value for, beyond a field's own checks. */
export type SentProblem = FieldProblem | { kind: "unknownField" } | { kind: "notABoolean" };

export interface ValueRefusal {
  fieldId: string;
  problem: SentProblem;
}

const HOLDS_NOTHING: ReadonlySet<string> = new Set(["button", "info"]);

function sentProblem(field: Field, value: unknown): SentProblem | undefined {
  if (field.type === "bool") {
    return typeof value === "boolean" ? undefined : { kind: "notABoolean" };
  }
  const choices = (field.type === "select" || field.type === "multiselect") && field.options.kind === "fixed" ? field.options.choices : undefined;
  return checkValue({ ...field, isRequired: false }, value as FieldValue, choices);
}

/**
 * The engine's check of the values a `job.add` entry sends for one section
 * (PLUGINS §7.5): each against its field, in the fields' order, then any id
 * no field holds. `required` and a source's choices are the client's alone.
 */
export function refusedValue(fields: readonly Field[], values: Readonly<Record<string, unknown>>): ValueRefusal | undefined {
  const holding = fields.filter((field) => !HOLDS_NOTHING.has(field.type));
  for (const field of holding) {
    const problem = Object.hasOwn(values, field.id) ? sentProblem(field, values[field.id]) : undefined;
    if (problem !== undefined) {
      return { fieldId: field.id, problem };
    }
  }
  const unknown = Object.keys(values).find((id) => !holding.some((field) => field.id === id));
  return unknown === undefined ? undefined : { fieldId: unknown, problem: { kind: "unknownField" } };
}
