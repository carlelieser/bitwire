// Asking the engine which of the dialog's links are already jobs
// (`job.checkDuplicates`, FEATURES §5 "Add dialog"). The answer is advice that
// arrives after the row shows its probe state: it never holds Download, and one
// that no longer fits the row's link is dropped. A refused check is asked again
// at once when the rows change or the engine returns, and otherwise after
// 1 s, doubling up to 30 s; an engine that is away is not retried on a timer.
// An ask out on an older connection than the window's was lost with it: the
// engine's return asks its rows again, and it settles nothing (#373). Rows an
// older connection answered are asked again too, so a job that landed while
// the connection was down is found (#441).

import { createSignal, onCleanup, untrack } from "solid-js";

import { LinkError } from "../engine/errors";
import type { DuplicateRow, EngineApi } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { EngineTransport } from "../engine/transport";
import { askChunk, chunked } from "./duplicateAsk";
import { createBackoff } from "./duplicateBackoff";
import { type Entry, isLinkTooLong, isTorrentInput } from "./model";
import type { RowStore } from "./rows";

/** What the check hears the engine through; a transport that cannot say it went away leaves its alert to the next ask, and one that numbers no connections sends every ask on one. */
export type DuplicateTransport = Pick<EngineTransport, "listen"> & Partial<Pick<EngineTransport, "watch" | "generation">>;

export interface DuplicateCheckDeps {
  api: EngineApi;
  rows: RowStore;
  scheduler: Scheduler;
  /** Tells of the engine's return, which asks at once, and of its going away, which takes the alert away. */
  transport?: DuplicateTransport | undefined;
}

/** What one ask was for: its links, the connection it went out on, and those of them answered. */
interface Ask {
  inputs: readonly string[];
  generation: number;
  answered: Set<string>;
}

/** The row without a duplicate mark; one that has none is left as it is, so nothing that reads it is told. */
function withoutDuplicate(entry: Entry): Entry {
  if (entry.duplicate === undefined) {
    return entry;
  }
  const { duplicate: _duplicate, ...rest } = entry;
  return rest;
}

/** Whether the call never reached the engine, or its connection closed: nothing refused it. */
function isAway(error: unknown): boolean {
  return error instanceof LinkError && (error.failure.kind === "notConnected" || error.failure.kind === "closed");
}

/**
 * Asks about each link once, when its row appears; a link asked about is not
 * asked again while its row and the connection stay. New asks come only from a change of the
 * rows, the engine's return, or the one retry timer, never from the end of
 * another ask; what the asks in flight found is settled once, when the last
 * of them finishes. After the dialog closes nothing is asked or settled, and
 * while the add is sent nothing is asked.
 */
class DuplicateCheck {
  /** Each link and the ask that holds it: one that answered it, or one still out. */
  private readonly tickets = new Map<string, Ask>();
  private readonly flights = new Set<Ask>();
  private readonly ownIds = new Set<string>();
  /** Links the retries gave up on: their alert stays until a change of the rows or the engine's return asks again. */
  private readonly capped = new Set<string>();
  private readonly backoff: ReturnType<typeof createBackoff>;
  private readonly refused = createSignal(false);
  /** Whether an ask since the last outcome was refused: what the last ask in flight settles. */
  private isRefusedSince = false;
  /** The rows as the last change of them left them: an edit that leaves them alone asks for nothing. */
  private rowsSeen: readonly string[] | undefined;
  private isPaused = false;
  private isClosed = false;

  constructor(private readonly deps: DuplicateCheckDeps) {
    this.backoff = createBackoff(deps.scheduler, () => this.askFresh());
  }

  readonly isRefused = (): boolean => this.refused[0]();

  /** Call after the rows change: links that left are forgotten, new ones asked about. */
  rowsChanged(): void {
    const order = untrack(this.deps.rows.order);
    if (this.rowsSeen?.length === order.length && this.rowsSeen.every((input, index) => input === order[index])) {
      return;
    }
    this.rowsSeen = [...order];
    const present = new Set(order);
    [...this.tickets.keys()].filter((input) => !present.has(input)).forEach((input) => this.tickets.delete(input));
    this.askNow();
  }

  /** The add is being sent: nothing is asked while it is. */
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

  /** Asks at once, from the first wait: the rows or the engine changed, so links the retries gave up on are asked again too. */
  askNow(): void {
    this.backoff.reset();
    this.capped.forEach((input) => this.tickets.delete(input));
    this.capped.clear();
    this.askFresh();
  }

  /** The engine went away: no alert beside that, and no timer; its return asks again. */
  goneAway(): void {
    this.backoff.stop();
    this.refused[1](false);
  }

  dispose(): void {
    this.isClosed = true;
    this.backoff.stop();
    this.tickets.clear();
  }

  private askFresh(): void {
    if (this.isClosed || this.isPaused) {
      return;
    }
    const fresh = this.openRows();
    if (fresh.length > 0) {
      void this.ask(fresh);
    } else if (!this.isAnyCurrentOut()) {
      this.settle(false);
    }
  }

  /** The present rows that can be asked about and that no ask holds: new ones, those a refusal left without an answer, and those an older connection asked about, answered or not, since the engine may have changed (#441). */
  private openRows(): string[] {
    return untrack(this.deps.rows.order).filter((input) => !this.isHeld(input) && !isLinkTooLong(input) && !isTorrentInput(input));
  }

  private isHeld(input: string): boolean {
    const asked = this.tickets.get(input);
    return asked !== undefined && this.isCurrent(asked);
  }

  /** The connection the window has now, as the transport numbers it. */
  private generation(): number {
    return this.deps.transport?.generation?.() ?? 0;
  }

  /** Whether the ask went out on the connection the window has now. */
  private isCurrent(asked: Ask): boolean {
    return asked.generation === this.generation();
  }

  private isAnyCurrentOut(): boolean {
    return [...this.flights].some((asked) => this.isCurrent(asked));
  }

  private async ask(inputs: readonly string[]): Promise<void> {
    const asked: Ask = { inputs, generation: this.generation(), answered: new Set() };
    this.flights.add(asked);
    inputs.forEach((input) => this.tickets.set(input, asked));
    try {
      await this.askAll(asked);
    } catch (error: unknown) {
      this.isRefusedSince ||= this.isCurrent(asked) && !isAway(error);
    } finally {
      this.release(asked);
      this.flights.delete(asked);
      this.ended(asked);
    }
  }

  /** The last ask out on the connection the window has now settles what they found; one lost with an older connection settles nothing. */
  private ended(asked: Ask): void {
    const isLast = this.isCurrent(asked) && !this.isAnyCurrentOut();
    if (isLast && !this.isClosed) {
      this.settle(this.isRefusedSince && this.openRows().length > 0);
      this.isRefusedSince = false;
    }
  }

  private async askAll(asked: Ask): Promise<void> {
    for (const chunk of chunked(asked.inputs)) {
      const result = await askChunk(this.deps.api, chunk, () => !this.isClosed && !this.isPaused);
      result.answered.forEach(([input, answer]) => (asked.answered.add(input), this.show(input, asked, answer)));
      result.left.forEach((input) => asked.answered.add(input));
      result.capped.forEach((input) => (asked.answered.add(input), this.capped.add(input)));
      if (this.isClosed || this.isPaused) {
        return;
      }
    }
  }

  /** An answer that names no other job takes back a mark an older connection's answer gave. */
  private show(input: string, asked: Ask, answer: DuplicateRow): void {
    if (this.tickets.get(input) !== asked) {
      return;
    }
    if (answer.kind !== "existing" || this.ownIds.has(answer.job)) {
      this.deps.rows.update(input, withoutDuplicate);
      return;
    }
    const of = { id: answer.job, state: answer.state };
    this.deps.rows.update(input, (entry) => ({ ...entry, duplicate: { of, choice: entry.duplicate?.choice ?? "skip" } }));
  }

  /** What the ask got no answer for is open again, unless a newer ask has taken it. */
  private release(asked: Ask): void {
    asked.inputs.filter((input) => !asked.answered.has(input) && this.tickets.get(input) === asked).forEach((input) => this.tickets.delete(input));
  }

  /**
   * The one outcome of the asks that were in flight: a refusal shows the
   * alert and waits on the backoff; links the retries gave up on keep the
   * alert without a timer; an engine away shows nothing and waits for its
   * return; otherwise every link asked about was answered.
   */
  private settle(isRefused: boolean): void {
    const isGivenUp = this.capped.size > 0;
    this.refused[1](isRefused || isGivenUp);
    if (isRefused && !this.isPaused) {
      this.backoff.later();
    } else {
      this.backoff.stop();
    }
  }
}

export function createDuplicateCheck(deps: DuplicateCheckDeps) {
  const check = new DuplicateCheck(deps);
  const unlisten = deps.transport?.listen((notification) => notification.method === "events.resync" && check.askNow());
  const unwatch = deps.transport?.watch?.((change) => change.kind !== "connected" && check.goneAway());
  onCleanup(() => {
    unlisten?.();
    unwatch?.();
    check.dispose();
  });
  return check;
}

export type { DuplicateCheck };
