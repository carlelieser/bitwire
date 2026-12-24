// The fake engine's downloads: what each job method does to them.

import type { AddEntry, AddResult, ChecksumView, ConflictPolicy, JobAddParams, JobGetParams, JobListParams, JobMoveParams, JobProbeParams, JobView, ListResult, NotAdded, ProbeResult, RequestView } from "../engine/rpc.gen";
import type { EventBus } from "./events";
import { checkKeychain, checkKeychainAdd, RecoveringKeychain } from "./fakeKeychain";
import { cleared, givenChecksums, withoutFailedPieces, withUser } from "./fakeChecksums";
import { hasFile, isStillBlocked } from "./fakeConflicts";
import { listPage } from "./fakeList";
import { detailOf } from "./jobs";
import { positionOf } from "./fakeSort";
import { placed } from "./order";
import { factsAtAdd, probeOf } from "./probes";
import { type Planned, checkProbe, checkUpdate, planAdd, updatedView, withoutLogin } from "./fakeRequest";
import type { JobChanges, Selection, Taken } from "./fakeJobTypes";
import { BUILTIN_CATEGORIES, type CategoryList, categoryChange, categoryFields, checkAddCategories, checkCategory, withCategory } from "./categories";
import { MAX_COMMAND_IDS } from "../jobs/chunked";
import { refused } from "./refusals";
import { pathRefusal, type Placed } from "./fakePaths";

/** Where `job.add` puts a job: its queue, the checksums it came with, and the folder asked for. */
interface Placement {
  queue: string;
  checksums: ChecksumView[];
  directory: string | undefined;
}

const PAUSABLE: ReadonlySet<string> = new Set(["queued", "waiting", "starting", "resolving", "active", "verifying", "post_processing"]);

export class FakeJobs {
  private readonly jobs = new Map<string, JobView>();
  /** What each job's requests carry, as `job.get` shows it; never a value. */
  private readonly requests = new Map<string, RequestView>();
  private readonly recovering = new RecoveringKeychain();
  private readonly bus: EventBus;
  readonly defaultQueue: string;
  private nextId: number;
  private readonly firstNewId: number;
  /** Jobs that start downloading on the next tick. */
  readonly starting = new Set<string>();
  /** The categories in effect; the engine points this at its settings. */
  categories: CategoryList = () => BUILTIN_CATEGORIES;
  /** The folder a job in `queue` and `category` goes to when it was added with none; the engine points this at its settings and queues. */
  folderFor: (queue: string, category: string) => Placed = () => ({});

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
    for (const [id, view] of views) {
      this.requests.set(id, view);
    }
  }

  /** Whether a job was added through `job.add`, even if it is gone now. */
  hasAdded(): boolean {
    return this.nextId > this.firstNewId;
  }

  all(): JobView[] {
    return [...this.jobs.values()];
  }

  list(params: JobListParams): ListResult {
    checkCategory(params.category, this.categories(), "category");
    return listPage(this.all(), params);
  }

  get(params: JobGetParams): JobView {
    const entry = this.require(params.id);
    if (params.include === undefined) {
      return entry;
    }
    if (params.include.includes("request")) {
      checkKeychain(entry, "read");
      this.recovering.check(entry);
    }
    const request = params.include.includes("request") ? { request: this.requests.get(entry.id) ?? {} } : {};
    return { ...entry, ...detailOf(entry), ...request };
  }

  /** Applies the changes and tells listeners: a state change when the state moved, else an update. */
  change(id: string, changes: Partial<JobView>): JobView {
    const before = this.require(id);
    const after = { ...before, ...changes };
    this.jobs.set(id, after);
    if (after.state === before.state) {
      const hasMoved = after.queue !== before.queue || after.category !== before.category;
      this.bus.emit("job.updated", { job: after, hasMoved });
    } else {
      this.bus.emit("job.state", { id, name: after.name, error: after.state === "failed" ? after.error : undefined, job: after, previous: before.state, current: after.state });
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
    if (ids !== undefined && ids.length > MAX_COMMAND_IDS) {
      throw refused({ kind: "invalid_params", field: "ids" }, `ids must name at most ${MAX_COMMAND_IDS} jobs`);
    }
    const chosen = ids === undefined ? undefined : new Set(ids);
    const isChosen = (entry: JobView) => chosen === undefined || chosen.has(entry.id);
    const isInQueue = (entry: JobView) => filter?.queue === undefined || entry.queue === filter.queue;
    const isInState = (entry: JobView) => filter?.state === undefined || entry.state === filter.state;
    const isInCategory = (entry: JobView) => filter?.category === undefined || entry.category === filter.category;
    const isInFilter = (entry: JobView) => isInQueue(entry) && isInState(entry) && isInCategory(entry);
    checkCategory(filter?.category, this.categories(), "filter.category");
    return this.all().filter((entry) => isChosen(entry) && isInFilter(entry));
  }

  /** `job.add`; a job without its own policy takes `conflict`, the setting as it is now, and `skip` leaves out a file's name. */
  add(params: JobAddParams, conflict: ConflictPolicy = "rename"): AddResult {
    checkAddCategories(params.inputs, params.options?.category, this.categories());
    const entries = params.inputs.map((given): AddEntry => withCategory(withoutLogin(typeof given === "string" ? { input: given } : given), params.options?.category));
    const checksums = new Map(entries.map((entry) => [entry.input, givenChecksums(entry)] as const));
    const added: JobView[] = [];
    const skipped: JobView[] = [];
    const policy = params.onDuplicate ?? "error";
    const queue = params.options?.queue ?? this.defaultQueue;
    const unsupported = entries.find((entry) => entry.input.includes("unsupported"));
    if (unsupported !== undefined) {
      throw refused({ kind: "unsupported_locator" }, `no adapter downloads ${unsupported.input}`);
    }
    const plans = planAdd(params.inputs, params.options);
    const notApplied: number[] = [];
    const notAdded: NotAdded[] = [];
    checkKeychainAdd(entries.map((entry) => entry.input));
    entries.forEach((entry, index) => {
      const refusal = pathRefusal(params.options?.directory, entry.name ?? factsAtAdd(entry.input).suggestedName ?? entry.input, index);
      if (refusal !== undefined) {
        throw refusal;
      }
    });
    for (const [index, entry] of entries.entries()) {
      const existing = this.all().find((job) => job.input === entry.input);
      const plan = { conflict, ...plans[index] };
      if (plan.conflict === "skip" && hasFile(this.all(), entry.name, params.options?.directory)) {
        notAdded.push({ index, reason: "file_exists" });
      } else if (existing === undefined || policy === "add") {
        added.push(this.create(entry, { queue, checksums: checksums.get(entry.input) ?? [], directory: params.options?.directory }, plan));
      } else if (policy === "skip") {
        skipped.push(existing);
        notApplied.push(...(plan.request === undefined ? [] : [index]));
      } else if (policy === "replace") {
        this.remove([existing.id]);
        added.push(this.create(entry, { queue, checksums: checksums.get(entry.input) ?? [], directory: params.options?.directory }, plan));
      } else {
        throw refused({ kind: "duplicate", jobId: existing.id }, `job ${existing.id} already downloads this`);
      }
    }
    return { jobs: added, ...(skipped.length === 0 ? {} : { skipped }), ...(notApplied.length === 0 ? {} : { requestOptionsNotApplied: notApplied }), ...(notAdded.length === 0 ? {} : { notAdded }) };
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
      .map((entry) => {
        const changes = isRestart ? { completedBytes: 0, checksums: cleared(entry.checksums), segments: undefined } : { checksums: withoutFailedPieces(entry.checksums) };
        return isStillBlocked(this.all(), entry) ? entry : this.start(entry.id, changes);
      });
  }

  remove(ids: readonly string[]): string[] {
    return this.take(ids).map(({ entry }) => entry.id);
  }

  /** Takes the jobs off the list, each with the place it had, for `putBack`. */
  take(ids: readonly string[]): Taken[] {
    const places = new Map([...this.jobs.keys()].map((id, place) => [id, place]));
    const taken = ids.flatMap((id) => {
      const entry = this.jobs.get(id);
      const place = places.get(id);
      return entry === undefined || place === undefined ? [] : [{ entry, place }];
    });
    for (const { entry } of taken) {
      this.jobs.delete(entry.id);
      this.bus.emit("job.removed", { id: entry.id });
    }
    return taken;
  }

  /** Puts taken jobs back in the places they had. */
  putBack(taken: readonly Taken[]): JobView[] {
    const staying = [...this.jobs.values()];
    const returning = [...taken].sort((left, right) => left.place - right.place);
    const order: JobView[] = [];
    let next = 0;
    // Each returning job goes back at its place among the jobs placed so far, as one insert after another would put it.
    for (const entry of staying) {
      while (next < returning.length && (returning[next] as Taken).place <= order.length) {
        order.push((returning[next++] as Taken).entry);
      }
      order.push(entry);
    }
    for (const { entry } of returning.slice(next)) {
      order.push(entry);
    }
    this.jobs.clear();
    order.forEach((entry) => this.jobs.set(entry.id, entry));
    for (const { entry } of taken) {
      this.bus.emit("job.added", { job: entry });
    }
    return taken.map(({ entry }) => entry);
  }

  update(id: string, changes: JobChanges): JobView {
    const { checksum, headers, cookies, userAgent, referrer, credentials, maxConnections, downloadLimit, category, ...fields } = changes;
    const isChangingOptions = [headers, cookies, userAgent, referrer, credentials].some((given) => given !== undefined);
    if (isChangingOptions) {
      checkKeychain(this.require(id), "save");
    }
    const request = updatedView(this.requests.get(id), { headers, cookies, userAgent, referrer, credentials });
    this.keepRequest(id, request);
    const limits = {
      ...(maxConnections === undefined ? {} : { maxConnections: maxConnections ?? undefined }),
      ...(downloadLimit === undefined ? {} : { downloadLimit: downloadLimit ?? undefined }),
    };
    const checksums = checksum === undefined ? {} : { checksums: withUser(this.require(id).checksums, checksum) };
    checkCategory(category, this.categories(), "category");
    const sorted = categoryChange(category, { ...this.require(id), ...(fields.name === undefined ? {} : { name: fields.name }) }, this.categories());
    return this.change(id, { ...fields, ...checksums, ...limits, ...sorted });
  }

  /** `job.update`: a name another download has in the folder, or a folder with `read-only` in its path, is refused as the engine refuses them: a new folder is checked before anything moves. */
  edit(id: string, changes: JobChanges): JobView {
    const current = this.require(id);
    checkUpdate(changes, current.input);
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
    const moving = new Set(targets.map((entry) => entry.id));
    placed(this.orderOf(), [...moving], params).forEach((id, position) => {
      const current = this.require(id);
      const queue = moving.has(id) ? (params.queue ?? current.queue) : current.queue;
      if (current.queue !== queue || current.position !== position) {
        this.change(id, { queue, position });
      }
    });
    return targets.map((entry) => this.require(entry.id));
  }

  /** Ids of every job, finished and failed ones too, by position: the engine's one sequence. */
  orderOf(): string[] {
    return this.all()
      .sort((left, right) => positionOf(left) - positionOf(right))
      .map((entry) => entry.id);
  }

  /** With discovery on, a link with "published" in it has a checksum file beside it. */
  probe(params: JobProbeParams, isDiscovering: boolean): ProbeResult {
    checkProbe(params.options, params.input);
    return probeOf(params.input, isDiscovering, params.options);
  }

  /** Puts the job to work now; the next tick runs it. */
  start(id: string, changes: Partial<JobView> = {}): JobView {
    this.starting.add(id);
    return this.change(id, { state: "queued", pausedReason: undefined, error: undefined, diskFull: undefined, retryAt: undefined, ...changes });
  }

  private keepRequest(id: string, request: RequestView | undefined): void {
    if (request === undefined) {
      this.requests.delete(id);
    } else {
      this.requests.set(id, request);
    }
  }

  private create(given: AddEntry, placement: Placement, plan: Planned): JobView {
    const { input } = given;
    const { queue, checksums } = placement;
    const probe = factsAtAdd(input);
    const id = `j${this.nextId++}`;
    const name = given.name ?? probe.suggestedName ?? input;
    const known = { ...(probe.size === undefined ? {} : { totalBytes: probe.size }), ...(probe.mime === undefined ? {} : { mime: probe.mime }), ...(checksums.length === 0 ? {} : { checksums }) };
    const limits = {
      ...(plan.maxConnections === undefined ? {} : { maxConnections: plan.maxConnections }),
      ...(plan.downloadLimit === undefined ? {} : { downloadLimit: plan.downloadLimit }),
    };
    const sorted = categoryFields(given.category, { name, mime: probe.mime }, this.categories());
    const { folder: directory, folderKept } = placement.directory === undefined ? this.folderFor(queue, sorted.category) : { folder: placement.directory, folderKept: undefined };
    const conflict = plan.conflict ?? "rename";
    const place = { ...(directory === undefined ? {} : { directory }), ...(folderKept === undefined ? {} : { folderKept }) };
    const entry: JobView = { id, queue, name, input, state: "queued", completedBytes: 0, createdAt: Math.floor(Date.now() / 1000), position: this.orderOf().length, conflict, ...known, ...limits, ...sorted, ...place };
    this.jobs.set(id, entry);
    this.keepRequest(id, plan.request);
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
