// Asking the engine which plugin steps the rules would give each row's job
// (`job.planSteps`, PLUGINS §7.5 "The add dialog"): once the rows, their
// names, categories, and the queue hold still, about the rows whose question
// changed, in calls of at most 500 rows, one after another. An answer to an
// earlier question is dropped.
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

/** A row's planned steps and the question they answer, by which the row is asked again only once its question changes. */
interface Planned {
  question: string;
  steps: readonly PlannedStep[];
}

const questionOf = (row: PlanInput, queue: string | undefined) => JSON.stringify([row, queue ?? null]);

/** The rows' plans after an answer: each asked row's new steps, its earlier ones kept when the same, so what was drawn from them stays; rows no longer listed go. */
function settled(before: ReadonlyMap<string, Planned>, asked: readonly (Planned & { input: string })[], listed: ReadonlySet<string>): Map<string, Planned> {
  const after = new Map([...before].filter(([input]) => listed.has(input)));
  for (const { input, question, steps } of asked) {
    const kept = before.get(input)?.steps ?? NO_STEPS;
    after.set(input, { question, steps: JSON.stringify(kept) === JSON.stringify(steps) ? kept : steps });
  }
  return after;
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

/** The rows whose question changed since their plan was answered. */
const changedOf = (rows: readonly PlanInput[], before: ReadonlyMap<string, Planned>, queue: string | undefined) => rows.filter((row) => before.get(row.input)?.question !== questionOf(row, queue));

/** The plans one question's answers make, none once a newer question is asked. */
async function answered(gateway: PlanDeps["gateway"], params: PlanStepsParams, isCurrent: () => boolean) {
  const rows = await inPages(gateway, params, isCurrent);
  return rows?.map((steps, index) => {
    const row = params.inputs[index] as PlanInput;
    return { input: row.input, question: questionOf(row, params.options?.queue), steps };
  });
}

/** Runs `run` a pause after the rows, the queue, or an ask last changed, while planning is wanted; a newer change cancels it. */
function afterChanges(deps: PlanDeps, asks: () => number, run: (isCurrent: () => boolean) => void) {
  let latest = 0;
  let cancel: (() => void) | undefined;
  createEffect(() => {
    deps.entries();
    deps.queue();
    asks();
    cancel?.();
    latest += 1;
    const ticket = latest;
    if (deps.isWanted()) {
      cancel = deps.scheduler.after(PLAN_DELAY_MS, () => untrack(() => run(() => ticket === latest)));
    }
  });
  onCleanup(() => cancel?.());
}

export function createPlan(deps: PlanDeps) {
  const [answers, setAnswers] = createSignal<ReadonlyMap<string, Planned>>(new Map());
  const [asks, setAsks] = createSignal(0);
  const [version, setVersion] = createSignal(0);
  let isForced = false;
  const settle = async (isCurrent: () => boolean) => {
    const queue = deps.queue();
    const rows = toAdd(deps.entries()).map(planInput);
    const changed = isForced ? rows : changedOf(rows, answers(), queue);
    isForced = false;
    const params: PlanStepsParams = { inputs: changed, ...(queue === undefined ? {} : { options: { queue } }) };
    const asked = changed.length === 0 ? undefined : await answered(deps.gateway, params, isCurrent);
    if (asked !== undefined) {
      setAnswers((before) => settled(before, asked, new Set(rows.map((row) => row.input))));
      setVersion((count) => count + 1);
    }
  };
  afterChanges(deps, asks, (isCurrent) => void settle(isCurrent).catch(() => isCurrent() && setAnswers(new Map())));
  return {
    /** The row's planned plugin steps; none until an answer names them. */
    stepsOf: (input: string): readonly PlannedStep[] => answers().get(input)?.steps ?? NO_STEPS,
    /** Asks again about every row a pause later, as after a refusal that says the plan is out of date. */
    replan: () => {
      isForced = true;
      setAsks((count) => count + 1);
    },
    /** A new value at each answer. */
    version,
  };
}
