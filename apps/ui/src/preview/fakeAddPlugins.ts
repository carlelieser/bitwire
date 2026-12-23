// What the fake engine says of plugins in the add dialog (PLUGINS §7.5 "The
// add dialog"): which running plugin's resolver comes first for a link, by
// words in it; which plugin steps the preview's rules give a row; and its
// check of a `job.add`'s plugin values, which is the client's model of the
// engine's check, word for word, so the preview is no stricter than the
// engine and no looser.

import type { ErrorData, JobAddParams } from "../engine/rpc.gen";
import { addPlace } from "../plugins/addPath";
import { type AddWorld, refusedAdd, type RunningPlugin } from "../plugins/addChecks";
import { checkDescription } from "../plugins/decode";
import { extensionKey, extensionOfKey } from "../plugins/pluginId";
import type { PlannedStep, PlanInput, PlanStepsParams } from "../plugins/wire";
import { BROKEN, BROKEN_DOC, GITHUB, GITHUB_DOC, GITHUB_UPDATED_DOC, HOSTILE, hostileDoc, MEDIA, NTFY, NTFY_DOC } from "./pluginDocs";
import { judge, type Rule } from "./fakeRules";
import { refused } from "./refusals";

/** A link's first resolver, by the first word found in it. */
const BY_WORD: readonly (readonly [string, { id: string; extension: string }])[] = [
  ["/releases/", { id: GITHUB, extension: "releases" }],
  ["mediainfo", { id: MEDIA, extension: "streams" }],
  ["refused-panel", { id: BROKEN, extension: "main" }],
  ["hostile", { id: HOSTILE, extension: "main" }],
];

/**
 * The plugins running in the engine. Media Info was turned on after the
 * preview's list was read, which still shows it off: the stale list the add
 * dialog says "is turned off" for.
 */
const MANIFESTS: Readonly<Record<string, RunningPlugin["extensions"]>> = {
  [GITHUB]: [
    { kind: "resolver", name: "releases" },
    { kind: "postProcessor", name: "verify-assets", scope: "job" },
  ],
  [NTFY]: [{ kind: "postProcessor", name: "summary", scope: "batch" }],
  [MEDIA]: [{ kind: "resolver", name: "streams" }],
  [HOSTILE]: [{ kind: "resolver", name: "main" }],
  [BROKEN]: [{ kind: "resolver", name: "main" }],
};

const resolverOf = (input: string) => BY_WORD.find(([word]) => input.includes(word))?.[1];

/** What `job.probe` adds for a link a running plugin's resolver takes. */
export function probePlugins(input: string): Record<string, unknown> {
  const plugin = resolverOf(input);
  return plugin === undefined || !Object.hasOwn(MANIFESTS, plugin.id) ? {} : { plugin };
}

/** The preview's rules: a release runs GitHub's signature check, but not in Documents, and ntfy's summary once for its batch. */
const PREVIEW_RULES: readonly Rule[] = [
  { name: "Release documents", match: { path: "/releases/", category: "documents" }, post: [`plugin:${NTFY}/summary`] },
  { name: "Releases", match: { path: "/releases/" }, post: [`plugin:${GITHUB}/verify-assets`, `plugin:${NTFY}/summary`] },
];

/** A step key as `job.planSteps` names it, with its manifest's scope; none for a plugin the engine doesn't run. */
function plannedStep(key: string): PlannedStep[] {
  const ref = extensionOfKey(key);
  const step = ref === undefined ? undefined : MANIFESTS[ref.pluginId]?.find((each) => each.kind === "postProcessor" && each.name === ref.extension);
  return ref === undefined || step?.kind !== "postProcessor" ? [] : [{ pluginId: ref.pluginId, extension: ref.extension, scope: step.scope }];
}

/** What `job.planSteps` answers: the steps the preview's rules give each row on the facts `job.add` would judge them on, from the app. */
export function planRows(params: PlanStepsParams, defaultQueue = "q-default") {
  const queue = params.options?.queue ?? defaultQueue;
  const factsOf = (row: PlanInput) => {
    const category = row.category ?? params.options?.category;
    return { ...row, queue, source: "app", ...(category === undefined ? {} : { category }) };
  };
  return { rows: params.inputs.map((row) => ({ steps: judge(PREVIEW_RULES, factsOf(row)).steps.flatMap(plannedStep) })) };
}

const described = (document: unknown) => {
  const checked = checkDescription(document);
  return checked.isValid ? { description: checked.value } : {};
};

/** The engine's plugins when the add is made; a link with `release-updated` in it meets GitHub Releases updated since the dialog read it. */
function worldOf(params: JobAddParams, defaultQueue: string): AddWorld {
  const isUpdated = params.inputs.some((input) => JSON.stringify(input).includes("release-updated"));
  const documents: Record<string, unknown> = { [GITHUB]: isUpdated ? GITHUB_UPDATED_DOC : GITHUB_DOC, [NTFY]: NTFY_DOC, [MEDIA]: { version: 1 }, [HOSTILE]: hostileDoc(), [BROKEN]: BROKEN_DOC };
  const plugins = new Map(Object.entries(MANIFESTS).map(([id, extensions]) => [id, { extensions, ...described(documents[id]) }] as const));
  const firstResolver = (input: string) => {
    const plugin = resolverOf(input);
    return plugin === undefined ? undefined : extensionKey({ pluginId: plugin.id, extension: plugin.extension });
  };
  return { plugins, firstResolver, defaultQueue };
}

/** Refuses the plugin values the engine would, first in its order, as `invalid_input` at their path. */
export function checkPluginValues(params: JobAddParams, defaultQueue: string): void {
  const found = refusedAdd(params as Parameters<typeof refusedAdd>[0], worldOf(params, defaultQueue));
  if (found === undefined) {
    return;
  }
  const isValue = addPlace(found.path)?.fieldId !== undefined;
  const message = isValue ? "The plugin no longer takes this value." : "These options are no longer taken for this download.";
  throw refused({ kind: "invalid_input", field: found.field, path: found.path } as unknown as ErrorData, message);
}
