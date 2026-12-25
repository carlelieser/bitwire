// The engine transport over the fake engine: the same promises and
// notifications the shell gives the real one.

import { LinkError } from "../engine/errors";
import { type EngineChange, type EngineInfo, type EngineNotification, type EngineTransport, type NotOpen, resyncOnReconnect, type StartFailure } from "../engine/transport";
import { MAIN_PLUGIN_METHODS } from "./pluginMethods";
import type { FakeEngine } from "./engine";
import { refused } from "./refusals";
import type { ConnectionPlan } from "./scenario";
import type { StartRefusal } from "./scenarioTypes";
import type { DefaultStart } from "../shell";

/** The name the shell gives a `config.toml` it sets aside. */
const SET_ASIDE = "config.toml.broken-2026-12-21";

/** Failed starts in a row, once a session ended, that the shell calls Start failed. */
const FAILED_STARTS = 3;

/** `starting`: no session ended since the last start, so a start that fails is Start failed at once. */
type Told = { kind: "starting" } | { kind: "stopped"; failedStarts: number } | StartFailure;

function toldOf(change: EngineChange): Told {
  if (change.kind === "stopped") {
    return { kind: "stopped", failedStarts: 0 };
  }
  return change.kind === "failed" ? change : { kind: "starting" };
}

export const ENGINE_INFO: EngineInfo = { engine: "0.1.0-preview", apiVersion: 1, dataDir: "/Users/preview/Library/Application Support/Bitwire", methods: MAIN_PLUGIN_METHODS, generation: 1 };

type Listener = (notification: EngineNotification) => void;
type Handler = (params?: unknown) => Promise<unknown>;

/** `job.add` is answered by `jobAdd`, as the generated client names it. */
export function handlerName(method: string): string {
  const [group = "", rest = ""] = method.split(".");
  return `${group}${rest.charAt(0).toUpperCase()}${rest.slice(1)}`;
}

export interface Timers {
  after: (run: () => void, ms: number) => void;
}

/** The most bytes one message holds, as the engine's `MAX_FRAME_LEN`. */
const MAX_FRAME_LEN = 16 * 1024 * 1024;
const ENCODER = new TextEncoder();

/** A call larger than one message is refused before it is sent, as the shell refuses it; the connection stays. */
function checkSize(method: string, params: unknown): void {
  const bytes = ENCODER.encode(JSON.stringify({ jsonrpc: "2.0", id: 1, method, params })).length;
  if (bytes > MAX_FRAME_LEN) {
    throw new LinkError({ kind: "tooLarge", bytes, limit: MAX_FRAME_LEN });
  }
}

const REAL_TIMERS: Timers = { after: (run, ms) => void setTimeout(run, ms) };

/** The changes a `holdsChanges` plan keeps unanswered until the connection drops; reads are answered, so the windows still load. */
const HELD: ReadonlySet<string> = new Set(["job.add", "job.pause", "job.resume", "job.retry", "job.remove", "job.move", "queue.remove", "settings.patch", "settings.reset"]);

export class FakeTransport implements EngineTransport {
  private readonly engine: FakeEngine;
  private readonly plan: ConnectionPlan;
  private readonly timers: Timers;
  private readonly watchers = new Set<(change: EngineChange) => void>();
  private isUp = false;
  private attempts = 0;
  /** Starts tried, restarts included. */
  private starts = 0;
  /** What every window was last told, as the shell keeps it. */
  private told: Told = { kind: "starting" };
  /** Each connection the fake opens is the next, as the shell numbers them. */
  private connections = 0;
  /** Changes waiting unanswered, rejected when the connection drops (`holdsChanges`). */
  private readonly held = new Set<(error: LinkError) => void>();
  /** The changes a `holdsChanges` plan has been sent, which it answers the first `answersFirst` of. */
  private changes = 0;

  constructor(engine: FakeEngine, plan: ConnectionPlan, timers: Timers = REAL_TIMERS) {
    this.engine = engine;
    this.plan = plan;
    this.timers = timers;
  }

  /** Every window of the app shares this one, as they share the shell: a window joining while Start failed is told it, and no start is tried (#433). */
  async connect(): Promise<EngineInfo> {
    if (this.isUp) {
      return this.info();
    }
    if (this.told.kind === "failed") {
      throw this.told;
    }
    const isReconnect = this.connections > 0;
    const info = this.start();
    if (isReconnect) {
      // As the shell tells every window of each session it opens, so what they read is read again (A-130); the first is the asking window's own.
      this.announce({ kind: "connected", info });
    }
    return info;
  }

  async restart(): Promise<EngineInfo> {
    if (this.plan.kind === "up" && this.plan.stopFails === true) {
      // As the shell does when the stop fails: the session is kept and told again (A-5).
      this.announce({ kind: "restarting" });
      this.announce({ kind: "connected", info: this.info() });
      throw { cause: "The engine didn't stop in time.", reason: "notStopped" };
    }
    this.isUp = false;
    this.announce({ kind: "restarting" });
    this.attempts = 0;
    // The shell's start takes time: the windows see Restarting engine… before it answers.
    await Promise.resolve();
    const info = this.start(this.plan.kind === "up" ? this.plan.restartRefused : undefined);
    this.announce({ kind: "connected", info });
    return info;
  }

  /** As the shell's guard (#462): nothing while a session is open or once the failed start seen is no longer what every window was told; else a start without `config.toml`, which the engine makes. */
  async startWithDefaultSettings(seenGeneration: number): Promise<DefaultStart> {
    if (this.plan.kind === "refused" && this.plan.startedElsewhere === true && !this.isUp) {
      this.announce({ kind: "connected", info: this.open() });
    }
    if (this.isUp) {
      return { kind: "skipped", reason: "connected" };
    }
    if (this.told.kind !== "failed" || this.told.generation !== seenGeneration) {
      return { kind: "skipped", reason: "newerRefusal" };
    }
    this.announce({ kind: "restarting" });
    this.announce({ kind: "connected", info: this.open() });
    return { kind: "started", savedAs: SET_ASIDE };
  }

  /** A start, as the shell's: one refused is Start failed, told to every window, unless a session ended and fewer than three starts have failed since. */
  private start(refusal = this.refusal()): EngineInfo {
    this.attempts += 1;
    const refused = refusal ?? this.notRunning();
    if (refused !== undefined) {
      this.starts += 1;
      throw this.failedStart(refused);
    }
    return this.open();
  }

  /** The engine made: the next connection opens. */
  private open(): EngineInfo {
    this.starts += 1;
    this.connections += 1;
    this.isUp = true;
    if (this.plan.kind === "drops" && this.attempts === 1) {
      this.timers.after(() => this.drop(), this.plan.afterMs);
    }
    return this.info();
  }

  private refusal(): StartRefusal | undefined {
    const isStarting = this.plan.kind === "refused" && this.plan.startsOn !== undefined && this.starts + 1 >= this.plan.startsOn;
    if (this.plan.kind !== "refused" || isStarting) {
      return undefined;
    }
    const { cause, reason, endedBy, hasCrashReport } = this.plan;
    return { cause, reason, ...(endedBy === undefined ? {} : { endedBy, hasCrashReport }) };
  }

  private notRunning(): StartRefusal | undefined {
    return this.attempts > 1 && !this.isRecovered() ? { cause: "The engine is not running." } : undefined;
  }

  private failedStart(refusal: StartRefusal): NotOpen {
    if (this.told.kind === "stopped" && this.told.failedStarts + 1 < FAILED_STARTS) {
      this.told = { kind: "stopped", failedStarts: this.told.failedStarts + 1 };
      return { kind: "stopped", generation: this.connections };
    }
    const failed: StartFailure = { kind: "failed", ...refusal, generation: this.connections };
    this.announce(failed);
    return failed;
  }

  private info(): EngineInfo {
    return { ...ENGINE_INFO, methods: this.engine.methods, generation: this.connections };
  }

  watch(listener: (change: EngineChange) => void): () => void {
    this.watchers.add(listener);
    return () => void this.watchers.delete(listener);
  }

  async call(method: string, params?: unknown): Promise<unknown> {
    if (!this.isUp) {
      throw new LinkError({ kind: "notConnected" }, { generation: this.connections, isStale: false });
    }
    if (method.startsWith("plugin.") && !this.engine.methods.includes(method)) {
      throw refused({ kind: "method_not_found" }, `unknown method ${method}`);
    }
    const handler = Reflect.get(this.engine, handlerName(method)) as Handler | undefined;
    if (typeof handler !== "function") {
      throw refused({ kind: "method_not_found" }, `unknown method ${method}`);
    }
    checkSize(method, params);
    if (this.isHeld(method)) {
      return new Promise((_, reject) => this.held.add(reject));
    }
    return handler.call(this.engine, params);
  }

  generation(): number {
    return this.connections;
  }

  listen(listener: Listener): () => void {
    const stops = [this.engine.bus.listen(listener), resyncOnReconnect((heard) => this.watch(heard), listener)];
    return () => stops.forEach((stop) => stop());
  }

  /** Whether a `holdsChanges` plan keeps `method` unanswered: every change, or those after the first `answersFirst` it answers. */
  private isHeld(method: string): boolean {
    if (this.plan.kind !== "drops" || this.plan.holdsChanges !== true || !HELD.has(method)) {
      return false;
    }
    this.changes += 1;
    return this.changes > (this.plan.answersFirst ?? 0);
  }

  private isRecovered(): boolean {
    return this.plan.kind === "drops" && this.plan.recoversOn !== undefined && this.attempts - 1 >= this.plan.recoversOn;
  }

  private drop(): void {
    this.isUp = false;
    // As the shell does: the calls out on the connection are rejected before its end is announced.
    const lost = new LinkError({ kind: "closed", cause: "the engine closed the connection", outcome: "unknown" }, { generation: this.connections, isStale: false });
    this.held.forEach((reject) => reject(lost));
    this.held.clear();
    this.announce({ kind: "stopped" });
  }

  private announce(change: EngineChange): void {
    this.told = toldOf(change);
    for (const watcher of [...this.watchers]) {
      watcher(change);
    }
  }
}
