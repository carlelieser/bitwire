// Keeps the window current from events without reading the list again
// (FEATURES §5 "Reading the list", ARCHITECTURE §9.2): rows it holds take
// what each event carries, and the jobs an event touched are checked again,
// together, once events pause, against the list's query by `job.list`
// `ids`, which also says where in the order they now go. One check runs at
// a time; events during it go into the next. None runs while a read from
// the top has yet to bring its first page: the order held is not its own.

import { createBackoff } from "../detail/retry";
import type { EngineApi, JobProgress, JobStateEvent, JobView } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { EngineNotification } from "../engine/transport";
import { type Anchor, anchorOf, applyCheck, checkTouched } from "./listCheck";
import type { ListParams } from "./listQuery";
import { EngineAway, whileHere } from "./listRead";
import type { ListWindow } from "./listWindow";
import { progressRow, putRow, stateRow } from "./rowUpdates";

/** The pause after the last event before the jobs it touched are checked again. */
export const EVENT_PAUSE_MS = 150;
/** The longest a check waits for that pause, so steady events cannot starve it. */
export const EVENT_MAX_WAIT_MS = 1_000;
/** More touched jobs than this at once read the list again from the top instead. */
export const MOST_CHECKED = 500;

export interface EventDeps {
  api: EngineApi;
  scheduler: Scheduler;
  window: ListWindow;
  /** A row the window holds changed. */
  onRows: () => void;
  /** Scroll so the row at this index is at the top, as rows above it came or went. */
  onAnchor: (index: number) => void;
  /** More touched jobs than this at once read the list again from the top; MOST_CHECKED unless a test makes it fewer. */
  mostChecked?: number;
}

/** Whether a newly known size can change who matches or where. */
function isSizeRead(params: ListParams): boolean {
  return params.minSize !== undefined || params.maxSize !== undefined || params.sort.by === "size";
}

/** A check under way: what it was asked, and what happened to the order while it waited. */
interface Running {
  epoch: number;
  removed: Set<string>;
  pages: number;
}

export class ListEvents {
  private readonly deps: EventDeps;
  private touched = new Set<string>();
  private cancelPause: () => void = () => undefined;
  private cancelWait: (() => void) | null = null;
  /** Set while a failed check waits to try again, for the read from the top it failed in: events, those during the failing check too, add to it and do not bring it forward. */
  private retryEpoch: number | null = null;
  private backoff = createBackoff();
  /** The read from the top the backoff counts failures in; a new one starts it again from the first delay. */
  private backoffEpoch: number | null = null;
  private running: Running | null = null;
  /** A check fell due while one ran: it runs once that one is done. */
  private isDue = false;
  /** Set while removals wait to keep the row in view on screen. */
  private cancelAnchor: (() => void) | null = null;
  /** Jobs whose total size the window has seen known, so progress makes it known once. */
  private sized = new Set<string>();

  constructor(deps: EventDeps) {
    this.deps = deps;
  }

  receive(notification: EngineNotification): void {
    const params = notification.params as Record<string, unknown>;
    switch (notification.method) {
      case "job.added":
        return this.touch((params["job"] as JobView).id);
      case "job.updated":
        return this.put(params["job"] as JobView, putRow);
      case "job.state":
        return this.put((params as unknown as JobStateEvent).job, stateRow);
      case "job.removed":
        return this.removed(params["id"] as string);
      case "job.progress":
        return this.progress(params["jobs"] as JobProgress[]);
      case "events.resync":
        return this.resync();
    }
  }

  /** Lost events read the list again from the top through the view; the jobs touched before are checked once it is read. */
  resync(): void {
    this.cancel();
    const window = this.deps.window;
    window.ids().filter((id) => window.rows.isOutside(id)).forEach((id) => this.touched.add(id));
    window.rebuild();
    this.touch(null);
  }

  stop(): void {
    this.cancel();
    this.cancelAnchor?.();
    this.cancelAnchor = null;
  }

  /**
   * A removed job leaves at once. The first other row in view before a run
   * of removals keeps its place on screen once they are in, found then, so
   * a burst of removals costs one pass over the order, not one each.
   */
  private removed(id: string): void {
    if (this.cancelAnchor === null) {
      const anchor = anchorOf(this.deps.window, new Set([id]));
      this.cancelAnchor = this.deps.scheduler.after(0, () => ((this.cancelAnchor = null), this.keepOnScreen(anchor)));
    }
    this.deps.window.rows.remove(id);
    this.running?.removed.add(id);
    this.touched.delete(id);
    this.deps.onRows();
    this.touch(null);
  }

  private put(job: JobView, change: typeof putRow): void {
    if (this.deps.window.rows.update(job.id, (row) => change(job, row))) {
      this.deps.onRows();
    }
    this.touch(job.id);
  }

  /** A size that becomes known re-checks its job where the size decides who matches or where, whether its row is held or not. */
  private progress(updates: readonly JobProgress[]): void {
    const window = this.deps.window;
    const params = window.params;
    const isSized = params !== null && isSizeRead(params);
    for (const update of updates) {
      const wasUnknown = window.row(update.id)?.job.totalBytes === undefined;
      window.rows.update(update.id, (row) => progressRow(row, update));
      const isNewSize = update.totalBytes !== undefined && !this.sized.has(update.id) && wasUnknown;
      if (update.totalBytes !== undefined) {
        this.sized.add(update.id);
      }
      if (isNewSize && isSized) {
        this.touch(update.id);
      }
    }
    this.deps.onRows();
  }

  /** The engine went away: no check runs again; its return builds a new list, read from the top. */
  pause(): void {
    this.cancel();
  }

  /** Waits for the pause; `null` touches no job but asks for the count again. */
  private touch(id: string | null): void {
    if (id !== null) {
      this.touched.add(id);
    }
    if (this.deps.window.isAway) {
      return;
    }
    if (this.retryEpoch !== null && this.retryEpoch !== this.deps.window.epoch) {
      this.cancel();
    }
    if (this.retryEpoch !== null) {
      return;
    }
    const scheduler = this.deps.scheduler;
    this.cancelPause();
    this.cancelPause = scheduler.after(EVENT_PAUSE_MS, () => void this.check());
    this.cancelWait ??= scheduler.after(EVENT_MAX_WAIT_MS, () => void this.check());
  }

  private cancel(): void {
    this.retryEpoch = null;
    this.cancelPause();
    this.cancelWait?.();
    this.cancelWait = null;
  }

  private async check(): Promise<void> {
    if (this.running !== null) {
      this.isDue = true;
      return;
    }
    if (this.deps.window.isAway) {
      return this.cancel();
    }
    this.cancel();
    const window = this.deps.window;
    if (window.isAwaitingPage) {
      return window.whenRead(() => this.touch(null));
    }
    const params = window.params;
    const touched = [...this.touched];
    this.touched = new Set();
    if (params === null) {
      return;
    }
    if (touched.length > (this.deps.mostChecked ?? MOST_CHECKED)) {
      return window.rebuild();
    }
    const running: Running = { epoch: window.epoch, removed: new Set(), pages: window.rows.pageCount };
    this.running = running;
    try {
      const found = await checkTouched(whileHere(this.deps.api, () => window.isAway), window, { params, touched, unsure: () => this.touched });
      this.settle(running, touched, found);
    } catch (error: unknown) {
      this.failed(running, touched, error);
    }
    this.running = null;
    this.next();
  }

  private settle(running: Running, touched: readonly string[], found: Parameters<typeof applyCheck>[2]): void {
    const window = this.deps.window;
    if (running.epoch !== window.epoch) {
      return this.requeue(running, touched);
    }
    this.backoff = createBackoff();
    window.noteCheck(null);
    const anchor = anchorOf(window, new Set(touched));
    const again = applyCheck(window, touched, found, { removed: running.removed, hasGrown: window.rows.pageCount !== running.pages });
    again.forEach((id) => this.touched.add(id));
    window.changed();
    this.keepOnScreen(anchor);
  }

  private failed(running: Running, touched: readonly string[], error: unknown): void {
    this.requeue(running, touched);
    if (running.epoch !== this.deps.window.epoch || error instanceof EngineAway) {
      return;
    }
    this.deps.window.noteCheck(error);
    this.cancel();
    this.isDue = false;
    if (this.backoffEpoch !== running.epoch) {
      this.backoff = createBackoff();
      this.backoffEpoch = running.epoch;
    }
    this.retryEpoch = running.epoch;
    this.cancelPause = this.deps.scheduler.after(this.backoff(), () => void this.check());
  }

  /** A check's jobs, but those removed meanwhile, are checked again: it failed, or the list was read again under it. */
  private requeue(running: Running, touched: readonly string[]): void {
    touched.filter((id) => !running.removed.has(id)).forEach((id) => this.touched.add(id));
  }

  /** After a check: one that fell due meanwhile runs now, and jobs to check again wait for the pause; after a failure, only the retry runs. */
  private next(): void {
    if (this.retryEpoch !== null) {
      return;
    }
    if (this.isDue) {
      this.isDue = false;
      void this.check();
      return;
    }
    if (this.touched.size > 0) {
      this.touch(null);
    }
  }

  private keepOnScreen(anchor: Anchor): void {
    const window = this.deps.window;
    const index = anchor === null ? -1 : window.rows.indexOf(anchor.id);
    const top = index - (anchor?.offset ?? 0);
    if (index >= 0 && top !== window.view.first) {
      this.deps.onAnchor(Math.max(0, top));
    }
  }
}
