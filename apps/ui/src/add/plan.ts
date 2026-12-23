// Asking the engine which plugin steps the rules would give each row's job
// (`job.planSteps`, PLUGINS §7.5 "The add dialog"): again once the rows,
// their names, categories, and the queue hold still, in questions of at most
// 500 rows, one after another. An answer to an earlier question is dropped.
// A plan that can't be read leaves the rows without step sections, as a name
// preview that can't be read leaves them without a line.

import { createEffect, createSignal, onCleanup, untrack } from "solid-js";

import type { Scheduler } from "../engine/scheduler";
import { MAX_PLAN_ROWS, plannedRows } from "../plugins/addPlan";
import type { PluginGateway } from "../plugins/gateway";
import type { PlanInput, PlannedStep, PlanStepsParams } from "../plugins/wire";
import { type Entry, toAdd } from "./model";
import { probeOf } from "./pluginRows";

/** Changes settle this long before the dialog asks again, as for the name preview. */
export const PLAN_DELAY_MS = 300;

const NO_STEPS: readonly PlannedStep[] = [];

/** What the row's probe found, as the plan is asked with it and the add entry carries it. */
export function plannedFacts(entry: Entry): Pick<PlanInput, "suggestedName" | "mime" | "size"> {
  const probe = probeOf(entry);
  return {
    ...(probe?.suggestedName === undefined ? {} : { suggestedName: probe.suggestedName }),
    ...(probe?.mime === undefined ? {} : { mime: probe.mime }),
    ...(probe?.size === undefined ? {} : { size: probe.size }),
  };
}

/** The row as `job.planSteps` takes it: as `job.add` will be sent it, with what its probe found. */
export function planInput(entry: Entry): PlanInput {
  const name = (entry.name ?? "").trim();
  return {
    input: entry.input,
    ...(name === "" ? {} : { name }),
    ...plannedFacts(entry),
    ...(entry.category === undefined ? {} : { category: entry.category }),
  };
}

export interface PlanDeps {
  gateway: Pick<PluginGateway, "planSteps">;
  scheduler: Scheduler;
  entries: () => readonly Entry[];
  queue: () => string | undefined;
  /** Whether to plan at all: without plugins nothing is asked. */
  isWanted: () => boolean;
}

/** Keeps a row's earlier steps when the new answer names the same, so what was drawn from them stays. */
function settled(before: ReadonlyMap<string, readonly PlannedStep[]>, inputs: readonly PlanInput[], rows: PlannedStep[][]): Map<string, readonly PlannedStep[]> {
  return new Map(
    inputs.map((row, index) => {
      const steps = rows[index] ?? NO_STEPS;
      const kept = before.get(row.input) ?? NO_STEPS;
      return [row.input, JSON.stringify(kept) === JSON.stringify(steps) ? kept : steps] as const;
    }),
  );
}

/** Asks in pages of at most 500 rows, one after another; none once a newer question is asked. */
async function inPages(gateway: PlanDeps["gateway"], params: PlanStepsParams, isCurrent: () => boolean): Promise<PlannedStep[][] | undefined> {
  const rows: PlannedStep[][] = [];
  for (let start = 0; start < params.inputs.length; start += MAX_PLAN_ROWS) {
    const inputs = params.inputs.slice(start, start + MAX_PLAN_ROWS);
    const result = await gateway.planSteps({ ...params, inputs });
    if (!isCurrent()) {
      return undefined;
    }
    rows.push(...plannedRows(result, inputs.length));
  }
  return rows;
}

export function createPlan(deps: PlanDeps) {
  const [answers, setAnswers] = createSignal<ReadonlyMap<string, readonly PlannedStep[]>>(new Map());
  const [asks, setAsks] = createSignal(0);
  const [version, setVersion] = createSignal(0);
  let latest = 0;
  let cancel: (() => void) | undefined;
  const ask = async (params: PlanStepsParams, ticket: number) => {
    const rows = await inPages(deps.gateway, params, () => ticket === latest);
    if (rows !== undefined) {
      setAnswers((before) => settled(before, params.inputs, rows));
      setVersion((count) => count + 1);
    }
  };
  const settle = (ticket: number) => {
    const queue = deps.queue();
    const params: PlanStepsParams = { inputs: toAdd(deps.entries()).map(planInput), ...(queue === undefined ? {} : { options: { queue } }) };
    ask(params, ticket).catch(() => ticket === latest && setAnswers(new Map()));
  };
  createEffect(() => {
    deps.entries();
    deps.queue();
    asks();
    cancel?.();
    latest += 1;
    const ticket = latest;
    if (deps.isWanted()) {
      cancel = deps.scheduler.after(PLAN_DELAY_MS, () => untrack(() => settle(ticket)));
    }
  });
  onCleanup(() => cancel?.());
  return {
    /** The row's planned plugin steps; none until an answer names them. */
    stepsOf: (input: string): readonly PlannedStep[] => answers().get(input) ?? NO_STEPS,
    /** Asks again at once a pause later, as after a refusal that says the plan is out of date. */
    replan: () => setAsks((count) => count + 1),
    /** A new value at each answer. */
    version,
  };
}
