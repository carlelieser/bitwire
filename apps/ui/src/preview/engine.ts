// The fake engine: every method of the real one, answered from scenario data.
// `EngineMethods` is the generated client's own shape, so a method or a
// parameter the schema adds or changes fails the type check here.

import type { EngineApi, EngineStatus, FreeSpaceResult, JobsResult, QueueView, SettingsView } from "../engine/rpc.gen";
import { EventBus } from "./events";
import { FakeJobs } from "./fakeJobs";
import { FakeQueues } from "./fakeQueues";
import { FakeSettings } from "./fakeSettings";
import { FakeUndo } from "./fakeUndo";
import { refused } from "./refusals";
import type { Scenario } from "./scenario";
import { Simulation } from "./simulation";

export type EngineMethods = { [Name in keyof EngineApi]: EngineApi[Name] };

const VERSION = "0.1.0-preview";

/** A limit as the engine writes it, in the largest decimal unit that holds it exactly. */
function rateText(bytesPerSecond: number): string {
  const units: readonly (readonly [number, string])[] = [[1_000_000_000, "GB"], [1_000_000, "MB"], [1_000, "KB"]];
  const unit = units.find(([size]) => bytesPerSecond % size === 0);
  return unit === undefined ? `${bytesPerSecond}B` : `${bytesPerSecond / unit[0]}${unit[1]}`;
}
const MIN_RATE = 1_000;
const MAX_RATE = 100_000_000_000;
const VOLUME = "Macintosh HD";

export class FakeEngine implements EngineMethods {
  readonly bus = new EventBus();
  private readonly jobs: FakeJobs;
  private readonly queues: FakeQueues;
  private readonly settings: FakeSettings;
  private readonly simulation: Simulation;
  private readonly undo: FakeUndo;
  private readonly space: Scenario["space"];
  private readonly hadJobsAtStart: boolean;

  constructor(scenario: Scenario, now: number) {
    const sample = scenario.jobs(now);
    const queueList = scenario.queues();
    this.jobs = new FakeJobs(sample.jobs, this.bus, queueList.find((queue) => queue.isDefault)?.id ?? "");
    this.queues = new FakeQueues(queueList, this.bus, this.jobs);
    this.settings = new FakeSettings(scenario.settings(), this.bus);
    this.simulation = new Simulation(this.jobs, this.bus, sample);
    this.undo = new FakeUndo(this.jobs, scenario.undo);
    this.space = scenario.space;
    this.hadJobsAtStart = scenario.hasHadJobs;
  }

  /** One second passes; `now` is Unix seconds. */
  tick(now: number): void {
    this.simulation.tick(now);
  }

  engineStatus = async (): Promise<EngineStatus> => {
    const states = this.jobs.all().map((entry) => entry.state);
    const count = (wanted: string) => states.filter((state) => state === wanted).length;
    return { hasHadJobs: this.hadJobsAtStart || this.jobs.hasAdded() || states.length > 0, pausedJobs: count("paused"), queuedJobs: count("queued"), runningJobs: count("active"), version: VERSION };
  };

  enginePauseAll = async (): Promise<JobsResult> => ({ jobs: this.jobs.pause({}) });
  engineResumeAll = async (): Promise<JobsResult> => ({ jobs: this.jobs.resume({}, this.queues.isPaused.bind(this.queues)) });
  engineShutdown = async (): Promise<null> => null;
  engineSetLimits: EngineApi["engineSetLimits"] = async (params = {}) => {
    const download = params.download ?? undefined;
    if (download !== undefined && (download < MIN_RATE || download > MAX_RATE)) {
      throw refused({ kind: "invalid_input" }, `a speed limit of ${download} bytes per second is outside 1KB to 100GB per second`);
    }
    this.settings.patch({ "limits.download": download === undefined ? null : rateText(download) });
    return download === undefined ? {} : { download };
  };

  jobGet: EngineApi["jobGet"] = async (params) => this.jobs.get(params);
  jobList: EngineApi["jobList"] = async (params = {}) => this.jobs.list(params);
  jobProbe: EngineApi["jobProbe"] = async (params) => this.jobs.probe(params.input);
  jobAdd: EngineApi["jobAdd"] = async (params) => this.jobs.add(params);
  jobPause: EngineApi["jobPause"] = async (params = {}) => ({ jobs: this.jobs.pause(params) });
  jobResume: EngineApi["jobResume"] = async (params = {}) => ({ jobs: this.jobs.resume(params, (queue) => this.queues.isPaused(queue)) });
  jobRemove: EngineApi["jobRemove"] = async (params = {}) => this.undo.remove(params);
  jobRestore: EngineApi["jobRestore"] = async (params) => this.undo.restore(params);
  jobUpdate: EngineApi["jobUpdate"] = async ({ id, ...changes }) => this.jobs.edit(id, changes);
  jobRetry: EngineApi["jobRetry"] = async (params = {}) => ({ jobs: this.jobs.retry(params, params.isRestart === true) });
  jobRefreshSource: EngineApi["jobRefreshSource"] = async ({ id, input }) => this.jobs.update(id, { input });
  jobForget: EngineApi["jobForget"] = async (params = {}) => ({ removed: this.jobs.remove(this.jobs.select(params).map((entry) => entry.id)) });
  jobMove: EngineApi["jobMove"] = async (params = {}) => ({ jobs: this.jobs.move(params) });

  fsFreeSpace: EngineApi["fsFreeSpace"] = async () => this.freeSpace();

  queueList = async () => ({ queues: this.queues.list() });
  queueCreate: EngineApi["queueCreate"] = async (params) => this.queues.create(params);
  queueUpdate: EngineApi["queueUpdate"] = async (params) => this.queues.update(params);
  queueRemove: EngineApi["queueRemove"] = async ({ id }) => this.queues.remove(id);
  queuePause: EngineApi["queuePause"] = async ({ id }): Promise<QueueView> => this.queues.pause(id);
  queueResume: EngineApi["queueResume"] = async ({ id }): Promise<QueueView> => this.queues.resume(id);
  queueMove: EngineApi["queueMove"] = async (params) => ({ queues: this.queues.move(params) });

  settingsGet = async (): Promise<SettingsView> => this.settings.get();
  settingsPatch: EngineApi["settingsPatch"] = async (params = {}) => this.settings.patch(params);
  settingsReset: EngineApi["settingsReset"] = async (params = {}) => this.settings.reset(params.keys);

  eventsSubscribe: EngineApi["eventsSubscribe"] = async () => ({ subscription: 1 });
  eventsUnsubscribe: EngineApi["eventsUnsubscribe"] = async () => null;

  private freeSpace(): FreeSpaceResult {
    if (this.space.kind === "unreadable") {
      throw refused({ kind: "storage", storage: "other" }, "free_space failed: the volume could not be read");
    }
    return { freeBytes: this.space.freeBytes, volume: VOLUME };
  }
}
