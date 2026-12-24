// The plugin fields of the add dialog's rows (PLUGINS §7.5 "The add
// dialog"): which sections a row shows from the resolver its probe names and
// the steps its plan holds, what their predicates read, and how the values
// go with `job.add`. Pure.

import type { AddInput, FieldValue } from "../engine/rpc.gen";
import { type PluginEntry, RUNNING } from "./contributions";
import type { JobFacts } from "./evaluate";
import { extensionOf, urlParts } from "./facts";
import { isObject } from "./json";
import { extensionKey, isExtensionName, isPluginId } from "./pluginId";
import type { Description, Field, Group } from "./schema";
import type { AddEntryPluginFields, ExtensionValues, PlannedStep, PluginValues, ProbePluginFields } from "./wire";

/** A probe answer's resolver, as the engine sent it; a malformed one is none. */
export function probePluginFields(probe: unknown): ProbePluginFields {
  const plugin = isObject(probe) && isObject(probe["plugin"]) ? probe["plugin"] : undefined;
  const id = plugin?.["id"];
  const extension = plugin?.["extension"];
  return isPluginId(id) && isExtensionName(extension) ? { plugin: { id, extension } } : {};
}

/** One plugin's fields for a row: its resolver's answers, or one step's options. */
export interface Section {
  /** Unique in a row: the kind and the extension. */
  key: string;
  /** `plugin:<id>/<name>`, as `job.add` keys the values. */
  extension: string;
  /** The extension's own name, for its option sources' surface. */
  name: string;
  kind: "answers" | "steps";
  pluginId: string;
  pluginName: string;
  /** A `batch` step's: shown once for the rows of a batch that run it. */
  isShared: boolean;
  fields: readonly Field[];
  groups: readonly Group[];
}

/** What a row shows of plugins: its sections, and the plugins it names whose fields it can't show, by why. */
export interface RowPlugins {
  sections: Section[];
  /** Named, but `plugin.list` shows them not running. */
  off: string[];
  /** Running, but their descriptions were refused. */
  undescribed: string[];
  /** Running, with descriptions still to come. */
  loading: string[];
}

export const NO_ROW_PLUGINS: RowPlugins = { sections: [], off: [], undescribed: [], loading: [] };

/** The list by plugin id, made once for each list. */
export const pluginsById = (entries: readonly PluginEntry[]): ReadonlyMap<string, PluginEntry> => new Map(entries.map((entry) => [entry.plugin.id, entry]));

interface Wanted {
  kind: Section["kind"];
  pluginId: string;
  extension: string;
  scope?: PlannedStep["scope"];
}

const wantedOf = (probe: ProbePluginFields, steps: readonly PlannedStep[]): Wanted[] => [
  ...(probe.plugin === undefined ? [] : [{ kind: "answers" as const, pluginId: probe.plugin.id, extension: probe.plugin.extension }]),
  ...steps.map((step) => ({ kind: "steps" as const, ...step })),
];

function sectionOf(want: Wanted, entry: PluginEntry, description: Description): Section | undefined {
  const list = want.kind === "answers" ? description.addDialog : description.stepOptions;
  const fields = list.find((each) => each.extension === want.extension)?.fields ?? [];
  if (fields.length === 0) {
    return undefined;
  }
  const extension = extensionKey(want);
  return { key: `${want.kind} ${extension}`, extension, name: want.extension, kind: want.kind, pluginId: want.pluginId, pluginName: entry.plugin.name, isShared: want.scope === "batch", fields, groups: description.groups };
}

/** Why a named plugin shows nothing, if it doesn't; none for a plugin the list does not have. */
function hiddenBy(entry: PluginEntry): keyof Omit<RowPlugins, "sections"> | undefined {
  if (!RUNNING.has(entry.plugin.status)) {
    return "off";
  }
  if (entry.isLoading === true) {
    return "loading";
  }
  return entry.description === undefined ? "undescribed" : undefined;
}

/** The sections a row shows, in order: its resolver's answers, then each planned step's options. */
export function rowSections(byId: ReadonlyMap<string, PluginEntry>, probe: ProbePluginFields, steps: readonly PlannedStep[]): RowPlugins {
  const found: RowPlugins = { sections: [], off: [], undescribed: [], loading: [] };
  for (const want of wantedOf(probe, steps)) {
    const entry = byId.get(want.pluginId);
    const hidden = entry === undefined ? undefined : hiddenBy(entry);
    if (hidden !== undefined) {
      found[hidden] = [...new Set([...found[hidden], entry?.plugin.name ?? ""])];
    }
    const section = entry?.description === undefined || hidden !== undefined ? undefined : sectionOf(want, entry, entry.description);
    if (section !== undefined && !found.sections.some((each) => each.key === section.key)) {
      found.sections.push(section);
    }
  }
  return found;
}

/** What a row is, as its plugin fields' `job.*` reads it before any job exists. */
export interface RowFactsInput {
  input: string;
  /** The typed name. */
  name?: string | undefined;
  /** The name its probe found. */
  suggestedName?: string | undefined;
  mime?: string | undefined;
  size?: number | undefined;
  queue?: string | undefined;
}

/** The last segment of the link's path, as written. */
const lastSegment = (input: string) => (URL.canParse(input) ? (new URL(input).pathname.split("/").pop() ?? "") : "");

export function rowFacts(row: RowFactsInput): JobFacts {
  const name = row.name !== undefined && row.name !== "" ? row.name : (row.suggestedName ?? lastSegment(row.input));
  const ext = extensionOf(name);
  const known = { ...(ext === undefined ? {} : { ext }), ...(row.mime === undefined ? {} : { mime: row.mime }), ...(row.size === undefined ? {} : { size: row.size }) };
  return { queue: row.queue ?? "", tags: [], meta: {}, ...urlParts(row.input), ...known };
}

/** A section and the values its form holds. */
export interface SentSection {
  section: Section;
  values: Readonly<Record<string, unknown>>;
}

const isText = (value: unknown): value is string => typeof value === "string";

/** Whether a form's value is one the engine takes: a string, a finite number, a boolean, a list of strings, or a map of strings. */
function isWireValue(value: unknown): value is FieldValue {
  if (isText(value) || typeof value === "boolean" || (typeof value === "number" && Number.isFinite(value))) {
    return true;
  }
  return Array.isArray(value) ? value.every(isText) : isObject(value) && Object.values(value).every(isText);
}

/** The values the engine takes; a form's checks refuse any other before Download. */
const wireValues = (values: Readonly<Record<string, unknown>>): PluginValues => Object.fromEntries(Object.entries(values).filter((entry): entry is [string, FieldValue] => isWireValue(entry[1])));

/** Each section that sends something, by extension. */
export function valuesByExtension(sent: readonly SentSection[]): ExtensionValues {
  return Object.fromEntries(sent.map((each) => [each.section.extension, wireValues(each.values)] as const).filter(([, values]) => Object.keys(values).length > 0));
}

/** What a row's `job.add` entry carries: its own sections' values, and the facts it was planned with whether or not any section sends a value, so the add judges the rules on what the plan was asked. */
export function entryPluginFields(sent: readonly SentSection[], planned: Pick<AddEntryPluginFields, "mime" | "suggestedName" | "size">): AddEntryPluginFields {
  const answers = valuesByExtension(sent.filter((each) => each.section.kind === "answers"));
  const stepOptions = valuesByExtension(sent.filter((each) => each.section.kind === "steps"));
  return { ...(Object.keys(answers).length === 0 ? {} : { answers }), ...(Object.keys(stepOptions).length === 0 ? {} : { stepOptions }), ...planned };
}

/** A `job.add` input with its row's plugin fields; one that carries none is as it was. */
export function withPluginFields(input: AddInput, fields: AddEntryPluginFields): AddInput {
  if (Object.keys(fields).length === 0) {
    return input;
  }
  return typeof input === "string" ? { input, ...fields } : { ...input, ...fields };
}
