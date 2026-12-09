// Generated from api/bitwire-rpc.json by `pnpm gen:rpc`; do not edit.

export interface RpcCaller {
  call(method: string, params?: unknown): Promise<unknown>;
}

/**
 * Options shared by every input of one `job.add`.
 */
export interface AddOptions {
  /**
   * Absolute folder for the files; defaults to the queue's, then `storage.default_dir`.
   */
  directory?: string;
  /**
   * Queue id; defaults to the default queue.
   */
  queue?: string;
}

/**
 * `engine.status`.
 */
export interface EngineStatus {
  pausedJobs: number;
  queuedJobs: number;
  /**
   * Jobs holding a queue slot: starting, active, waiting, and finishing.
   */
  runningJobs: number;
  version: string;
}

export interface JobErrorView {
  /**
   * A job error kind such as `network` or `link_expired` (ARCHITECTURE §9.3).
   */
  kind: string;
}

/**
 * `job.added` and `job.updated`.
 */
export interface JobEvent {
  job: JobView;
  seq: number;
}

export interface JobProgress {
  bytesPerSecond: number;
  completedBytes: number;
  id: string;
  totalBytes?: number;
}

/**
 * `job.removed`.
 */
export interface JobRemovedEvent {
  id: string;
  seq: number;
}

/**
 * A job's state on the wire.
 */
export type JobState = "queued" | "starting" | "resolving" | "active" | "waiting" | "verifying" | "post_processing" | "complete" | "failed" | "paused";

/**
 * `job.state`.
 */
export interface JobStateEvent {
  id: string;
  /**
   * The job after the change, so clients need no follow-up `job.get`.
   */
  job: JobView;
  previous: JobState;
  seq: number;
}

/**
 * A job as clients see it.
 */
export interface JobView {
  completedAt?: number;
  completedBytes: number;
  /**
   * Unix seconds.
   */
  createdAt: number;
  /**
   * The folder its files go to, fixed when the job was added.
   */
  directory?: string;
  /**
   * Set when `state` is `failed`.
   */
  error?: JobErrorView;
  /**
   * ULID.
   */
  id: string;
  /**
   * The URL, magnet link, or file the job was added with.
   */
  input: string;
  name: string;
  /**
   * Set when `state` is `paused`.
   */
  pausedReason?: PausedReason;
  queue: string;
  state: JobState;
  totalBytes?: number;
}

/**
 * Results that list jobs: `job.add`, `job.pause`, `job.resume`, `job.move`.
 */
export interface JobsResult {
  jobs: JobView[];
}

export interface ListResult {
  jobs: JobView[];
  /**
   * Absent on the last page.
   */
  nextCursor?: string;
}

/**
 * Why a job is paused.
 */
export type PausedReason = "disk_full" | "adapter_disabled" | "user" | "all" | "queue" | "input_required";

/**
 * How much a part reserves up front (`storage.preallocate`).
 */
export type Preallocate = "auto" | "full" | "none";

export interface ProbeResult {
  /**
   * Whether the download can resume and run segmented.
   */
  hasRanges: boolean;
  mime?: string;
  size?: number;
  suggestedName?: string;
}

/**
 * `job.progress`: jobs that moved since the last one, coalesced per
 * subscriber every 250 ms.
 */
export interface ProgressEvent {
  jobs: JobProgress[];
  seq: number;
}

/**
 * The `queue.changed` notification; `queue` is absent once it is removed.
 */
export interface QueueChangedEvent {
  id: string;
  queue?: QueueView;
  seq: number;
}

/**
 * `queue.list`: the default queue first, then the others oldest first.
 */
export interface QueueListResult {
  queues: QueueView[];
}

/**
 * A queue as clients see it.
 */
export interface QueueView {
  /**
   * Folder for jobs added without one; absent uses `storage.default_dir`.
   */
  directory?: string;
  /**
   * ULID.
   */
  id: string;
  /**
   * The default queue, which cannot be removed.
   */
  isDefault: boolean;
  isPaused: boolean;
  /**
   * Jobs it runs at once.
   */
  maxActive: number;
  name: string;
}

export interface RemoveResult {
  removed: string[];
}

/**
 * `events.resync`: events were dropped; re-fetch with `job.list`.
 */
export interface ResyncEvent {
  seq: number;
}

/**
 * The `settings.changed` notification.
 */
export interface SettingsChangedEvent {
  seq: number;
  settings: SettingsView;
}

/**
 * Every engine setting in effect; also the `settings.changed` payload.
 */
export interface SettingsView {
  "connections.min_segment": string;
  "connections.per_job": number;
  "retry.base": string;
  "retry.cap": string;
  "retry.max_attempts": number;
  "storage.default_dir": string;
  "storage.preallocate": Preallocate;
}

export interface SubscribeResult {
  subscription: number;
}

/**
 * `job.get` params.
 */
export interface JobGetParams {
  id: string;
}

/**
 * `job.list` params.
 */
export interface JobListParams {
  /**
   * `nextCursor` from the previous page.
   */
  cursor?: string;
  /**
   * 1 to 1,000; defaults to 100.
   */
  limit?: number;
  /**
   * Only jobs whose name or URL has a word starting with every word of this.
   */
  query?: string;
}

/**
 * `job.probe` params.
 */
export interface JobProbeParams {
  input: string;
}

/**
 * `job.add` params.
 */
export interface JobAddParams {
  /**
   * URLs, magnet links, or absolute file paths; one job each.
   */
  inputs: string[];
  options?: AddOptions;
}

/**
 * `job.pause` params.
 */
export interface JobPauseParams {
  ids: string[];
}

/**
 * `job.resume` params.
 */
export interface JobResumeParams {
  ids: string[];
}

/**
 * `job.remove` params.
 */
export interface JobRemoveParams {
  ids: string[];
}

/**
 * `job.move` params.
 */
export interface JobMoveParams {
  ids: string[];
  queue: string;
}

/**
 * `queue.create` params.
 */
export interface QueueCreateParams {
  /**
   * Absolute folder.
   */
  directory?: string;
  /**
   * 1 to 32.
   */
  maxActive: number;
  /**
   * 1 to 64 characters, unlike any other queue's name.
   */
  name: string;
}

/**
 * `queue.update` params.
 */
export interface QueueUpdateParams {
  /**
   * An absolute folder, or `null` to use `storage.default_dir`.
   */
  directory?: string;
  id: string;
  maxActive?: number;
  name?: string;
}

/**
 * `queue.remove` params.
 */
export interface QueueRemoveParams {
  id: string;
}

/**
 * `queue.pause` params.
 */
export interface QueuePauseParams {
  id: string;
}

/**
 * `queue.resume` params.
 */
export interface QueueResumeParams {
  id: string;
}

/**
 * `settings.patch` params.
 */
export interface SettingsPatchParams {
  "connections.min_segment"?: string;
  "connections.per_job"?: number;
  "retry.base"?: string;
  "retry.cap"?: string;
  "retry.max_attempts"?: number;
  "storage.default_dir"?: string;
  "storage.preallocate"?: Preallocate;
}

/**
 * `events.subscribe` params.
 */
export interface EventsSubscribeParams {
  /**
   * Event names to receive; all of them when absent. `events.resync` is
   * always delivered.
   */
  kinds?: string[];
}

/**
 * `events.unsubscribe` params.
 */
export interface EventsUnsubscribeParams {
  subscription: number;
}

/** Notifications pushed after `events.subscribe`, by name. */
export interface EngineEvents {
  "job.added": JobEvent;
  "job.updated": JobEvent;
  "job.removed": JobRemovedEvent;
  "job.state": JobStateEvent;
  "job.progress": ProgressEvent;
  "queue.changed": QueueChangedEvent;
  "settings.changed": SettingsChangedEvent;
  "events.resync": ResyncEvent;
}

/** One typed method per engine call. */
export class EngineApi {
  private readonly caller: RpcCaller;

  constructor(caller: RpcCaller) {
    this.caller = caller;
  }

  /**
   * Engine version and job counts.
   */
  engineStatus(): Promise<EngineStatus> {
    return this.caller.call("engine.status") as Promise<EngineStatus>;
  }

  /**
   * One job.
   */
  jobGet(params: JobGetParams): Promise<JobView> {
    return this.caller.call("job.get", params) as Promise<JobView>;
  }

  /**
   * Jobs oldest first, a page at a time.
   */
  jobList(params: JobListParams = {}): Promise<ListResult> {
    return this.caller.call("job.list", params) as Promise<ListResult>;
  }

  /**
   * What a download would be, without adding it.
   */
  jobProbe(params: JobProbeParams): Promise<ProbeResult> {
    return this.caller.call("job.probe", params) as Promise<ProbeResult>;
  }

  /**
   * Adds one job per input; adds none if any input is refused.
   */
  jobAdd(params: JobAddParams): Promise<JobsResult> {
    return this.caller.call("job.add", params) as Promise<JobsResult>;
  }

  /**
   * Pauses jobs.
   */
  jobPause(params: JobPauseParams): Promise<JobsResult> {
    return this.caller.call("job.pause", params) as Promise<JobsResult>;
  }

  /**
   * Queues paused or failed jobs again.
   */
  jobResume(params: JobResumeParams): Promise<JobsResult> {
    return this.caller.call("job.resume", params) as Promise<JobsResult>;
  }

  /**
   * Removes jobs and their partial files.
   */
  jobRemove(params: JobRemoveParams): Promise<RemoveResult> {
    return this.caller.call("job.remove", params) as Promise<RemoveResult>;
  }

  /**
   * Moves jobs to another queue; moves none if an id is unknown.
   */
  jobMove(params: JobMoveParams): Promise<JobsResult> {
    return this.caller.call("job.move", params) as Promise<JobsResult>;
  }

  /**
   * Every queue, the default first.
   */
  queueList(): Promise<QueueListResult> {
    return this.caller.call("queue.list") as Promise<QueueListResult>;
  }

  /**
   * Creates a queue.
   */
  queueCreate(params: QueueCreateParams): Promise<QueueView> {
    return this.caller.call("queue.create", params) as Promise<QueueView>;
  }

  /**
   * Renames a queue or changes its limit or folder.
   */
  queueUpdate(params: QueueUpdateParams): Promise<QueueView> {
    return this.caller.call("queue.update", params) as Promise<QueueView>;
  }

  /**
   * Removes a queue after moving its jobs to the default queue.
   */
  queueRemove(params: QueueRemoveParams): Promise<null> {
    return this.caller.call("queue.remove", params) as Promise<null>;
  }

  /**
   * Holds a queue and pauses its unfinished jobs.
   */
  queuePause(params: QueuePauseParams): Promise<QueueView> {
    return this.caller.call("queue.pause", params) as Promise<QueueView>;
  }

  /**
   * Releases a queue and queues again the jobs queue.pause paused.
   */
  queueResume(params: QueueResumeParams): Promise<QueueView> {
    return this.caller.call("queue.resume", params) as Promise<QueueView>;
  }

  /**
   * Every engine setting in effect.
   */
  settingsGet(): Promise<SettingsView> {
    return this.caller.call("settings.get") as Promise<SettingsView>;
  }

  /**
   * Changes the given settings; one invalid value changes none.
   */
  settingsPatch(params: SettingsPatchParams = {}): Promise<SettingsView> {
    return this.caller.call("settings.patch", params) as Promise<SettingsView>;
  }

  /**
   * Starts pushing event notifications.
   */
  eventsSubscribe(params: EventsSubscribeParams = {}): Promise<SubscribeResult> {
    return this.caller.call("events.subscribe", params) as Promise<SubscribeResult>;
  }

  /**
   * Stops a subscription.
   */
  eventsUnsubscribe(params: EventsUnsubscribeParams): Promise<null> {
    return this.caller.call("events.unsubscribe", params) as Promise<null>;
  }
}
