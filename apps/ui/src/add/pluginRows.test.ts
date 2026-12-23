// What the add dialog works out of plugins for each row, counted over
// 10,000 rows: once per row's probe answer and plan and per plugin list,
// and nothing at all while the engine has no plugins.

import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { ProbeResult } from "../engine/rpc.gen";
import type { ContributionsState, PluginEntry } from "../plugins/contributions";
import type { PluginGateway } from "../plugins/gateway";
import type { PlannedStep } from "../plugins/wire";
import { type Entry, probed, checking } from "./model";
import { createRowPlugins } from "./pluginRows";

const ROWS = 10_000;
const NO_STEPS: readonly PlannedStep[] = [];

const rows = (): Entry[] => Array.from({ length: ROWS }, (_, index) => probed(checking(`https://files.example/${index}.iso`), { kind: "ready", probe: { suggestedName: `${index}.iso` } as ProbeResult }));

const GH: PluginEntry = { plugin: { id: "dev.gh", name: "GitHub Releases", version: "1", description: "", status: "enabled", isSideloaded: false, hasUi: true, capabilities: [] } } as PluginEntry;

function setup(initial: readonly PluginEntry[]) {
  let probes = 0;
  let reads = 0;
  const [list, setList] = createSignal(initial);
  const gateway = { probeFields: () => (probes++, { plugin: { id: "dev.gh", extension: "releases" } }) } as unknown as PluginGateway;
  const view = () => ({ kind: "loaded" }) as ContributionsState;
  const entries = () => (reads++, list());
  const state = createRoot(() => createRowPlugins({ plugins: { gateway, view, entries }, stepsOf: () => NO_STEPS }));
  return { state, setList, probes: () => probes, reads: () => reads };
}

describe("the add dialog's plugins per row", () => {
  it("does no work for any row while the engine has no plugins", () => {
    const counted = setup([]);
    rows().forEach((entry) => counted.state.of(entry));
    expect(counted.probes()).toBe(0);
  });

  it("works a row out once for its probe answer and the plugin list, and again only for what changed", () => {
    const counted = setup([GH]);
    const all = rows();
    all.forEach((entry) => counted.state.of(entry));
    all.forEach((entry) => counted.state.of(entry));
    expect(counted.probes()).toBe(ROWS);
    expect(counted.reads()).toBe(1);

    const changed = probed(all[0] as Entry, { kind: "ready", probe: { suggestedName: "new.iso" } as ProbeResult });
    [changed, ...all.slice(1)].forEach((entry) => counted.state.of(entry));
    expect(counted.probes()).toBe(ROWS + 1);

    counted.setList([{ ...GH }]);
    all.forEach((entry) => counted.state.of(entry));
    expect(counted.probes()).toBe(2 * ROWS + 1);
    expect(counted.reads()).toBe(2);
  });
});
