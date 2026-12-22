// The fake engine's queues: what each queue method does to them.

import type { QueueCreateParams, QueueMoveParams, QueueUpdateParams, QueueView } from "../engine/rpc.gen";
import type { EventBus } from "./events";
import type { FakeJobs } from "./fakeJobs";
import { checkQueueLimit } from "./fakeLimits";
import { placed } from "./order";
import { refused } from "./refusals";

export class FakeQueues {
  private queues: QueueView[];
  private readonly bus: EventBus;
  private readonly jobs: FakeJobs;
  private nextId = 1;

  constructor(queues: readonly QueueView[], bus: EventBus, jobs: FakeJobs) {
    this.queues = [...queues];
    this.bus = bus;
    this.jobs = jobs;
  }

  list(): QueueView[] {
    return [...this.queues];
  }

  defaultId(): string {
    return this.queues.find((queue) => queue.isDefault)?.id ?? "";
  }

  isPaused(id: string): boolean {
    return this.require(id).isPaused;
  }

  create(params: QueueCreateParams): QueueView {
    checkQueueLimit(params.downloadLimit);
    const queue: QueueView = { id: `q-new-${this.nextId++}`, name: params.name, isDefault: false, isPaused: false, maxActive: params.maxActive, ...(params.directory === undefined ? {} : { directory: params.directory }), ...(params.downloadLimit === undefined ? {} : { downloadLimit: params.downloadLimit }) };
    this.queues.push(queue);
    return this.announce(queue);
  }

  update(params: QueueUpdateParams): QueueView {
    const { id, directory, downloadLimit, ...changes } = params;
    checkQueueLimit(downloadLimit);
    const current = this.require(id);
    const next: QueueView = { ...current, ...changes };
    if (directory === null) {
      delete next.directory;
    } else if (directory !== undefined) {
      next.directory = directory;
    }
    if (downloadLimit === null) {
      delete next.downloadLimit;
    } else if (downloadLimit !== undefined) {
      next.downloadLimit = downloadLimit;
    }
    return this.replace(next);
  }

  remove(id: string): null {
    const removed = this.require(id);
    if (removed.isDefault) {
      throw refused({ kind: "invalid_input" }, "the default queue cannot be removed");
    }
    const target = this.defaultId();
    for (const entry of this.jobs.select({ filter: { queue: id } })) {
      this.jobs.update(entry.id, { queue: target });
    }
    this.queues = this.queues.filter((queue) => queue.id !== id);
    this.bus.emit("queue.changed", { id });
    return null;
  }

  /** Holds back the queue's jobs that are running or waiting their turn. */
  pause(id: string): QueueView {
    const queue = this.replace({ ...this.require(id), isPaused: true });
    for (const entry of this.jobs.select({ filter: { queue: id } })) {
      if (entry.state === "queued" || entry.state === "active") {
        this.jobs.change(entry.id, { state: "paused", pausedReason: "queue", startedAt: undefined });
      }
    }
    return queue;
  }

  resume(id: string): QueueView {
    const queue = this.replace({ ...this.require(id), isPaused: false });
    for (const entry of this.jobs.select({ filter: { queue: id, state: "paused" } })) {
      if (entry.pausedReason === "queue") {
        this.jobs.start(entry.id);
      }
    }
    return queue;
  }

  move(params: QueueMoveParams): QueueView[] {
    this.require(params.id);
    const order = placed(this.queues.map((queue) => queue.id), [params.id], params);
    this.queues = order.map((id) => this.require(id));
    this.bus.emit("queue.changed", { id: params.id, queue: this.require(params.id) });
    return this.list();
  }

  private replace(next: QueueView): QueueView {
    this.queues = this.queues.map((queue) => (queue.id === next.id ? next : queue));
    return this.announce(next);
  }

  private announce(queue: QueueView): QueueView {
    this.bus.emit("queue.changed", { id: queue.id, queue });
    return queue;
  }

  private require(id: string): QueueView {
    const queue = this.queues.find((candidate) => candidate.id === id);
    if (queue === undefined) {
      throw refused({ kind: "not_found" }, `no queue ${id}`);
    }
    return queue;
  }
}
