// The job list's search (FEATURES F-3.4, §5 "Job list"): which jobs the
// engine says match the query. Typing waits for a pause, the answer is read
// a page at a time, and an event that can change who matches reads only what
// it touched (ARCHITECTURE §9.2). An answer for a query that is no longer the
// query is never shown.

import { createBackoff } from "../detail/retry";
import { engineData } from "../engine/errors";
import type { EngineApi, QueryLimit } from "../engine/rpc.gen";
import { SearchAnswer } from "./searchAnswer";
import { PendingWork, type ReadPlan, type SearchEvent } from "./searchEvents";

/** The pause after the last keystroke or event before the engine is asked (FEATURES §5 "Job list"). */
export const SEARCH_DEBOUNCE_MS = 150;

/** The longest a read waits for that pause to hold, so a steady stream of events cannot starve it. */
export const SEARCH_MAX_WAIT_MS = 1_000;

export interface SearchResult {
  /** The query these ids answer. */
  query: string;
  ids: ReadonlySet<string>;
}

export interface SearchState {
  /** What the field holds, trimmed; empty when there is no search. */
  query: string;
  /** The answer to `query`, whole or as far as it is read; `null` while there is no query, and until the first page comes. An answer to an earlier query is never held. */
  result: SearchResult | null;
  /** A read is waiting for its pause or on its way: the query changed, or an event asked for the answer again. */
  isReading: boolean;
  /** The limit the engine refused the query for; `result` then holds no jobs. */
  refusal: QueryLimit | null;
  /** The last read failed for a reason that is no limit; the earlier answer stays. */
  failure: { error: unknown } | null;
}

export const NO_SEARCH: SearchState = { query: "", result: null, isReading: false, refusal: null, failure: null };

/** Only spaces and characters that draw nothing, such as a zero-width space. */
const INVISIBLE_ONLY = /^[\p{White_Space}\p{Default_Ignorable_Code_Point}]*$/u;

/** The query a field's text is: trimmed, and none at all when it holds nothing a person can see. */
export function queryOf(text: string): string {
  return INVISIBLE_ONLY.test(text) ? "" : text.trim();
}

/** Where a search stands, as the list shows it. */
export type SearchPhase = "idle" | "pending" | "results" | "refused" | "failed";

export function phaseOf(state: SearchState): SearchPhase {
  if (state.query === "") {
    return "idle";
  }
  if (state.refusal !== null) {
    return "refused";
  }
  if (state.result !== null) {
    return "results";
  }
  return state.failure === null ? "pending" : "failed";
}

/** The limit in a refusal of the query, from the error's data alone. */
export function queryLimitOf(error: unknown): QueryLimit | undefined {
  const data = engineData(error);
  const limit = data?.queryLimit;
  const isKnown = limit?.name === "tooLong" || limit?.name === "tooManyWords";
  return data?.field === "query" && isKnown ? limit : undefined;
}

type Outcome = "done" | "stale" | { error: unknown };

export class JobSearch {
  private readonly onChange: (state: SearchState) => void;
  private readonly work = new PendingWork();
  private readonly answer: SearchAnswer;
  private state = NO_SEARCH;
  private query = "";
  /** Counts the queries; an answer for any but the latest is dropped. */
  private version = 0;
  private reading: number | null = null;
  private isConnected = true;
  private isStopped = false;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private maxWait: ReturnType<typeof setTimeout> | undefined;
  /** Set while a failed read waits to be tried again; events do not shorten the wait. */
  private retry: ReturnType<typeof setTimeout> | undefined;
  private nextRetry = createBackoff();

  constructor(api: EngineApi, onChange: (state: SearchState) => void) {
    this.onChange = onChange;
    this.answer = new SearchAnswer(api, () => this.show());
  }

  /** What the field holds; an empty query shows the whole list at once. */
  setText(text: string): void {
    const query = queryOf(text);
    if (query === this.query) {
      return;
    }
    this.query = query;
    this.version += 1;
    this.nextRetry = createBackoff();
    this.answer.clear();
    this.work.take();
    this.stopWaiting();
    if (query === "") {
      this.set(NO_SEARCH);
      return;
    }
    this.work.readAll();
    this.set({ query, result: null, isReading: true, refusal: null, failure: null });
    this.schedule();
  }

  /** While the engine is away nothing is read; coming back reads again. */
  setConnected(isConnected: boolean): void {
    if (isConnected === this.isConnected) {
      return;
    }
    this.isConnected = isConnected;
    this.stopWaiting();
    if (!isConnected) {
      this.leave();
    } else if (this.isReadable()) {
      this.work.readAll();
      this.set({ ...this.state, isReading: true });
      this.schedule();
    }
  }

  /** A read in flight stops at its next page boundary, and nothing is on its way. */
  private leave(): void {
    this.version += 1;
    this.reading = null;
    this.answer.abandon();
    this.work.take();
    if (this.state.isReading) {
      this.set({ ...this.state, isReading: false });
    }
  }

  receive(event: SearchEvent): void {
    if (!this.isReadable()) {
      return;
    }
    if (event.kind === "removed") {
      this.drop(event.id);
    }
    this.work.add(event);
    this.reread();
  }

  stop(): void {
    this.isStopped = true;
    this.version += 1;
    this.stopWaiting();
  }

  private stopWaiting(): void {
    clearTimeout(this.timer);
    clearTimeout(this.maxWait);
    this.maxWait = undefined;
    clearTimeout(this.retry);
    this.retry = undefined;
  }

  /** There is a query, and the engine has not refused it: a refused query is read again only when its text changes. */
  private isReadable(): boolean {
    return this.query !== "" && this.state.refusal === null;
  }

  private drop(id: string): void {
    if (this.answer.drop(id)) {
      this.show();
    }
  }

  private reread(): void {
    if (this.work.isEmpty() || this.retry !== undefined) {
      return;
    }
    if (!this.state.isReading) {
      this.set({ ...this.state, isReading: true });
    }
    if (this.reading !== this.version) {
      this.schedule();
    }
  }

  /** Reads after the pause, and at the latest `SEARCH_MAX_WAIT_MS` after the first call that began a wait. */
  private schedule(): void {
    if (this.retry !== undefined) {
      return;
    }
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.start(), SEARCH_DEBOUNCE_MS);
    this.maxWait ??= setTimeout(() => this.start(), SEARCH_MAX_WAIT_MS);
  }

  private start(): void {
    clearTimeout(this.timer);
    clearTimeout(this.maxWait);
    this.maxWait = undefined;
    void this.read();
  }

  private set(state: SearchState): void {
    this.state = state;
    if (!this.isStopped) {
      this.onChange(state);
    }
  }

  private show(): void {
    const ids = this.answer.visible();
    if (ids !== null) {
      const isReading = this.answer.isArriving || !this.work.isEmpty();
      this.set({ query: this.query, result: { query: this.query, ids }, isReading, refusal: null, failure: null });
    }
  }

  private async read(): Promise<void> {
    const { version, query } = this;
    if (!this.isConnected || this.reading === version || this.work.isEmpty()) {
      return;
    }
    const plan = this.work.take();
    this.reading = version;
    if (!this.state.isReading) {
      this.set({ ...this.state, isReading: true });
    }
    this.answer.beginRead();
    const outcome = await this.perform(plan, query, version);
    if (outcome === "stale" || version !== this.version) {
      return;
    }
    this.reading = null;
    this.take(outcome);
    if (!this.work.isEmpty()) {
      this.schedule();
    }
  }

  private take(outcome: Exclude<Outcome, "stale">): void {
    if (outcome === "done") {
      this.nextRetry = createBackoff();
      this.show();
      return;
    }
    const refusal = queryLimitOf(outcome.error);
    if (refusal !== undefined) {
      this.answer.refuse();
      this.set({ query: this.query, result: { query: this.query, ids: new Set() }, isReading: false, refusal, failure: null });
    } else if (this.isConnected) {
      this.answer.abandon();
      this.work.readAll();
      const ids = this.answer.visible();
      const result = ids === null ? null : { query: this.query, ids };
      this.set({ ...this.state, result, isReading: false, failure: { error: outcome.error } });
      this.retryLater();
    }
  }

  private retryLater(): void {
    this.retry = setTimeout(() => {
      this.retry = undefined;
      void this.read();
    }, this.nextRetry());
  }

  private async perform(plan: ReadPlan, query: string, version: number): Promise<Outcome> {
    const isCurrent = () => version === this.version;
    try {
      await (plan.kind === "all" ? this.answer.readAll(query, isCurrent) : this.answer.readChanges(plan, query, isCurrent));
    } catch (error: unknown) {
      return { error };
    }
    return isCurrent() ? "done" : "stale";
  }
}
