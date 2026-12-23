// A scheduler whose time moves only when a test says so.

import type { Scheduler } from "../engine/scheduler";

interface Task {
  at: number;
  order: number;
  run: () => void;
}

export class ManualScheduler implements Scheduler {
  private now = 0;
  private count = 0;
  private tasks: Task[] = [];
  private runs = 0;

  after(ms: number, run: () => void): () => void {
    const task = { at: this.now + ms, order: this.count++, run };
    this.tasks.push(task);
    return () => void (this.tasks = this.tasks.filter((each) => each !== task));
  }

  /** How many tasks wait to run. */
  get pending(): number {
    return this.tasks.length;
  }

  /** How many tasks have run. */
  get ran(): number {
    return this.runs;
  }

  /** Moves time on by `ms`, running each task that falls due, earliest first. */
  advance(ms: number): void {
    const until = this.now + ms;
    for (let next = this.due(until); next !== undefined; next = this.due(until)) {
      this.tasks = this.tasks.filter((each) => each !== next);
      this.now = next.at;
      this.runs += 1;
      next.run();
    }
    this.now = until;
  }

  /** Moves time on to the earliest task and runs it, with any due with it; returns whether one was waiting. */
  runNext(): boolean {
    const next = this.due(Number.POSITIVE_INFINITY);
    if (next !== undefined) {
      this.advance(next.at - this.now);
    }
    return next !== undefined;
  }

  private due(until: number): Task | undefined {
    const due = this.tasks.filter((task) => task.at <= until);
    return due.sort((left, right) => left.at - right.at || left.order - right.order)[0];
  }
}
