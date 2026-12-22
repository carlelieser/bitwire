// The preview's fake engine behind `job.list` alone, for model tests of the
// job list: every call is recorded, and while the gate is shut each waits
// until the test answers it, so the order answers come in is the test's.

import type { EngineApi, JobListParams, JobView, ListResult } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";

const NOW = 1_800_000_000;

export class GatedList {
  readonly engine: FakeEngine;
  readonly calls: JobListParams[] = [];
  /** Shut: each call waits for `answer`. */
  isShut = false;
  /** Thrown, in turn, by the next calls instead of answering. */
  readonly failures: unknown[] = [];
  private waiting: Array<() => void> = [];
  readonly api: EngineApi;

  constructor(jobs: readonly JobView[]) {
    this.engine = new FakeEngine({ ...SCENARIOS.empty, jobs: () => ({ jobs: [...jobs], retrying: [], held: [] }) }, NOW);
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

  private async list(params: JobListParams): Promise<ListResult> {
    this.calls.push(params);
    if (this.isShut) {
      await new Promise<void>((resolve) => this.waiting.push(resolve));
    }
    const failure = this.failures.shift();
    if (failure !== undefined) {
      throw failure;
    }
    return this.engine.jobList(params);
  }
}

/** Lets every answer already given be taken, as the event loop would. */
export async function drained(): Promise<void> {
  for (let turn = 0; turn < 20; turn += 1) {
    await Promise.resolve();
  }
}
