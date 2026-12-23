// What one probe answer costs the add dialog's plugin side among many rows
// (PLUGINS §7.5 "The add dialog"): the rows it reads, the rows whose blocker
// the dialog's sums ask again, the probes it works out, and the shared
// sections it makes, counted with a fake gateway; with no plugins, nothing.

import { createComputed, createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import type { ProbeResult } from "../engine/rpc.gen";
import type { Plugins } from "../plugins/context";
import type { ContributionsState, PluginEntry } from "../plugins/contributions";
import { checkDescription } from "../plugins/decode";
import type { PlannedStep, PlanStepsParams } from "../plugins/wire";
import { flush } from "../testing/gatedPlugins";
import { ManualScheduler } from "../testing/manualScheduler";
import { checking, probed } from "./model";
import { PLAN_DELAY_MS } from "./plan";
import { createAddPlugins } from "./pluginForms";
import { createRowStore, type RowReader } from "./rows";
import { createTally } from "./tally";

/** Rows under the plan's page size, and past two pages of it, so a page held back or sent twice shows. */
const SIZES = [200, 1_200];
const link = (index: number) => `https://github.com/a/b/releases/${index}.iso`;

const DOC = {
  version: 1,
  addDialog: [{ extension: "releases", fields: [{ id: "count", type: "number", label: "Copies", min: 1, max: 3 }] }],
  stepOptions: [
    { extension: "pack", fields: [{ id: "level", type: "number", label: "Level", min: 0, max: 9, default: 5 }] },
    { extension: "tag", fields: [{ id: "label", type: "string", label: "Label" }] },
  ],
};
const STEPS: PlannedStep[] = [
  { pluginId: "dev.gh", extension: "pack", scope: "batch" },
  { pluginId: "dev.gh", extension: "tag", scope: "job" },
];

function gh(): PluginEntry {
  const checked = checkDescription(DOC);
  if (!checked.isValid) {
    throw new Error(`test description is not valid: ${checked.problem}`);
  }
  return { plugin: { id: "dev.gh", name: "GitHub Releases", version: "1", description: "", status: "enabled", isSideloaded: false, hasUi: true, capabilities: [] }, description: checked.value };
}

const answered = (input: string) => probed(checking(input), { kind: "ready", probe: { suggestedName: input.split("/").pop() } as ProbeResult });

/** `count` rows, all answered but one, under the plugins `list` gives, and what the plugin side does from then on. */
function open(list: readonly PluginEntry[], count: number) {
  const answeredInput = link(count / 2);
  const counts = { reads: [] as string[], blockers: [] as string[], probes: 0, shared: 0, planned: [] as string[] };
  const scheduler = new ManualScheduler();
  const gateway = {
    isAvailable: true,
    probeFields: () => (counts.probes++, { plugin: { id: "dev.gh", extension: "releases" } }),
    planSteps: async (params: PlanStepsParams) => (counts.planned.push(...params.inputs.map((row) => row.input)), { rows: params.inputs.map(() => ({ steps: STEPS })) }),
  };
  const plugins = { gateway, scheduler, view: () => ({ kind: "loaded" }) as ContributionsState, entries: () => list } as unknown as Plugins;
  const store = createRoot(() => {
    const rows = createRowStore();
    rows.replace(Array.from({ length: count }, (_, index) => link(index)), (input) => (input === answeredInput ? checking(input) : answered(input)));
    const counted: RowReader = { order: rows.order, row: (input) => (counts.reads.push(input), rows.row(input)) };
    const added = createAddPlugins({ plugins, rows: counted, queue: () => undefined, shown: () => undefined, reprobe: () => undefined });
    createTally(rows, (entry) => (counts.blockers.push(entry.input), { blocked: added.blocker(entry) === undefined ? 0 : 1 }));
    createComputed(() => (added.shared(), counts.shared++));
    return rows;
  });
  /** Lets the plan's pause pass and its answers come. */
  const settle = async () => {
    scheduler.advance(PLAN_DELAY_MS);
    for (let page = 0; page < count / 500 + 1; page++) {
      await flush();
    }
  };
  const reset = () => {
    counts.reads.length = 0;
    counts.blockers.length = 0;
    counts.planned.length = 0;
    counts.probes = 0;
    counts.shared = 0;
  };
  return { store, counts, settle, reset, answeredInput };
}

describe("one probe answer among many rows on the add dialog's plugin side", () => {
  it.each(SIZES)("works on the answered row alone among %i rows, and makes the shared sections again at most once", async (count) => {
    const { store, counts, settle, reset, answeredInput } = open([gh()], count);
    await settle();
    expect(counts.planned).toHaveLength(count);
    reset();

    store.update(answeredInput, () => answered(answeredInput));
    await settle();

    expect(counts.probes).toBe(1);
    expect(counts.planned).toEqual([answeredInput]);
    expect(counts.reads.filter((input) => input !== answeredInput)).toEqual([]);
    expect(counts.blockers.filter((input) => input !== answeredInput)).toEqual([]);
    expect(counts.shared).toBeLessThanOrEqual(1);
  });

  it("does no work at all while the engine has no plugins", async () => {
    const { store, counts, settle, reset, answeredInput } = open([], SIZES[0] as number);
    await settle();
    reset();

    store.update(answeredInput, () => answered(answeredInput));
    await settle();

    expect(counts.probes).toBe(0);
    expect(counts.planned).toEqual([]);
    expect(counts.reads).toEqual([]);
    expect(counts.shared).toBe(0);
  });
});
