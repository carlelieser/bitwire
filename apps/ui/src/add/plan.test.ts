// Asking `job.planSteps` for the add dialog's rows: what a row is sent as,
// the pause before asking, pages of at most 500 rows, and no question
// without plugins.

import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { ProbeResult } from "../engine/rpc.gen";
import type { PlanStepsParams } from "../plugins/wire";
import { ManualScheduler } from "../testing/manualScheduler";
import { flush } from "../testing/gatedPlugins";
import { checking, type Entry, probed } from "./model";
import { createPlan, PLAN_DELAY_MS, planInput } from "./plan";
import { createRowStore } from "./rows";

const LINK = "https://files.example/a.iso";

/** `count` rows, each checking. */
function rowsOf(count: number) {
  const rows = createRowStore();
  rows.replace(Array.from({ length: count }, (_, index) => `https://files.example/${index}`), (input) => checking(input));
  return rows;
}

function setup(count: number, isWanted = true) {
  const asked: PlanStepsParams[] = [];
  const scheduler = new ManualScheduler();
  const gateway = { planSteps: async (params: PlanStepsParams) => (asked.push(params), { rows: params.inputs.map(() => ({ steps: [] })) }) };
  const [queue] = createSignal<string | undefined>("q1");
  createRoot(() => createPlan({ gateway, scheduler, rows: rowsOf(count), queue, isWanted: () => isWanted }));
  return { asked, scheduler };
}

describe("a row as the plan is asked about it", () => {
  it("is its link, typed name, category, and what its probe found", () => {
    const entry: Entry = { ...probed(checking(LINK), { kind: "ready", probe: { suggestedName: "a.iso", mime: "application/x-iso9660-image", size: 7 } as ProbeResult }), name: " disc.iso ", category: "software" };
    expect(planInput(entry)).toEqual({ input: LINK, name: "disc.iso", suggestedName: "a.iso", mime: "application/x-iso9660-image", size: 7, category: "software" });
  });

  it("keeps what its probe found while the engine refuses one of its options, as its sections do", () => {
    const entry: Entry = { ...checking(LINK), status: { kind: "refused", probe: { suggestedName: "a.iso", mime: "application/x-iso9660-image", size: 7 } as ProbeResult } };
    expect(planInput(entry)).toEqual({ input: LINK, suggestedName: "a.iso", mime: "application/x-iso9660-image", size: 7 });
  });
});

describe("the plan's questions", () => {
  it("wait for the pause, then go in pages of at most 500 rows, one after another, with the queue", async () => {
    const { asked, scheduler } = setup(1_200);
    scheduler.advance(PLAN_DELAY_MS - 1);
    await flush();
    expect(asked).toHaveLength(0);
    scheduler.advance(1);
    await flush();
    expect(asked.map((params) => [params.inputs.length, params.options?.queue])).toEqual([
      [500, "q1"],
      [500, "q1"],
      [200, "q1"],
    ]);
  });

  it("ask only about the rows whose question changed: one name edit among 10,000 rows is one call for that row", async () => {
    const scheduler = new ManualScheduler();
    const asked: PlanStepsParams[] = [];
    const gateway = { planSteps: async (params: PlanStepsParams) => (asked.push(params), { rows: params.inputs.map(() => ({ steps: [] })) }) };
    const rows = createRoot(() => rowsOf(10_000));
    createRoot(() => createPlan({ gateway, scheduler, rows, queue: () => "q1", isWanted: () => true }));
    scheduler.advance(PLAN_DELAY_MS);
    for (let page = 0; page < 20; page++) {
      await flush();
    }
    expect(asked).toHaveLength(20);

    rows.update("https://files.example/4321", (entry) => ({ ...entry, name: "renamed.iso" }));
    scheduler.advance(PLAN_DELAY_MS);
    await flush();
    expect(asked.slice(20)).toEqual([{ inputs: [{ input: "https://files.example/4321", name: "renamed.iso" }], options: { queue: "q1" } }]);
  });

  it("are never asked without plugins", async () => {
    const { asked, scheduler } = setup(3, false);
    scheduler.advance(PLAN_DELAY_MS);
    await flush();
    expect(asked).toHaveLength(0);
  });
});
