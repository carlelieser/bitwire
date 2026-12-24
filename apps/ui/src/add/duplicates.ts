// Asking the engine which of the dialog's links are already jobs
// (`job.checkDuplicates`, FEATURES §5 "Add dialog"). The answer is advice that
// arrives after the row shows its probe state: it never holds Download, and one
// that no longer fits the row's link is dropped. A refused check is asked again
// at once when the rows change or the engine returns, and otherwise after
// 1 s, doubling up to 30 s; an engine that is away is not retried on a timer.

import { createSignal, onCleanup, untrack } from "solid-js";

import { LinkError } from "../engine/errors";
import type { DuplicateRow, EngineApi } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { EngineTransport } from "../engine/transport";
import { askChunk, chunked } from "./duplicateAsk";
import { createBackoff } from "./duplicateBackoff";
import { isLinkTooLong } from "./model";
import type { RowStore } from "./rows";

export interface DuplicateCheckDeps {
  api: EngineApi;
  rows: RowStore;
  scheduler: Scheduler;
  /** Tells of the engine's return, which asks at once. */
  transport?: Pick<EngineTransport, "listen"> | undefined;
}

/** What one ask was for, to settle it when its answers are in or it failed. */
interface Ask {
  inputs: readonly string[];
  ticket: number;
  answered: Set<string>;
}

/** Whether the call never reached the engine, or its connection closed: nothing refused it. */
function isAway(error: unknown): boolean {
  return error instanceof LinkError && (error.failure.kind === "notConnected" || error.failure.kind === "closed");
}

/**
 * Asks about each link once, when its row appears; a link asked about is not
 * asked again while its row stays, and one whose question failed is asked
 * again by the next retry, change of the rows, or return of the engine.
 */
class DuplicateCheck {
  private readonly tickets = new Map<string, number>();
  private readonly ownIds = new Set<string>();
  private readonly backoff: ReturnType<typeof createBackoff>;
  private readonly refused = createSignal(false);
  private latest = 0;
  private isPaused = false;

  constructor(private readonly deps: DuplicateCheckDeps) {
    this.backoff = createBackoff(deps.scheduler, () => this.askFresh());
  }

  readonly isRefused = (): boolean => this.refused[0]();

  /** Call after the rows change: links that left are forgotten, new ones asked about. */
  rowsChanged(): void {
    const present = new Set(untrack(this.deps.rows.order));
    [...this.tickets.keys()].filter((input) => !present.has(input)).forEach((input) => this.tickets.delete(input));
    this.askNow();
  }

  /** The add is being sent: no retry is made while it is. */
  pause(): void {
    this.isPaused = true;
    this.backoff.stop();
  }

  /** The add did not go through: the check goes on. */
  resume(): void {
    this.isPaused = false;
    this.askNow();
  }

  /** The jobs the dialog's own add made are never a row's duplicate. */
  own(ids: readonly string[]): void {
    ids.forEach((id) => this.ownIds.add(id));
  }

  /** Asks at once, from the first wait: the rows or the engine changed. */
  askNow(): void {
    this.backoff.reset();
    if (!this.isPaused) {
      this.askFresh();
    }
  }

  dispose(): void {
    this.backoff.stop();
    this.tickets.clear();
  }

  private askFresh(): void {
    const fresh = untrack(this.deps.rows.order).filter((input) => !this.tickets.has(input) && !isLinkTooLong(input));
    if (fresh.length > 0) {
      void this.ask(fresh);
    }
  }

  private async ask(inputs: readonly string[]): Promise<void> {
    this.latest += 1;
    const asked: Ask = { inputs, ticket: this.latest, answered: new Set() };
    inputs.forEach((input) => this.tickets.set(input, asked.ticket));
    try {
      for (const chunk of chunked(inputs)) {
        const result = await askChunk(this.deps.api, chunk);
        result.answered.forEach(([input, answer]) => (asked.answered.add(input), this.show(input, asked.ticket, answer)));
        result.left.forEach((input) => asked.answered.add(input));
      }
      this.answeredAll(asked);
    } catch (error: unknown) {
      this.failed(error, asked);
    }
  }

  private show(input: string, ticket: number, answer: DuplicateRow): void {
    if (answer.kind !== "existing" || this.ownIds.has(answer.job) || this.tickets.get(input) !== ticket) {
      return;
    }
    const of = { id: answer.job, state: answer.state };
    this.deps.rows.update(input, (entry) => ({ ...entry, duplicate: { of, choice: "skip" } }));
  }

  /** Only the newest ask says whether the check works. */
  private answeredAll(asked: Ask): void {
    if (asked.ticket === this.latest) {
      this.refused[1](false);
      this.backoff.reset();
    }
  }

  /** What the ask got no answer for is open again; a refusal shows the alert and retries on the backoff, an engine away waits for its return. */
  private failed(error: unknown, asked: Ask): void {
    asked.inputs.filter((input) => !asked.answered.has(input) && this.tickets.get(input) === asked.ticket).forEach((input) => this.tickets.delete(input));
    if (asked.ticket !== this.latest) {
      this.askFresh();
      return;
    }
    const isRefused = !isAway(error);
    this.refused[1](isRefused);
    if (isRefused && !this.isPaused) {
      this.backoff.later();
    }
  }
}

export function createDuplicateCheck(deps: DuplicateCheckDeps) {
  const check = new DuplicateCheck(deps);
  const unlisten = deps.transport?.listen((notification) => notification.method === "events.resync" && check.askNow());
  onCleanup(() => {
    unlisten?.();
    check.dispose();
  });
  return check;
}

export type { DuplicateCheck };
