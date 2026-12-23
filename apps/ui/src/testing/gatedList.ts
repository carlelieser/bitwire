// The preview's fake engine behind `job.list` alone, for model tests of the
// job list: every call is recorded, and while the gate is shut each waits
// until the test answers it, so the order answers come in is the test's.

import type { EngineApi, JobListParams, JobView, ListResult } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import type { GateEvent } from "./listReads";
import type { ManualScheduler } from "./manualScheduler";

const NOW = 1_800_000_000;

export class GatedList {
  readonly engine: FakeEngine;
  readonly calls: JobListParams[] = [];
  /** Shut: each call waits for `answer`. */
  isShut = false;
  /** Thrown, in turn, by the next calls instead of answering. */
  readonly failures: unknown[] = [];
  private waiting: Array<() => void> = [];
  /** Calls let through whose answers are not yet taken. */
  private running = 0;
  /** Bumps whenever a call starts or answers, so a drain can tell work still moving from work done. */
  private moves = 0;
  readonly api: EngineApi;
  /** Hears each call as it is made and as it answers or fails, so a model learns what the engine said without asking the window. */
  onCall: (event: GateEvent) => void = () => undefined;

  /** `sizing`: jobs of unknown size whose size becomes known on their first tick downloading. */
  constructor(jobs: readonly JobView[], sizing?: ReadonlyMap<string, number>) {
    this.engine = new FakeEngine({ ...SCENARIOS.empty, jobs: () => ({ jobs: [...jobs], retrying: [], held: [], ...(sizing === undefined ? {} : { sizing }) }) }, NOW);
    this.api = { jobList: (params?: JobListParams) => this.list(params ?? {}) } as unknown as EngineApi;
  }

  /** How many calls wait for an answer. */
  get held(): number {
    return this.waiting.length;
  }

  /** Lets the oldest `count` waiting calls through, oldest first. */
  answer(count = this.waiting.length): void {
    const due = this.waiting.slice(0, count);
    this.waiting = this.waiting.slice(count);
    due.forEach((resolve) => resolve());
  }

  /** Lets only the newest waiting call through. */
  answerLast(): void {
    this.waiting.pop()?.();
  }

  /** Lets the waiting call at `index` through, oldest first, so any call may answer next. */
  answerAt(index: number): void {
    const [resolve] = this.waiting.splice(index, 1);
    resolve?.();
  }

  /** What has moved so far: calls made, answers given, and calls answering now. */
  get activity(): number {
    return this.moves + this.running;
  }

  private async list(params: JobListParams): Promise<ListResult> {
    const serial = this.calls.push(params);
    this.onCall({ kind: "sent", serial, params });
    this.moves += 1;
    if (this.isShut) {
      await new Promise<void>((resolve) => this.waiting.push(resolve));
    }
    this.running += 1;
    try {
      const failure = this.failures.shift();
      if (failure !== undefined) {
        this.onCall({ kind: "failed", serial, params, failure });
        throw failure;
      }
      const result = await this.engine.jobList(params);
      this.onCall({ kind: "answered", serial, params, result });
      return result;
    } finally {
      this.running -= 1;
      this.moves += 1;
    }
  }
}

/** More turns than any test's reads take: past them the list is reading without end. */
const MOST_TURNS = 5_000;
/** More timers than any test's work sets one after another: past them something is tried again without end. */
const MOST_TIMERS = 500;

/** One turn of the event loop: every promise already settled has run its handlers by then. */
const turn = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

/**
 * Runs until nothing moves: every answer the gate lets through is taken,
 * work the scheduler holds for now runs, and what that starts runs too. A
 * call held at the shut gate stays held, and time does not move. Reading
 * without end fails with a message rather than hanging.
 */
export async function drained(list: { readonly activity: number }, scheduler: ManualScheduler): Promise<void> {
  for (let turns = 0, before = -1; before !== list.activity + scheduler.ran; turns += 1) {
    if (turns === MOST_TURNS) {
      throw new Error(`the list was still reading after ${MOST_TURNS} turns of the event loop`);
    }
    before = list.activity + scheduler.ran;
    await turn();
    scheduler.advance(0);
  }
}

/**
 * Runs until idle: as `drained`, then time moves on to each task the
 * scheduler holds (a pause, a retry), and what it starts runs, until none
 * is left. A call held at the shut gate stays held. Work scheduled without
 * end fails with a message rather than hanging.
 */
export async function idle(list: { readonly activity: number }, scheduler: ManualScheduler): Promise<void> {
  await drained(list, scheduler);
  for (let timers = 0; scheduler.runNext(); timers += 1) {
    if (timers === MOST_TIMERS) {
      throw new Error(`the list still had work scheduled after ${MOST_TIMERS} timers ran`);
    }
    await drained(list, scheduler);
  }
}
