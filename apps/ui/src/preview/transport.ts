// The engine transport over the fake engine: the same promises and
// notifications the shell gives the real one.

import { LinkError } from "../engine/errors";
import type { EngineChange, EngineInfo, EngineNotification, EngineTransport } from "../engine/transport";
import type { FakeEngine } from "./engine";
import { refused } from "./refusals";
import type { ConnectionPlan } from "./scenario";

export const ENGINE_INFO: EngineInfo = { engine: "0.1.0-preview", apiVersion: 1, dataDir: "/Users/preview/Library/Application Support/Bitwire" };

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

export class FakeTransport implements EngineTransport {
  private readonly engine: FakeEngine;
  private readonly plan: ConnectionPlan;
  private readonly timers: Timers;
  private readonly watchers = new Set<(change: EngineChange) => void>();
  private isUp = false;
  private attempts = 0;
  private readonly lost = new Map<string, number>();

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
    this.isUp = true;
    if (this.plan.kind === "drops" && this.attempts === 1) {
      this.timers.after(() => this.drop(), this.plan.afterMs);
    }
    return ENGINE_INFO;
  }

  async restart(): Promise<EngineInfo> {
    this.isUp = false;
    this.announce({ kind: "restarting" });
    this.attempts = 0;
    const info = await this.connect();
    this.announce({ kind: "connected", info });
    return info;
  }

  /** The next `count` calls of `method` run, and their replies are lost as a closed connection loses them; from the console as `bitwirePreview.transport.loseReplies("job.add")`. */
  loseReplies(method: string, count = 1): void {
    this.lost.set(method, (this.lost.get(method) ?? 0) + count);
  }

  watch(listener: (change: EngineChange) => void): () => void {
    this.watchers.add(listener);
    return () => void this.watchers.delete(listener);
  }

  async call(method: string, params?: unknown): Promise<unknown> {
    if (!this.isUp) {
      throw new LinkError({ kind: "notConnected" });
    }
    const handler = Reflect.get(this.engine, handlerName(method)) as Handler | undefined;
    if (typeof handler !== "function") {
      throw refused({ kind: "method_not_found" }, `unknown method ${method}`);
    }
    checkSize(method, params);
    const reply = await handler.call(this.engine, params);
    const toLose = this.lost.get(method) ?? 0;
    if (toLose > 0) {
      this.lost.set(method, toLose - 1);
      throw new LinkError({ kind: "closed", cause: "the reply was lost" });
    }
    return reply;
  }

  listen(listener: Listener): () => void {
    return this.engine.bus.listen(listener);
  }

  private isRecovered(): boolean {
    return this.plan.kind === "drops" && this.plan.recoversOn !== undefined && this.attempts - 1 >= this.plan.recoversOn;
  }

  private drop(): void {
    this.isUp = false;
    this.announce({ kind: "stopped" });
  }

  private announce(change: EngineChange): void {
    for (const watcher of [...this.watchers]) {
      watcher(change);
    }
  }
}
