// What the fake engine says of plugins in the add dialog (PLUGINS §7.5 "The
// add dialog"): which plugin's resolver takes a link and which plugin steps
// its job would run, by words in the link, and its check of the values a
// `job.add` entry sends, which runs the client's shared rules as the engine
// will.

import type { ErrorData, JobAddParams } from "../engine/rpc.gen";
import { refusedValue, stepName } from "../plugins/addFields";
import { checkDescription } from "../plugins/decode";
import type { Field } from "../plugins/schema";
import type { ProbePluginFields, ProbeStep } from "../plugins/wire";
import { BROKEN, BROKEN_DOC, GITHUB, GITHUB_DOC, GITHUB_UPDATED_DOC, HOSTILE, hostileDoc, MEDIA, NTFY, NTFY_DOC } from "./pluginDocs";
import { refused } from "./refusals";

const RELEASE_STEPS: ProbeStep[] = [
  { pluginId: GITHUB, extension: "verify-assets", scope: "job" },
  { pluginId: NTFY, extension: "summary", scope: "batch" },
];

/** Malformed and repeated steps, which the client leaves out. */
const HOSTILE_STEPS: unknown[] = [{ pluginId: 'x"]["y', extension: "main", scope: "job" }, { pluginId: HOSTILE, extension: "main", scope: "forever" }, ...Array.from({ length: 30 }, () => ({ pluginId: NTFY, extension: "summary", scope: "batch" }))];

/** By the first word found in the link. */
const BY_WORD: readonly (readonly [string, Record<string, unknown>])[] = [
  ["/releases/", { plugin: { id: GITHUB, extension: "releases" }, steps: RELEASE_STEPS }],
  ["mediainfo", { plugin: { id: MEDIA, extension: "streams" } }],
  ["refused-panel", { plugin: { id: BROKEN, extension: "main" } }],
  ["hostile", { plugin: { id: HOSTILE, extension: "main" }, steps: HOSTILE_STEPS }],
];

/** What `job.probe` adds for a link a preview plugin takes. */
export function probePlugins(input: string): Record<string, unknown> {
  return BY_WORD.find(([word]) => input.includes(word))?.[1] ?? {};
}

/** Each plugin's description as the engine holds it when the add is made; a link with `release-updated` in it meets GitHub Releases updated since the dialog read it. */
function documentOf(pluginId: string, input: string): unknown {
  const documents: Record<string, () => unknown> = { [GITHUB]: () => (input.includes("release-updated") ? GITHUB_UPDATED_DOC : GITHUB_DOC), [NTFY]: () => NTFY_DOC, [HOSTILE]: hostileDoc, [BROKEN]: () => BROKEN_DOC };
  return Object.hasOwn(documents, pluginId) ? documents[pluginId]?.() : undefined;
}

function fieldsOf(pluginId: string, input: string, list: "addDialog" | "stepOptions", extension: string): readonly Field[] | undefined {
  const checked = checkDescription(documentOf(pluginId, input));
  return checked.isValid ? checked.value[list].find((each) => each.extension === extension)?.fields : undefined;
}

const refuse = (field: "answers" | "stepOptions", path: string, message: string) => refused({ kind: "invalid_input", field, path } as unknown as ErrorData, message);

function checkSet(fields: readonly Field[] | undefined, values: Record<string, unknown>, path: string, field: "answers" | "stepOptions"): void {
  if (fields === undefined) {
    throw refuse(field, path, "no running plugin takes these values for this link");
  }
  const found = refusedValue(fields, values);
  if (found !== undefined) {
    const label = fields.find((each) => each.id === found.fieldId)?.label ?? found.fieldId;
    throw refuse(field, `${path}["${found.fieldId}"]`, `${label}: the plugin no longer takes this value.`);
  }
}

type Entry = { input: string; answers?: Record<string, Record<string, unknown>>; stepOptions?: Record<string, Record<string, unknown>> };

function checkEntry(entry: Entry, index: number, batch: Map<string, string>): void {
  const probed = probePlugins(entry.input) as ProbePluginFields;
  for (const [pluginId, values] of Object.entries(entry.answers ?? {})) {
    const path = `inputs[${index}].answers["${pluginId}"]`;
    const isItsResolver = probed.plugin?.id === pluginId;
    checkSet(isItsResolver ? fieldsOf(pluginId, entry.input, "addDialog", probed.plugin?.extension ?? "") : undefined, values, path, "answers");
  }
  for (const [step, values] of Object.entries(entry.stepOptions ?? {})) {
    const path = `inputs[${index}].stepOptions["${step}"]`;
    const planned = probed.steps?.find((each) => stepName(each.pluginId, each.extension) === step);
    checkSet(planned === undefined ? undefined : fieldsOf(planned.pluginId, entry.input, "stepOptions", planned.extension), values, path, "stepOptions");
    const shared = batch.get(step);
    if (planned?.scope === "batch" && shared !== undefined && shared !== JSON.stringify(values)) {
      throw refuse("stepOptions", path, "a batch step takes one set of values for every download of the add");
    }
    batch.set(step, JSON.stringify(values));
  }
}

/** Refuses the first entry's plugin values the engine would refuse, as `invalid_input` at their path. */
export function checkPluginValues(params: JobAddParams): void {
  const batch = new Map<string, string>();
  params.inputs.forEach((input, index) => typeof input === "object" && checkEntry(input as Entry, index, batch));
}
