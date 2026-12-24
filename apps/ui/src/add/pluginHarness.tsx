// The add dialog with plugins, for its DOM tests (PLUGINS §7.5 "The add
// dialog"). The gated gateway decides when the list, each description, each
// plan, and each option source answer; the manual scheduler moves the plan's
// and the sources' pauses and Download's wait; the probe is the fake
// engine's, and which resolver it names comes from the test.

import { render, screen, within } from "@solidjs/testing-library";

import type { JobView, ProbeResult } from "../engine/rpc.gen";
import { PluginsProvider } from "../plugins/context";
import type { PlannedStep, PlanStepsParams, PluginView, ProbePluginFields } from "../plugins/wire";
import { fakeApi, type Intercept } from "../request/fakeApi";
import { type GatedCall, GatedPlugins } from "../testing/gatedPlugins";
import { ManualScheduler } from "../testing/manualScheduler";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";
import type { Limits } from "./submit";
import { PLAN_DELAY_MS } from "./plan";
import { paramsRefusal } from "../testing/schemaCheck";

export const RELEASE = "https://github.com/acme/tool/releases/tag/v2.iso";
export const OTHER = "https://media.example/clips/talk.mkv";
export const PLAIN = "https://files.example/plain.zip";

export const view = (id: string, name: string, status: PluginView["status"] = "enabled"): PluginView => ({ id, name, version: "1", description: "", status, isSideloaded: false, hasUi: true, capabilities: [] });

export const RELEASES_DOC = {
  version: 1,
  addDialog: [
    {
      extension: "releases",
      fields: [
        { id: "quality", type: "select", label: "Quality", options: ["1080p", "720p"], default: "720p" },
        { id: "asset", type: "select", label: "Asset", optionsFrom: "assets" },
        { id: "count", type: "number", label: "Copies", min: 1, max: 3 },
        { id: "disc", type: "bool", label: "Disc image only", visibleWhen: "job.ext == 'iso'" },
      ],
    },
  ],
  stepOptions: [
    { extension: "pack", fields: [{ id: "level", type: "number", label: "Level", min: 0, max: 9, default: 5 }] },
    { extension: "tag", fields: [{ id: "label", type: "string", label: "Label", required: true }] },
  ],
};

export const MEDIA_DOC = { version: 1, addDialog: [{ extension: "clips", fields: [{ id: "subtitles", type: "string", label: "Subtitles", default: "en" }] }] };

/** Which resolver the probe names, by the name it found. */
export const RESOLVERS: Readonly<Record<string, ProbePluginFields>> = {
  "v2.iso": { plugin: { id: "dev.gh", extension: "releases" } },
  "v2.zip": { plugin: { id: "dev.gh", extension: "releases" } },
  "talk.mkv": { plugin: { id: "dev.media", extension: "clips" } },
};

export const PACK: PlannedStep = { pluginId: "dev.gh", extension: "pack", scope: "batch" };
export const TAG: PlannedStep = { pluginId: "dev.gh", extension: "tag", scope: "job" };

export interface Opened {
  gated: GatedPlugins;
  scheduler: ManualScheduler;
  calls: [string, unknown][];
  added: JobView[][];
}

export interface OpenOptions {
  intercept?: Intercept;
  /** Links that are jobs already when the dialog opens. */
  existing?: string[];
  /** Descriptions to leave unanswered, by plugin id. */
  held?: readonly string[];
  limits?: Limits;
}

export async function open(initial: string, plugins: PluginView[], docs: Record<string, unknown>, options: OpenOptions = {}): Promise<Opened> {
  const gated = new GatedPlugins();
  gated.probed = (probe: ProbeResult) => RESOLVERS[probe.suggestedName ?? ""] ?? {};
  const scheduler = new ManualScheduler();
  const { api, calls, transport } = await fakeApi("all", options.intercept);
  const added: JobView[][] = [];
  await transport.call("job.add", { inputs: options.existing ?? [] });
  render(() => (
    <PluginsProvider gateway={gated.gateway} scheduler={scheduler}>
      <AddDialog api={api} transport={transport} initial={initial} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={({ jobs }) => added.push(jobs)} chooseFolder={async () => null} limits={options.limits} />
    </PluginsProvider>
  ));
  gated.take("list").answer({ plugins, canSideload: false });
  await settleReads();
  await describeAll(gated, docs, options.held ?? []);
  return { gated, scheduler, calls, added };
}

/** Answers each description asked for, but those held. */
export async function describeAll(gated: GatedPlugins, docs: Record<string, unknown>, held: readonly string[] = []) {
  for (const call of gated.waiting("ui").filter((each) => !held.includes(each.params[0] as string))) {
    gated.take("ui");
    const id = call.params[0] as string;
    call.answer({ id, document: docs[id] });
    gated.take("getSettings").answer({ values: {} });
  }
  await settleReads();
}

/** Lets the plan's pause pass and answers the question it asks, by link; the question is returned. */
export async function plan(opened: Opened, steps: (input: string) => PlannedStep[] = () => []): Promise<PlanStepsParams> {
  opened.scheduler.advance(PLAN_DELAY_MS);
  const call: GatedCall = opened.gated.take("planSteps");
  const params = call.params[0] as PlanStepsParams;
  call.answer({ rows: params.inputs.map((row) => ({ steps: steps(row.input) })) });
  await settleReads();
  return params;
}

const FACTS: ReadonlySet<string> = new Set(["suggestedName", "mime", "size"]);

/** The probed facts a row's plan was asked with, which its add entry carries too. */
export function plannedWith(asked: PlanStepsParams, input: string): Record<string, unknown> {
  const row = asked.inputs.find((each) => each.input === input) ?? { input };
  return Object.fromEntries(Object.entries(row).filter(([key]) => FACTS.has(key)));
}

export const download = () => screen.getByRole("button", { name: "Download" }) as HTMLButtonElement;
/** Each `job.add` sent, each checked against the engine's own schema first, so a field the engine does not take fails the test. */
export const sent = (calls: [string, unknown][]) =>
  calls
    .filter(([method]) => method === "job.add")
    .map(([, params]) => {
      const refused = paramsRefusal("job.add", params);
      if (refused !== undefined) {
        throw new Error(`job.add would be refused at ${refused}`);
      }
      return params as { inputs: unknown[]; options: Record<string, unknown>; onDuplicate: string };
    });
/** The first section of that name: a row's resolver comes before its steps, which a plugin may also run under the same name. */
export const section = (name: string) => screen.getAllByRole("region", { name })[0] as HTMLElement;
export const sectionCount = () => screen.queryAllByRole("region").length;

export async function choose(user: ReturnType<typeof person>, region: HTMLElement, label: string, choice: string) {
  await user.click(within(region).getByLabelText(label));
  await user.click(screen.getByRole("option", { name: choice }));
  await settleReads();
}
