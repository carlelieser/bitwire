// The job list's search (FEATURES F-3.4, §5 "Job list"): which jobs the
// engine says match the query. Typing waits for a pause, the answer is read
// a page at a time, and an event that can change who matches reads only what
// it touched (ARCHITECTURE §9.2). An answer for a query that is no longer the
// query is never shown.

import { createBackoff } from "../detail/retry";
import { engineData } from "../engine/errors";
import type { EngineApi, QueryLimit } from "../engine/rpc.gen";
import { PendingWork, type ReadPlan, type SearchEvent } from "./searchEvents";
import { type AddedWindow, readPages } from "./searchRead";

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
  /** The latest answer; `null` while there is no query, and before the first answer. */
  result: SearchResult | null;
  /** A read is waiting for its pause or on its way: the query changed, or an event asked for the answer again. */
  isReading: boolean;
  /** The limit the engine refused the query for; `result` then holds no jobs. */
  refusal: QueryLimit | null;
  /** The last read failed for a reason that is no limit; the earlier answer stays. */
  failure: { error: unknown } | null;
}

export const NO_SEARCH: SearchState = { result: null, isReading: false, refusal: null, failure: null };

/** The limit in a refusal of the query, from the error's data alone. */
export function queryLimitOf(error: unknown): QueryLimit | undefined {
  const data = engineData(error);
  const limit = data?.queryLimit;
  const isKnown = limit?.name === "tooLong" || limit?.name === "tooManyWords";
  return data?.field === "query" && isKnown ? limit : undefined;
}

type Outcome = "done" | "stale" | { error: unknown };

export class JobSearch {
  private readonly api: EngineApi;
  private readonly onChange: (state: SearchState) => void;
  private readonly work = new PendingWork();
  private state = NO_SEARCH;
  private query = "";
  /** The ids the engine named for `query`; `null` before its first answer. */
  private answer: Set<string> | null = null;
  /** Ids removed while a read ran, which its pages may still name. */
  private gone = new Set<string>();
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
    this.api = api;
    this.onChange = onChange;
  }

  /** What the field holds; an empty query shows the whole list at once. */
  setText(text: string): void {
    const query = text.trim();
    if (query === this.query) {
      return;
    }
    this.query = query;
    this.version += 1;
    this.nextRetry = createBackoff();
    this.answer = null;
    this.work.take();
    this.stopWaiting();
    if (query === "") {
      this.set(NO_SEARCH);
      return;
    }
    this.work.readAll();
    this.set({ ...this.state, isReading: true, refusal: null, failure: null });
    this.schedule();
  }

  /** While the engine is away nothing is read; coming back reads again. */
  setConnected(isConnected: boolean): void {
    if (isConnected === this.isConnected) {
      return;
    }
    this.isConnected = isConnected;
    this.stopWaiting();
    if (isConnected && this.isReadable()) {
      this.work.readAll();
      this.set({ ...this.state, isReading: true });
      this.schedule();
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
    this.gone.add(id);
    if (this.answer?.delete(id) === true) {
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
    const ids = new Set(this.answer);
    this.set({ result: { query: this.query, ids }, isReading: !this.work.isEmpty(), refusal: null, failure: null });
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
    this.gone = new Set();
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
      this.answer = new Set();
      this.set({ result: { query: this.query, ids: new Set() }, isReading: false, refusal, failure: null });
    } else if (this.isConnected) {
      this.work.readAll();
      this.set({ ...this.state, isReading: false, failure: { error: outcome.error } });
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
      if (plan.kind === "all" || this.answer === null) {
        await this.readAll(query, isCurrent);
      } else {
        await this.readChanges(plan, query, isCurrent);
      }
    } catch (error: unknown) {
      return { error };
    }
    return isCurrent() ? "done" : "stale";
  }

  /** The ids of a window of the answer; empty once the query is no longer the query. */
  private async idsIn(query: string, window: AddedWindow, isCurrent: () => boolean): Promise<Set<string>> {
    const found = new Set<string>();
    await readPages({ api: this.api, query, window }, (page) => {
      page.forEach((id) => found.add(id));
      return isCurrent();
    });
    return found;
  }

  private async readAll(query: string, isCurrent: () => boolean): Promise<void> {
    const found = await this.idsIn(query, {}, isCurrent);
    if (isCurrent()) {
      this.answer = this.withoutGone(found);
    }
  }

  /** Jobs added since a time are merged in; each renamed job is read from the second it was added in. */
  private async readChanges(plan: Extract<ReadPlan, { kind: "changes" }>, query: string, isCurrent: () => boolean): Promise<void> {
    if (plan.addedSince !== undefined) {
      const found = await this.idsIn(query, { addedSince: plan.addedSince }, isCurrent);
      found.forEach((id) => this.answer?.add(id));
    }
    for (const [id, createdAt] of plan.renamed) {
      const found = await this.idsIn(query, { addedSince: createdAt, addedBefore: createdAt + 1 }, isCurrent);
      if (found.has(id)) {
        this.answer?.add(id);
      } else {
        this.answer?.delete(id);
      }
    }
    this.gone.forEach((id) => this.answer?.delete(id));
  }

  private withoutGone(ids: Set<string>): Set<string> {
    this.gone.forEach((id) => ids.delete(id));
    return ids;
  }
}
