// The fake engine's downloads: what each job method does to them.

import type { AddEntry, AddResult, AddOptions, ChecksumView, JobAddParams, JobFilter, JobGetParams, JobListParams, JobMoveParams, JobUpdateParams, JobView, ListResult, JobProbeParams, ProbeResult, RequestView } from "../engine/rpc.gen";
import type { EventBus } from "./events";
import { cleared, viewOf, withUser } from "./fakeChecksums";
import { checkConnections, checkRequest, paramsOf, RequestViews } from "./fakeRequest";
import { detailOf } from "./jobs";
import { placed } from "./order";
import { probeOf } from "./probes";
import { refused } from "./refusals";

const PAUSABLE: ReadonlySet<string> = new Set(["queued", "waiting", "starting", "resolving", "active", "verifying", "post_processing"]);
const PAGE = 1000;

/** What `job.update` changes, apart from the job. */
export type JobChanges = Partial<Pick<JobView, "name" | "directory" | "queue" | "input">> & { checksum?: string | null } & Omit<JobUpdateParams, "id" | "name" | "directory" | "queue" | "checksum">;

/** A removed job and its place among the others. */
export interface Taken {
  entry: JobView;
  place: number;
}

interface Selection {
  ids?: readonly string[];
  filter?: JobFilter;
}

/** What a new job starts with besides its input. */
interface Added {
  queue: string;
  checksum: ChecksumView | undefined;
  options: AddOptions | undefined;
}

export class FakeJobs {
  private readonly jobs = new Map<string, JobView>();
  private readonly bus: EventBus;
  private readonly defaultQueue: string;
  private nextId: number;
  private readonly firstNewId: number;
  /** Jobs that start downloading on the next tick. */
  readonly starting = new Set<string>();
  private readonly requests = new RequestViews();

  constructor(jobs: readonly JobView[], bus: EventBus, defaultQueue: string) {
    this.bus = bus;
    this.defaultQueue = defaultQueue;
    this.nextId = jobs.length + 1;
    this.firstNewId = this.nextId;
    for (const entry of jobs) {
      this.jobs.set(entry.id, entry);
    }
  }

  /** The request options jobs start with, as the scenario describes them. */
  seedRequests(views: ReadonlyMap<string, RequestView>): void {
    this.requests.seed(views);
  }

  /** Whether a job was added through `job.add`, even if it is gone now. */
  hasAdded(): boolean {
    return this.nextId > this.firstNewId;
  }

  all(): JobView[] {
    return [...this.jobs.values()];
  }

  list(params: JobListParams): ListResult {
    const query = params.query?.toLowerCase() ?? "";
    const matching = this.all().filter((entry) => entry.name.toLowerCase().includes(query));
    const from = params.cursor === undefined ? 0 : matching.findIndex((entry) => entry.id === params.cursor) + 1;
    const page = matching.slice(from, from + (params.limit ?? PAGE));
    const last = page.at(-1);
    return last !== undefined && from + page.length < matching.length ? { jobs: page, nextCursor: last.id } : { jobs: page };
  }

  get(params: JobGetParams): JobView {
    const entry = this.require(params.id);
    if (params.include === undefined) {
      return entry;
    }
    const request = params.include.includes("request") ? { request: this.requests.of(entry.id) } : {};
    return { ...entry, ...detailOf(entry), ...request };
  }

  /** Applies the changes and tells listeners: a state change when the state moved, else an update. */
  change(id: string, changes: Partial<JobView>): JobView {
    const before = this.require(id);
    const after = { ...before, ...changes };
    this.jobs.set(id, after);
    if (after.state === before.state) {
      this.bus.emit("job.updated", { job: after });
    } else {
      this.bus.emit("job.state", { id, job: after, previous: before.state });
    }
    return after;
  }

  /** Changes a job without telling anyone, as progress does between events. */
  quietly(id: string, changes: Partial<JobView>): JobView {
    const after = { ...this.require(id), ...changes };
    this.jobs.set(id, after);
    return after;
  }

  select(selection: Selection): JobView[] {
    const { ids, filter } = selection;
    const isChosen = (entry: JobView) => ids === undefined || ids.includes(entry.id);
    const isInQueue = (entry: JobView) => filter?.queue === undefined || entry.queue === filter.queue;
    const isInState = (entry: JobView) => filter?.state === undefined || entry.state === filter.state;
    return this.all().filter((entry) => isChosen(entry) && isInQueue(entry) && isInState(entry));
  }

  add(params: JobAddParams): AddResult {
    const entries = params.inputs.map((given): AddEntry => (typeof given === "string" ? { input: given } : given));
    const checksums = new Map(entries.flatMap((entry) => (entry.checksum === undefined ? [] : [[entry.input, viewOf(entry.checksum, "user")] as const])));
    const added: JobView[] = [];
    const skipped: JobView[] = [];
    const policy = params.onDuplicate ?? "error";
    const queue = params.options?.queue ?? this.defaultQueue;
    checkRequest(params.options ?? {});
    checkConnections(params.options?.maxConnections);
    const unsupported = entries.find((entry) => entry.input.includes("unsupported"));
    if (unsupported !== undefined) {
      throw refused({ kind: "unsupported_locator" }, `no adapter downloads ${unsupported.input}`);
    }
    for (const entry of entries) {
      const existing = this.all().find((job) => job.input === entry.input);
      if (existing === undefined || policy === "add") {
        added.push(this.create(entry, { queue, checksum: checksums.get(entry.input), options: params.options }));
      } else if (policy === "skip") {
        skipped.push(existing);
      } else if (policy === "replace") {
        this.remove([existing.id]);
        added.push(this.create(entry, { queue, checksum: checksums.get(entry.input), options: params.options }));
      } else {
        throw refused({ kind: "duplicate", jobId: existing.id }, `job ${existing.id} already downloads this`);
      }
    }
    return skipped.length === 0 ? { jobs: added } : { jobs: added, skipped };
  }

  pause(selection: Selection): JobView[] {
    return this.select(selection)
      .filter((entry) => PAUSABLE.has(entry.state))
      .map((entry) => this.change(entry.id, { state: "paused", pausedReason: "user", retryAt: undefined, startedAt: undefined }));
  }

  resume(selection: Selection, isQueuePaused: (queue: string) => boolean): JobView[] {
    return this.select(selection)
      .filter((entry) => entry.state === "paused")
      .map((entry) => (isQueuePaused(entry.queue) ? this.change(entry.id, { pausedReason: "queue" }) : this.start(entry.id)));
  }

  retry(selection: Selection, isRestart: boolean): JobView[] {
    return this.select(selection)
      .filter((entry) => entry.state === "failed")
      .map((entry) => this.start(entry.id, isRestart ? { completedBytes: 0, checksums: cleared(entry.checksums) } : {}));
  }

  remove(ids: readonly string[]): string[] {
    return this.take(ids).map(({ entry }) => entry.id);
  }

  /** Takes the jobs off the list, each with the place it had, for `putBack`. */
  take(ids: readonly string[]): Taken[] {
    const order = [...this.jobs.keys()];
    const taken = ids.flatMap((id) => {
      const entry = this.jobs.get(id);
      return entry === undefined ? [] : [{ entry, place: order.indexOf(id) }];
    });
    for (const { entry } of taken) {
      this.jobs.delete(entry.id);
      this.bus.emit("job.removed", { id: entry.id });
    }
    return taken;
  }

  /** Puts taken jobs back in the places they had. */
  putBack(taken: readonly Taken[]): JobView[] {
    const order = [...this.jobs.entries()];
    for (const { entry, place } of [...taken].sort((left, right) => left.place - right.place)) {
      order.splice(place, 0, [entry.id, entry]);
    }
    this.jobs.clear();
    order.forEach(([id, entry]) => this.jobs.set(id, entry));
    for (const { entry } of taken) {
      this.bus.emit("job.added", { job: entry });
    }
    return taken.map(({ entry }) => entry);
  }

  update(id: string, changes: JobChanges): JobView {
    const { checksum, headers, cookies, userAgent, referrer, maxConnections, ...fields } = changes;
    const checksums = checksum === undefined ? {} : { checksums: withUser(this.require(id).checksums, checksum) };
    const limit = maxConnections === undefined ? {} : { maxConnections: maxConnections ?? undefined };
    this.requests.update(id, { id, headers, cookies, userAgent, referrer });
    return this.change(id, { ...fields, ...checksums, ...limit });
  }

  /** `job.update`: a name another download has in the folder, or a folder with `read-only` in its path, is refused as the engine refuses them: a new folder is checked before anything moves. */
  edit(id: string, changes: JobChanges): JobView {
    const current = this.require(id);
    checkRequest(paramsOf({ id, ...changes }));
    checkConnections(changes.maxConnections);
    const name = changes.name ?? current.name;
    const directory = changes.directory ?? current.directory;
    const isMoving = changes.name !== undefined || changes.directory !== undefined;
    const holder = this.all().find((entry) => entry.id !== id && entry.name === name && entry.directory === directory);
    if (isMoving && holder !== undefined) {
      throw refused({ kind: "invalid_input", takenName: name }, `a file named ${name} already exists in this folder`);
    }
    if (isMoving && directory?.includes("read-only") === true) {
      const failed = changes.directory === undefined ? `relocate failed for ${directory}/${name}` : `check_folder failed for ${directory}`;
      throw refused({ kind: "storage", storage: "permission_denied" }, `${failed}: PermissionDenied`);
    }
    return this.update(id, changes);
  }

  move(params: JobMoveParams): JobView[] {
    const targets = this.select(params);
    const queues = new Set(targets.map((entry) => params.queue ?? entry.queue));
    for (const queue of queues) {
      const moving = targets.filter((entry) => (params.queue ?? entry.queue) === queue).map((entry) => entry.id);
      this.renumber(queue, placed(this.orderOf(queue), moving, params));
    }
    return targets.map((entry) => this.require(entry.id));
  }

  /** Ids of a queue's unfinished jobs, first in line first. */
  orderOf(queue: string): string[] {
    return this.all()
      .filter((entry) => entry.queue === queue && entry.position !== undefined)
      .sort((left, right) => (left.position ?? 0) - (right.position ?? 0))
      .map((entry) => entry.id);
  }

  /** `job.probe`: the options are checked as `job.add` checks them, and a link that needs a cookie answers only to one. */
  probe(params: JobProbeParams): ProbeResult {
    checkRequest(params.options ?? {});
    return probeOf(params.input, params.options);
  }

  /** Puts the job to work now; the next tick runs it. */
  start(id: string, changes: Partial<JobView> = {}): JobView {
    this.starting.add(id);
    return this.change(id, { state: "queued", pausedReason: undefined, error: undefined, diskFull: undefined, retryAt: undefined, ...changes });
  }

  private renumber(queue: string, order: readonly string[]): void {
    order.forEach((id, position) => {
      const current = this.require(id);
      if (current.queue !== queue || current.position !== position) {
        this.change(id, { queue, position });
      }
    });
  }

  private create(given: AddEntry, add: Added): JobView {
    const { queue, checksum, options } = add;
    const { input } = given;
    const probe = probeOf(input);
    const id = `j${this.nextId++}`;
    const name = given.name ?? probe.suggestedName ?? input;
    const known = { ...(probe.size === undefined ? {} : { totalBytes: probe.size }), ...(checksum === undefined ? {} : { checksums: [checksum] }) };
    const limit = options?.maxConnections === undefined ? {} : { maxConnections: options.maxConnections };
    const entry: JobView = { id, queue, name, input, state: "queued", completedBytes: 0, createdAt: Math.floor(Date.now() / 1000), position: this.orderOf(queue).length, ...known, ...limit };
    this.jobs.set(id, entry);
    this.requests.put(id, options ?? {});
    this.starting.add(id);
    this.bus.emit("job.added", { job: entry });
    return entry;
  }

  private require(id: string): JobView {
    const entry = this.jobs.get(id);
    if (entry === undefined) {
      throw refused({ kind: "not_found" }, `no job ${id}`);
    }
    return entry;
  }
}
