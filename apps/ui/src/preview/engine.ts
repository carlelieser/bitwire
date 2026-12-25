// The fake engine: every method of the real one, answered from scenario data.
// `EngineMethods` is the generated client's own shape, so a method or a
// parameter the schema adds or changes fails the type check here.

import type { EngineApi, EngineStatus, FreeSpaceResult, HelloResult, JobErrorView, JobListParams, JobsResult, JobView, PreviewInput, QueueView, SettingsView } from "../engine/rpc.gen";
import { itemsOf } from "../categories/list";
import { categoryFolder } from "../category/match";
import { categoryFields } from "./categories";
import { EventBus } from "./events";
import { checkPluginValues, probePlugins } from "./fakeAddPlugins";
import { removeResult, skippedAmong, skipsOf } from "./fakeBulk";
import { type ClockWatch, countExpired } from "./fakeHistory";
import { FakeJobs } from "./fakeJobs";
import type { Selection } from "./fakeJobTypes";
import { checkedRate, parsedRate, rateText } from "./fakeLimits";
import { type Listing, LISTING, jobsResult } from "./fakeListing";
import { FakeLogs } from "./fakeLog";
import { SlowRequestReads, checkMoved } from "./fakeRequest";
import { SlowSearch } from "./fakeSearch";
import { checkTorrents } from "./fakeTorrents";
import { FakeQueues } from "./fakeQueues";
import { FakeSettings } from "./fakeSettings";
import { FakeSignIns } from "./fakeSignIn";
import { isSignInRequest } from "../signin/ask";
import { FakeUndo } from "./fakeUndo";
import { checkDuplicates, failCheck } from "./fakeDuplicates";
import { jobCounts } from "./fakeCounts";
import { previewNames } from "./fakeNames";
import { fakeEnginePlugins } from "./fakeEnginePlugins";
import { pluginEngineMethods } from "./fakePluginEngine";
import { FakePlugins } from "./fakePlugins";
import { MAIN_PLUGIN_METHODS } from "./pluginMethods";
import { type Placed, sortedOrKept } from "./fakePaths";
import { probeWaitMs } from "./probes";
import { failFirstReads } from "./failedReads";
import { refused } from "./refusals";
import type { Scenario } from "./scenario";
import { Simulation } from "./simulation";
import { PREVIEW_ONLY_MARKER } from "./marker";

export type EngineMethods = { [Name in keyof EngineApi]: EngineApi[Name] };

const VERSION = "0.1.0-preview";

const VOLUME = "Macintosh HD";

export class FakeEngine implements EngineMethods {
  /** Carried by every fake engine, so a release build that bundles one holds the marker and fails (`vite.config.ts`). */
  readonly origin = PREVIEW_ONLY_MARKER;
  readonly bus = new EventBus();
  private readonly jobs: FakeJobs;
  private readonly signIns = new FakeSignIns();
  private readonly logs: FakeLogs;
  private readonly slowRequests: SlowRequestReads;
  private readonly slowSearch: SlowSearch;
  private readonly queues: FakeQueues;
  private readonly settings: FakeSettings;
  /** Whether the scenario's engine runs plugins, so probe answers name them and adds check their values. */
  private readonly hasPlugins: boolean;
  /** What `api.hello` lists. */
  readonly methods: readonly string[];
  private readonly simulation: Simulation;
  private readonly undo: FakeUndo;
  private readonly space: Scenario["space"];
  private readonly hadJobsAtStart: boolean;
  private now: number;
  private readonly probeMs: number | undefined;
  private readonly pluginSignIns: ReadonlySet<string>;
  private readonly listing: Listing;
  private readonly clockWatch: ClockWatch | undefined;
  private readonly duplicateCheck: Scenario["duplicateCheck"];
  private duplicateChecks = 0;

  constructor(scenario: Scenario, now: number) {
    const sample = scenario.jobs(now);
    this.hasPlugins = scenario.hasPlugins === true;
    this.methods = scenario.pluginMethods ?? MAIN_PLUGIN_METHODS;
    if (scenario.hasEnginePlugins === true) {
      Object.assign(this, pluginEngineMethods(new FakePlugins(), this.bus));
    }
    this.pluginSignIns = new Set(sample.pluginSignIns ?? []);
    const queueList = scenario.queues();
    this.jobs = new FakeJobs(sample.jobs, this.bus, queueList.find((queue) => queue.isDefault)?.id ?? "");
    this.jobs.seedRequests(sample.requests ?? new Map());
    this.slowRequests = new SlowRequestReads(sample.slowRequests);
    this.slowSearch = new SlowSearch(sample.slowSearch, sample.pagedSearch);
    this.logs = new FakeLogs(sample, (id) => this.jobs.all().find((entry) => entry.id === id));
    this.queues = new FakeQueues(queueList, this.bus, this.jobs);
    this.settings = new FakeSettings(scenario.settings(), this.bus);
    const retired = new Set(scenario.retiredCategories ?? []);
    const categories = () => {
      const view = this.settings.get();
      return [...view["categories.user"], ...view["categories.builtin"]];
    };
    this.jobs.categories = () => categories().filter((category) => !retired.has(category.id));
    this.jobs.folderFor = (queue, category) => sortedOrKept(this.categoryFolder(queue, category), category, this.settings.get()["storage.default_dir"]);
    this.simulation = new Simulation(this.jobs, this.bus, sample);
    this.listing = scenario.listing ?? LISTING;
    this.undo = new FakeUndo(this.jobs, scenario.undo, this.listing);
    this.space = scenario.space;
    this.hadJobsAtStart = scenario.hasHadJobs;
    this.now = now;
    this.probeMs = scenario.probeMs;
    this.clockWatch = scenario.clockWatch;
    failFirstReads(this, scenario.failedReads);
    this.duplicateCheck = scenario.duplicateCheck;
  }

  /** Waits as long as the scenario says a probe takes, and as the engine waits for a busy host's connections. */
  private probeTime(input: string): Promise<void> {
    const delay = (this.probeMs ?? 0) + probeWaitMs(input);
    return delay === 0 ? Promise.resolve() : new Promise((done) => setTimeout(done, delay));
  }

  /** A retried job the server asks again for a sign-in fails before it runs. */
  private answerSignIns(): void {
    for (const [id, error] of this.signIns.takeFailures()) {
      this.jobs.starting.delete(id);
      this.jobs.change(id, { state: "failed", error });
    }
  }

  /** One second passes; `now` is Unix seconds. */
  tick(now: number): void {
    this.now = now;
    this.answerSignIns();
    this.simulation.tick(now);
    this.logs.tick(now);
  }

  apiHello = async (): Promise<HelloResult> => ({ version: 1, engine: VERSION, scope: "admin", methods: [...this.methods] });

  engineStatus = async (): Promise<EngineStatus> => {
    const states = this.jobs.all().map((entry) => entry.state);
    const count = (wanted: string) => states.filter((state) => state === wanted).length;
    return { hasHadJobs: this.hadJobsAtStart || this.jobs.hasAdded() || states.length > 0, pausedJobs: count("paused"), queuedJobs: count("queued"), runningJobs: count("active"), version: VERSION };
  };

  enginePauseAll = async (): Promise<JobsResult> => this.changed({}, this.jobs.pause({}));
  engineResumeAll = async (): Promise<JobsResult> => this.changed({}, this.jobs.resume({}, this.queues.isPaused.bind(this.queues)));
  engineShutdown = async (): Promise<null> => null;
  private readonly plugins = fakeEnginePlugins(() => this.settings.get()["plugins.allow_sideload"]);
  pluginList = this.plugins.pluginList;
  pluginInspect = this.plugins.pluginInspect;
  pluginInstall = this.plugins.pluginInstall;
  pluginUninstall = this.plugins.pluginUninstall;
  pluginEnable = this.plugins.pluginEnable;
  pluginDisable = this.plugins.pluginDisable;
  pluginGrant = this.plugins.pluginGrant;
  pluginRevoke = this.plugins.pluginRevoke;
  pluginLogs = this.plugins.pluginLogs;
  engineSetLimits: EngineApi["engineSetLimits"] = async (params = {}) => {
    if (params.download !== undefined) {
      const download = params.download === null ? null : rateText(checkedRate(params.download, "download"));
      this.settings.patch({ "limits.download": download });
    }
    const limit = this.settings.get()["limits.download"];
    return limit === undefined ? {} : { download: parsedRate(limit, "download") };
  };

  jobGet: EngineApi["jobGet"] = async (params) => {
    if (params.include?.includes("request")) {
      await this.slowRequests.ready(params.id);
    }
    const job = this.jobs.get(params);
    if (!params.include?.includes("log")) {
      return job;
    }
    await this.logs.ready(job.id);
    return { ...job, log: this.logs.get(job, params.logAfter) };
  };

  /** For the preview's console: logs that could not be read answer from now on. */
  repairLogs(): void {
    this.logs.repair();
  }
  /** For the preview's console: the failed job named `name` reports that its server now asks under another realm, as a changed server would. */
  askAgain(name: string): void {
    const entry = this.jobs.all().find((each) => each.name === name);
    const challenge = entry?.error?.challenge;
    if (entry?.error !== undefined && challenge !== undefined) {
      this.jobs.change(entry.id, { error: { ...entry.error, challenge: { ...challenge, realm: `${challenge.realm ?? "Files"} (changed)` } } });
    }
  }
  /** The `job.list` calls that carried a query, newest last, to see in a preview how often a search reads; read as `bitwirePreview.engine.queryReads`. */
  readonly queryReads: JobListParams[] = [];

  jobList: EngineApi["jobList"] = async (params = {}) => {
    if (params.query !== undefined) {
      this.queryReads.push(params);
    }
    await this.slowSearch.ready(params.query);
    return this.jobs.list(params);
  };
  jobCounts: EngineApi["jobCounts"] = async () => {
    return jobCounts(this.jobs.all());
  };
  jobCheckDuplicates: EngineApi["jobCheckDuplicates"] = async (params) => {
    this.duplicateChecks += 1;
    failCheck(this.duplicateCheck, this.duplicateChecks);
    return checkDuplicates(this.jobs.all(), params);
  };
  jobProbe: EngineApi["jobProbe"] = async (params) => {
    await this.probeTime(params.input);
    const probe = this.jobs.probe(params, this.settings.get()["checksum.sidecar_discovery"]);
    return this.hasPlugins ? { ...probe, ...probePlugins(params.input) } : probe;
  };
  jobAdd: EngineApi["jobAdd"] = async (params) => {
    if (this.hasPlugins) {
      checkPluginValues(params, this.jobs.defaultQueue);
    }
    checkTorrents(params.inputs);
    return this.jobs.add(params, this.settings.get()["storage.conflict"]);
  };
  jobPreviewNames: EngineApi["jobPreviewNames"] = async (params) => {
    const given = params.options?.directory;
    const placeOf = (row: PreviewInput): Placed => (given === undefined ? this.previewPlace(params.options?.queue ?? this.jobs.defaultQueue, row) : { folder: given });
    return previewNames(this.jobs.all(), params, { policy: this.settings.get()["storage.conflict"], placeOf });
  };
  jobPause: EngineApi["jobPause"] = async (params = {}) => this.changed(params, this.jobs.pause(params));
  jobResume: EngineApi["jobResume"] = async (params = {}) => this.changed(params, this.jobs.resume(params, (queue) => this.queues.isPaused(queue)));
  jobRemove: EngineApi["jobRemove"] = async (params = {}) => this.undo.remove(params);
  jobRestore: EngineApi["jobRestore"] = async (params) => this.undo.restore(params);
  jobUpdate: EngineApi["jobUpdate"] = async ({ id, ...changes }) => {
    const updated = this.jobs.edit(id, changes);
    this.signIns.keep(id, changes.credentials);
    return updated;
  };
  jobRetry: EngineApi["jobRetry"] = async (params = {}) => {
    this.signIns.checkRetry(this.jobs.select(params));
    for (const entry of this.jobs.select(params).filter((each) => each.state === "failed" && isSignInRequest(each.error) && !this.pluginSignIns.has(each.id))) {
      this.signIns.attempt(entry.id, entry.error as JobErrorView, entry.input);
    }
    return this.changed(params, this.jobs.retry(params, params.isRestart === true));
  };
  /** A link on another origin is refused while the job holds secrets, as the engine refuses it. */
  jobRefreshSource: EngineApi["jobRefreshSource"] = async ({ id, input }) => {
    const job = this.jobs.get({ id, include: ["request"] });
    checkMoved(job.request, job.input, input);
    return this.jobs.update(id, { input });
  };
  jobForget: EngineApi["jobForget"] = async (params = {}) => {
    const removed = this.jobs.remove(this.jobs.select(params).map((entry) => entry.id));
    const ids = new Set(removed);
    return removeResult(removed, skipsOf(params, (id) => (ids.has(id) ? undefined : "gone")), this.listing);
  };
  jobMove: EngineApi["jobMove"] = async (params = {}) => this.changed(params, this.jobs.move(params));
  /** What a command on `selection` that changed `jobs` answers, with the jobs it skipped. */
  private changed(selection: Selection, jobs: JobView[]): JobsResult {
    return { ...jobsResult(jobs, this.listing), ...skippedAmong(selection, jobs, this.existing()) };
  }
  /** Whether a job has the id, as the jobs are now. */
  private existing(): (id: string) => boolean {
    const ids = new Set(this.jobs.all().map((entry) => entry.id));
    return (id) => ids.has(id);
  }

  fsFreeSpace: EngineApi["fsFreeSpace"] = async () => this.freeSpace();

  queueList = async () => ({ queues: this.queues.list() });
  queueCreate: EngineApi["queueCreate"] = async (params) => this.queues.create(params);
  queueUpdate: EngineApi["queueUpdate"] = async (params) => this.queues.update(params);
  queueRemove: EngineApi["queueRemove"] = async ({ id }) => this.queues.remove(id);
  queuePause: EngineApi["queuePause"] = async ({ id }): Promise<QueueView> => this.queues.pause(id);
  queueResume: EngineApi["queueResume"] = async ({ id }): Promise<QueueView> => this.queues.resume(id);
  queueMove: EngineApi["queueMove"] = async (params) => ({ queues: this.queues.move(params) });

  settingsGet = async (): Promise<SettingsView> => this.settings.get();
  settingsPatch: EngineApi["settingsPatch"] = async (params = {}) => this.regainCategories(this.settings.patch(params));
  settingsReset: EngineApi["settingsReset"] = async (params = {}) => this.regainCategories(this.settings.reset(params.keys));
  proxySetPassword: EngineApi["proxySetPassword"] = async ({ password }) => this.settings.savePassword(password);
  proxyClearPassword: EngineApi["proxyClearPassword"] = async () => this.settings.clearPassword();

  historyCountExpired: EngineApi["historyCountExpired"] = async ({ retention }) => countExpired(this.jobs.all(), retention, this.now, this.clockWatch);

  eventsSubscribe: EngineApi["eventsSubscribe"] = async () => ({ subscription: 1 });
  eventsUnsubscribe: EngineApi["eventsUnsubscribe"] = async () => null;

  /** Hands each job whose category is gone back to the rules, as the engine does when a category is removed; answers `view`. */
  private regainCategories(view: SettingsView): SettingsView {
    const categories = this.jobs.categories();
    const isGone = (entry: JobView) => !categories.some((category) => category.id === entry.category);
    for (const entry of this.jobs.all().filter(isGone)) {
      this.jobs.change(entry.id, categoryFields(undefined, entry, categories));
    }
    return view;
  }

  /** Where a previewed row goes, as an add would place it: by its category, from its own, else its name and the type its probe found. */
  private previewPlace(queue: string, row: PreviewInput): Placed {
    const name = row.name ?? row.suggestedName ?? "";
    const { category } = categoryFields(row.category, { name, mime: row.mime }, this.jobs.categories());
    return sortedOrKept(this.categoryFolder(queue, category), category);
  }

  /** The folder a job added with none goes to: its category's while sorting is on and its queue has no folder of its own. */
  private categoryFolder(queue: string, category: string): string | undefined {
    const view = this.settings.get();
    const hasQueueFolder = this.queues.list().some((entry) => entry.id === queue && entry.directory !== undefined);
    if (!view["storage.sort_by_category"] || hasQueueFolder) {
      return undefined;
    }
    return categoryFolder(category, itemsOf(view["categories.builtin"], view["categories.user"]), view["storage.default_dir"]);
  }

  private freeSpace(): FreeSpaceResult {
    if (this.space.kind === "unreadable") {
      throw refused({ kind: "storage", storage: "other" }, "free_space failed: the volume could not be read");
    }
    return { freeBytes: this.space.freeBytes, volume: VOLUME };
  }
}
