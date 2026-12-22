// Keeps the window current from events without reading the list again
// (FEATURES §5 "Job list", ARCHITECTURE §9.2): rows it holds take what each
// event carries, and the jobs an event touched are checked again, together,
// once events pause, against the list's query by `job.list` `ids`, which
// also says where in the order they now go.

import { createBackoff } from "../detail/retry";
import type { EngineApi, JobProgress, JobStateEvent, JobView } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { EngineNotification } from "../engine/transport";
import type { ListParams } from "./listQuery";
import { PAGE, readOrder, readTotal } from "./listRead";
import { type Bounds, boundsIn, inserted, samplesOf, slotIn } from "./listPlace";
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
}

/** Whether a newly known size can change who matches or where. */
function isSizeRead(params: ListParams): boolean {
  return params.minSize !== undefined || params.maxSize !== undefined || params.sort.by === "size";
}

/** Where a selected job that left goes back: before the row that followed it and is still listed. */
function keptSlot(before: readonly string[], order: readonly string[], id: string): number {
  const listed = new Set(order);
  const follower = before.slice(before.indexOf(id) + 1).find((each) => listed.has(each));
  return follower === undefined ? order.length : order.indexOf(follower);
}

export class ListEvents {
  private readonly deps: EventDeps;
  private touched = new Set<string>();
  private cancelPause: () => void = () => undefined;
  private cancelWait: (() => void) | null = null;
  /** Set while a failed check waits to try again: events add to it and do not bring it forward. */
  private isRetrying = false;
  private backoff = createBackoff();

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
        this.deps.window.rows.remove(params["id"] as string);
        this.deps.onRows();
        return this.touch(null);
      case "job.progress":
        return this.progress(params["jobs"] as JobProgress[]);
      case "events.resync":
        return this.resync();
    }
  }

  /** Lost events and the engine's return read the list again from the top. */
  resync(): void {
    this.cancel();
    this.touched.clear();
    this.deps.window.reload();
  }

  stop(): void {
    this.cancel();
  }

  private put(job: JobView, change: typeof putRow): void {
    if (this.deps.window.rows.update(job.id, (row) => change(job, row))) {
      this.deps.onRows();
    }
    this.touch(job.id);
  }

  private progress(updates: readonly JobProgress[]): void {
    const window = this.deps.window;
    const params = window.params;
    for (const update of updates) {
      const before = window.row(update.id)?.job.totalBytes;
      window.rows.update(update.id, (row) => progressRow(row, update));
      const isNewSize = before === undefined && update.totalBytes !== undefined && window.row(update.id) !== undefined;
      if (isNewSize && params !== null && isSizeRead(params)) {
        this.touch(update.id);
      }
    }
    this.deps.onRows();
  }

  /** Waits for the pause; `null` touches no job but asks for the count again. */
  private touch(id: string | null): void {
    if (id !== null) {
      this.touched.add(id);
    }
    if (this.isRetrying) {
      return;
    }
    const scheduler = this.deps.scheduler;
    this.cancelPause();
    this.cancelPause = scheduler.after(EVENT_PAUSE_MS, () => void this.check());
    this.cancelWait ??= scheduler.after(EVENT_MAX_WAIT_MS, () => void this.check());
  }

  private cancel(): void {
    this.isRetrying = false;
    this.cancelPause();
    this.cancelWait?.();
    this.cancelWait = null;
  }

  private async check(): Promise<void> {
    this.cancel();
    const window = this.deps.window;
    const params = window.params;
    const touched = [...this.touched];
    this.touched = new Set();
    if (params === null) {
      return;
    }
    if (touched.length > MOST_CHECKED) {
      return window.reload();
    }
    const epoch = window.epoch;
    try {
      const order = window.sort === null ? await this.placed(params, touched) : await this.kept(params, touched);
      const total = await readTotal(this.deps.api, params);
      if (epoch === window.epoch) {
        this.backoff = createBackoff();
        window.noteCheck(null);
        this.settle(order, touched, total);
      }
    } catch (error: unknown) {
      if (epoch === window.epoch) {
        this.retryLater(touched, error);
      }
    }
  }

  /** The rows shown stay and the banner says why; the same jobs, and any touched meanwhile, are checked after a delay that grows. */
  private retryLater(touched: readonly string[], error: unknown): void {
    touched.forEach((id) => this.touched.add(id));
    this.deps.window.noteCheck(error);
    this.isRetrying = true;
    this.cancelPause = this.deps.scheduler.after(this.backoff(), () => void this.check());
  }

  /** Under a live sort rows do not move: jobs that left go, and jobs that came go first. */
  private async kept(params: ListParams, touched: readonly string[]): Promise<string[]> {
    const order = this.deps.window.ids();
    const matched = new Set(touched.length === 0 ? [] : await readOrder(this.deps.api, params, touched));
    const came = touched.filter((id) => matched.has(id) && !order.includes(id));
    return [...came, ...order.filter((id) => !touched.includes(id) || matched.has(id))];
  }

  /** Every touched job that still matches, at the place the engine's order gives it among the rows read. */
  private async placed(params: ListParams, touched: readonly string[]): Promise<string[]> {
    const changed = new Set(touched);
    const base = this.deps.window.ids().filter((id) => !changed.has(id));
    if (touched.length === 0) {
      return base;
    }
    const answer = await readOrder(this.deps.api, params, [...touched, ...samplesOf(base, PAGE - touched.length)]);
    const bounds = boundsIn(base, answer, changed);
    const placed: Array<readonly [string, number]> = [];
    for (const [id, around] of bounds) {
      const slot = await this.slot(params, base, around, id);
      if (slot !== undefined) {
        placed.push([id, slot]);
      }
    }
    return inserted(base, placed);
  }

  /** `undefined` for a job that sorts after every row read while more are to come: a later page brings it. */
  private async slot(params: ListParams, base: readonly string[], around: Bounds, id: string): Promise<number | undefined> {
    const isPastRead = around.before === base.length && !this.deps.window.isComplete;
    if (isPastRead) {
      return undefined;
    }
    const between = base.slice(around.after + 1, around.before);
    if (between.length === 0) {
      return around.after + 1;
    }
    return slotIn(base, around, await readOrder(this.deps.api, params, [id, ...between]), id);
  }

  /** Applies the new order; selected jobs that left stay where they were, and the first row in view stays on screen. */
  private settle(order: readonly string[], touched: readonly string[], total: number): void {
    const window = this.deps.window;
    const before = window.ids();
    const listed = new Set(order);
    const kept = touched.filter((id) => !listed.has(id) && before.includes(id) && window.rows.isPinned(id));
    const anchor = this.anchorOf(before, new Set(touched));
    const next = kept.length === 0 ? order : inserted(order, kept.map((id) => [id, keptSlot(before, order, id)] as const));
    window.rows.settle(next, { kept, rejoined: touched.filter((id) => listed.has(id)) }, total);
    window.changed();
    this.keepOnScreen(anchor, next);
  }

  /** The first row in view that no event moved, and how far below the top it is. */
  private anchorOf(order: readonly string[], touched: ReadonlySet<string>): { id: string; offset: number } | null {
    const { first, last } = this.deps.window.view;
    const index = order.slice(first, last + 1).findIndex((id) => !touched.has(id));
    return index < 0 ? null : { id: order[first + index] as string, offset: index };
  }

  private keepOnScreen(anchor: { id: string; offset: number } | null, order: readonly string[]): void {
    const index = anchor === null ? -1 : order.indexOf(anchor.id);
    const top = index - (anchor?.offset ?? 0);
    if (index >= 0 && top !== this.deps.window.view.first) {
      this.deps.onAnchor(Math.max(0, top));
    }
  }
}
