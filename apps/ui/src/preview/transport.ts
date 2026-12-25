// The engine transport over the fake engine: the same promises and
// notifications the shell gives the real one.

import { LinkError } from "../engine/errors";
import { type EngineChange, type EngineInfo, type EngineNotification, type EngineTransport, resyncOnReconnect } from "../engine/transport";
import { MAIN_PLUGIN_METHODS } from "./pluginMethods";
import type { FakeEngine } from "./engine";
import { refused } from "./refusals";
import type { ConnectionPlan } from "./scenario";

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
const HELD: ReadonlySet<string> = new Set(["job.add", "job.pause", "job.resume", "job.retry", "job.remove", "job.move", "settings.patch", "settings.reset"]);

export class FakeTransport implements EngineTransport {
  private readonly engine: FakeEngine;
  private readonly plan: ConnectionPlan;
  private readonly timers: Timers;
  private readonly watchers = new Set<(change: EngineChange) => void>();
  private isUp = false;
  private attempts = 0;
  /** Each connection the fake opens is the next, as the shell numbers them. */
  private connections = 0;
  /** Changes waiting unanswered, rejected when the connection drops (`holdsChanges`). */
  private readonly held = new Set<(error: LinkError) => void>();

  constructor(engine: FakeEngine, plan: ConnectionPlan, timers: Timers = REAL_TIMERS) {
    this.engine = engine;
    this.plan = plan;
    this.timers = timers;
  }

  async connect(): Promise<EngineInfo> {
    this.attempts += 1;
    if (this.plan.kind === "refused") {
      // The desktop shell refuses a start with this shape.
      throw { cause: this.plan.cause, reason: this.plan.reason };
    }
    if (this.attempts > 1 && !this.isRecovered()) {
      throw new Error("The engine is not running.");
    }
    if (!this.isUp) {
      this.connections += 1;
    }
    this.isUp = true;
    if (this.plan.kind === "drops" && this.attempts === 1) {
      this.timers.after(() => this.drop(), this.plan.afterMs);
    }
    return { ...ENGINE_INFO, methods: this.engine.methods, generation: this.connections };
  }

  async restart(): Promise<EngineInfo> {
    if (this.plan.kind === "up" && this.plan.stopFails === true) {
      // As the shell does when the stop fails: the session is kept and told again (A-5).
      this.announce({ kind: "restarting" });
      this.announce({ kind: "connected", info: { ...ENGINE_INFO, methods: this.engine.methods, generation: this.connections } });
      throw { cause: "The engine didn't stop in time.", reason: "notStopped" };
    }
    this.isUp = false;
    this.announce({ kind: "restarting" });
    this.attempts = 0;
    const info = await this.connect();
    this.announce({ kind: "connected", info });
    return info;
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
    if (this.plan.kind === "drops" && this.plan.holdsChanges === true && HELD.has(method)) {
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
    for (const watcher of [...this.watchers]) {
      watcher(change);
    }
  }
}
