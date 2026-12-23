// Asking the engine which plugin steps the rules would give each row's job
// (`job.planSteps`, PLUGINS §7.5 "The add dialog"): once the rows, their
// names, categories, and the queue hold still, about the rows whose question
// changed, in calls of at most 500 rows, one after another. An answer to an
// earlier question is dropped. Each row's question is kept as that row
// changes, so a change to one row of 10,000 costs that row's work.
// A plan that can't be read leaves the rows without step sections, as a name
// preview that can't be read leaves them without a line.

import { type Accessor, batch, createComputed, createEffect, createSignal, onCleanup, type Setter, untrack } from "solid-js";

import type { Scheduler } from "../engine/scheduler";
import { MAX_PLAN_ROWS, plannedRows } from "../plugins/addPlan";
import type { PluginGateway } from "../plugins/gateway";
import type { PlanInput, PlannedStep, PlanStepsParams } from "../plugins/wire";
import { type Entry, isToAdd } from "./model";
import { probeOf } from "./pluginRows";
import { forEachRowWhile, type RowReader } from "./rows";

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
  rows: RowReader;
  queue: () => string | undefined;
  /** Whether to plan at all: without plugins nothing is asked, and no row is looked at. */
  isWanted: () => boolean;
}

/** A row's plan as asked: what it was sent as and the question that makes. */
interface Asking {
  row: PlanInput;
  question: string;
}

const questionOf = (row: PlanInput) => JSON.stringify(row);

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

/** Runs `run` a pause after a row's question, the queue, or an ask last changed, while planning is wanted; a newer change cancels it. */
function afterChanges(deps: PlanDeps, changes: () => number, run: (isCurrent: () => boolean) => void) {
  let latest = 0;
  let cancel: (() => void) | undefined;
  createEffect(() => {
    changes();
    deps.queue();
    cancel?.();
    latest += 1;
    const ticket = latest;
    if (deps.isWanted()) {
      cancel = deps.scheduler.after(PLAN_DELAY_MS, () => untrack(() => run(() => ticket === latest)));
    }
  });
  onCleanup(() => cancel?.());
}

/** Each row's plan in a signal of its own, so an answer for one row reaches what reads that row alone. */
function createPlannedCells() {
  type Cell = [Accessor<readonly PlannedStep[]>, Setter<readonly PlannedStep[]>];
  const cells = new Map<string, Cell>();
  const cell = (input: string) => cells.get(input) ?? (cells.set(input, createSignal<readonly PlannedStep[]>(NO_STEPS)).get(input) as Cell);
  /** The row's new steps; its earlier ones kept when the same, so what was drawn from them stays. */
  const answer = (input: string, steps: readonly PlannedStep[]) => cell(input)[1]((before) => (JSON.stringify(before) === JSON.stringify(steps) ? before : steps));
  const drop = (input: string) => {
    cells.get(input)?.[1](NO_STEPS);
    cells.delete(input);
  };
  return { read: (input: string) => cell(input)[0](), answer, drop, clear: () => batch(() => [...cells.keys()].forEach(drop)) };
}

/** The rows' questions, the questions answered, and the rows no answer has met yet, in the order they changed. */
function createQuestionBook() {
  const asking = new Map<string, Asking>();
  const answered = new Map<string, string>();
  const changed = new Set<string>();
  /** Notes the row's question now, none for a row not to be added; whether it is another than before. */
  const note = (input: string, now: Asking | undefined): boolean => {
    const isNew = asking.get(input)?.question !== now?.question;
    now === undefined ? asking.delete(input) : asking.set(input, now);
    if (now === undefined || answered.get(input) === now.question) {
      changed.delete(input);
    } else {
      changed.add(input);
    }
    return isNew;
  };
  /** Notes that `question` was answered for the row: it is asked again only once its question changes. */
  const met = (input: string, question: string) => {
    answered.set(input, question);
    if (asking.get(input)?.question === question) {
      changed.delete(input);
    }
  };
  /** Every row is asked again at the next question. */
  const forgetAnswers = () => {
    answered.clear();
    asking.forEach((_, input) => changed.add(input));
  };
  const forget = (input: string) => {
    answered.delete(input);
    return note(input, undefined);
  };
  return { asking, changed, note, met, forgetAnswers, forget };
}

/** The question book kept as each row changes, while planning is wanted; `changes` moves when a row's question does. */
function createQuestions(deps: PlanDeps, onGone: (input: string) => void) {
  const book = createQuestionBook();
  const [changes, setChanges] = createSignal(0);
  const bump = () => setChanges((count) => count + 1);
  forEachRowWhile(deps.rows, deps.isWanted, (input) => {
    createComputed(() => {
      const entry = deps.rows.row(input);
      const row = entry !== undefined && isToAdd(entry) ? planInput(entry) : undefined;
      const now = row === undefined ? undefined : { row, question: questionOf(row) };
      untrack(() => book.note(input, now) && bump());
    });
    onCleanup(() => {
      if (book.forget(input)) {
        bump();
      }
      onGone(input);
    });
  });
  return { ...book, changes, bump };
}

type Questions = ReturnType<typeof createQuestions>;

/** Asks about the rows whose question no answer has met; what each was asked with, and the answers, none once a newer question is asked. */
async function askChanged(deps: PlanDeps, questions: Questions, isCurrent: () => boolean) {
  const queue = deps.queue();
  const inputs = [...questions.changed].flatMap((input) => questions.asking.get(input) ?? []);
  const params: PlanStepsParams = { inputs: inputs.map((each) => each.row), ...(queue === undefined ? {} : { options: { queue } }) };
  const steps = inputs.length === 0 ? undefined : await inPages(deps.gateway, params, isCurrent);
  return steps === undefined ? undefined : { inputs, steps, queue };
}

export function createPlan(deps: PlanDeps) {
  const cells = createPlannedCells();
  const questions = createQuestions(deps, cells.drop);
  const [version, setVersion] = createSignal(0);
  /** The queue the rows' answers were for: another one asks every row again. */
  let planned: { queue: string | undefined } | undefined;
  const settle = async (isCurrent: () => boolean) => {
    if (planned?.queue !== deps.queue()) {
      questions.forgetAnswers();
    }
    const asked = await askChanged(deps, questions, isCurrent);
    if (asked === undefined) {
      return;
    }
    batch(() => {
      asked.inputs.forEach((each, index) => {
        questions.met(each.row.input, each.question);
        cells.answer(each.row.input, asked.steps[index] ?? NO_STEPS);
      });
      setVersion((count) => count + 1);
    });
    planned = { queue: asked.queue };
  };
  const fail = () => {
    questions.forgetAnswers();
    cells.clear();
  };
  afterChanges(deps, questions.changes, (isCurrent) => void settle(isCurrent).catch(() => isCurrent() && fail()));
  return {
    /** The row's planned plugin steps; none until an answer names them. */
    stepsOf: (input: string): readonly PlannedStep[] => cells.read(input),
    /** Asks again about every row a pause later, as after a refusal that says the plan is out of date. */
    replan: () => {
      questions.forgetAnswers();
      questions.bump();
    },
    /** A new value at each answer. */
    version,
  };
}
