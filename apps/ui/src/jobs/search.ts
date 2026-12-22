// The job list's search (FEATURES F-3.4, §5 "Job list"): which jobs the
// engine says match the query. Typing waits for a pause, the answer is read
// a page at a time, and events that can change who matches read it again
// (ARCHITECTURE §9.2). An answer for a query that is no longer the query is
// never shown.

import { createBackoff } from "../detail/retry";
import { engineData } from "../engine/errors";
import type { EngineApi, QueryLimit } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";

/** The pause after the last keystroke or event before the engine is asked (FEATURES §5 "Job list"). */
export const SEARCH_DEBOUNCE_MS = 150;

const PAGE = 1000;

/** Events after which the same query can match other jobs; progress cannot change that. */
const MEMBERSHIP_EVENTS: ReadonlySet<string> = new Set(["job.added", "job.updated", "job.state", "job.removed", "events.resync"]);

export interface SearchResult {
  /** The query these ids answer. */
  query: string;
  ids: ReadonlySet<string>;
}

export interface SearchState {
  /** The latest answer; `null` while there is no query, and before the first answer. */
  result: SearchResult | null;
  /** The query changed, or an event asked for a new read, and the answer has not come. */
  isPending: boolean;
  /** The limit the engine refused the query for; `result` then holds no jobs. */
  refusal: QueryLimit | null;
  /** The last read failed for a reason that is no limit; the earlier answer stays. */
  failure: { error: unknown } | null;
}

export const NO_SEARCH: SearchState = { result: null, isPending: false, refusal: null, failure: null };

/** The limit in a refusal of the query, from the error's data alone. */
export function queryLimitOf(error: unknown): QueryLimit | undefined {
  const data = engineData(error);
  const limit = data?.queryLimit;
  const isKnown = limit?.name === "tooLong" || limit?.name === "tooManyWords";
  return data?.field === "query" && isKnown ? limit : undefined;
}

type Outcome = { ids: Set<string> } | { error: unknown };

export class JobSearch {
  private readonly api: EngineApi;
  private readonly onChange: (state: SearchState) => void;
  private state = NO_SEARCH;
  private query = "";
  /** Counts the queries; an answer for any but the latest is dropped. */
  private version = 0;
  private reading: number | null = null;
  private isDirty = false;
  private isConnected = true;
  private isStopped = false;
  private timer: ReturnType<typeof setTimeout> | undefined;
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
    clearTimeout(this.timer);
    if (query === "") {
      this.set(NO_SEARCH);
      return;
    }
    this.set({ ...this.state, isPending: true, refusal: null, failure: null });
    this.schedule();
  }

  /** While the engine is away nothing is read; coming back reads again. */
  setConnected(isConnected: boolean): void {
    if (isConnected === this.isConnected) {
      return;
    }
    this.isConnected = isConnected;
    clearTimeout(this.timer);
    if (isConnected && this.query !== "") {
      this.set({ ...this.state, isPending: true });
      this.schedule();
    }
  }

  receive(notification: EngineNotification): void {
    if (this.query !== "" && MEMBERSHIP_EVENTS.has(notification.method)) {
      this.reread();
    }
  }

  stop(): void {
    this.isStopped = true;
    this.version += 1;
    clearTimeout(this.timer);
  }

  private reread(): void {
    if (this.reading === this.version) {
      this.isDirty = true;
    } else {
      this.schedule();
    }
  }

  private schedule(): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.read(), SEARCH_DEBOUNCE_MS);
  }

  private set(state: SearchState): void {
    this.state = state;
    if (!this.isStopped) {
      this.onChange(state);
    }
  }

  private async read(): Promise<void> {
    const { version, query } = this;
    if (!this.isConnected || this.reading === version) {
      return;
    }
    this.reading = version;
    this.isDirty = false;
    const outcome = await this.fetch(query, version);
    if (outcome === undefined || version !== this.version) {
      return;
    }
    this.reading = null;
    this.take(query, outcome);
    if (this.isDirty) {
      this.schedule();
    }
  }

  private take(query: string, outcome: Outcome): void {
    if ("ids" in outcome) {
      this.nextRetry = createBackoff();
      this.set({ result: { query, ids: outcome.ids }, isPending: false, refusal: null, failure: null });
      return;
    }
    const refusal = queryLimitOf(outcome.error);
    if (refusal !== undefined) {
      this.set({ result: { query, ids: new Set() }, isPending: false, refusal, failure: null });
    } else if (this.isConnected) {
      this.set({ ...this.state, isPending: false, failure: { error: outcome.error } });
      this.timer = setTimeout(() => void this.read(), this.nextRetry());
    }
  }

  /** Every page of the answer; `undefined` once the query is no longer the query. */
  private async fetch(query: string, version: number): Promise<Outcome | undefined> {
    const ids = new Set<string>();
    let cursor: string | undefined;
    try {
      do {
        const page = await this.api.jobList(cursor === undefined ? { query, limit: PAGE } : { query, limit: PAGE, cursor });
        if (version !== this.version) {
          return undefined;
        }
        page.jobs.forEach((job) => ids.add(job.id));
        cursor = page.nextCursor;
      } while (cursor !== undefined);
    } catch (error: unknown) {
      return { error };
    }
    return { ids };
  }
}
