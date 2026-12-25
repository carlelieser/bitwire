import type { ErrorData, JobAddParams } from "../engine/rpc.gen";
import { addPlace } from "../plugins/addPath";
import { type AddWorld, refusedAdd, type RunningPlugin } from "../plugins/addChecks";
import { checkDescription } from "../plugins/decode";
import { extensionKey, extensionOfKey } from "../plugins/pluginId";
import type { PlannedStep, PlanInput, PlanStepsParams } from "../plugins/wire";
import { BROKEN, BROKEN_DOC, GITHUB, GITHUB_DOC, GITHUB_UPDATED_DOC, HOSTILE, hostileDoc, MEDIA, NTFY, NTFY_DOC } from "./pluginDocs";
import { judge, type Rule } from "./fakeRules";
import { refused } from "./refusals";

const BY_WORD: readonly (readonly [string, { id: string; extension: string }])[] = [
  ["/releases/", { id: GITHUB, extension: "releases" }],
  ["mediainfo", { id: MEDIA, extension: "streams" }],
  ["refused-panel", { id: BROKEN, extension: "main" }],
  ["hostile", { id: HOSTILE, extension: "main" }],
];

/** Media Info is on here but off in the plugin list the preview read earlier, so the add dialog reports it "turned off". */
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

export function probePlugins(input: string): Record<string, unknown> {
  const plugin = resolverOf(input);
  return plugin === undefined || !Object.hasOwn(MANIFESTS, plugin.id) ? {} : { plugin };
}

const PREVIEW_RULES: readonly Rule[] = [
  { name: "Release documents", match: { path: "/releases/", category: "documents" }, post: [`plugin:${NTFY}/summary`] },
  { name: "Releases", match: { path: "/releases/" }, post: [`plugin:${GITHUB}/verify-assets`, `plugin:${NTFY}/summary`] },
];

function plannedStep(key: string): PlannedStep[] {
  const ref = extensionOfKey(key);
  const step = ref === undefined ? undefined : MANIFESTS[ref.pluginId]?.find((each) => each.kind === "postProcessor" && each.name === ref.extension);
  return ref === undefined || step?.kind !== "postProcessor" ? [] : [{ pluginId: ref.pluginId, extension: ref.extension, scope: step.scope }];
}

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

/** A link with `release-updated` in it meets GitHub Releases updated since the dialog read it. */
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

export function checkPluginValues(params: JobAddParams, defaultQueue: string): void {
  const found = refusedAdd(params as Parameters<typeof refusedAdd>[0], worldOf(params, defaultQueue));
  if (found === undefined) {
    return;
  }
  const isValue = addPlace(found.path)?.fieldId !== undefined;
  const message = isValue ? "The plugin no longer takes this value." : "These options are no longer taken for this download.";
  throw refused({ kind: "invalid_input", field: found.field, path: found.path } as unknown as ErrorData, message);
}
