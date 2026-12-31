// How the front end reaches the engine (ARCHITECTURE §10.1, ADR-0008): Tauri commands on desktop and mobile, a WebSocket on the web.

export interface EngineInfo {
  engine: string;
  /** Agreed in `api.hello`. */
  apiVersion: number;
  dataDir: string;
  /** Sorted, from `api.hello`. */
  methods: readonly string[];
  /** The shell numbers each connection from 1; a failed call carries the number it was sent on (ARCHITECTURE §10.1). */
  generation: number;
}

/** `notStopped`: a restart whose stop failed, the engine and its session kept. `engineKeepsStopping`: three failures in a row, with no cause text (#604). */
export type FailureReason = "other" | "invalidConfiguration" | "invalidSettings" | "invalidPolicy" | "newerData" | "notStopped" | "engineKeepsStopping" | "migrationFailed";

/** `unknown` when the shell did not start that engine (#604). */
export type EndedBy = { kind: "exit"; code: number } | { kind: "signal"; signal: string } | { kind: "unknown" };

export interface KeepsStopping {
  endedBy?: EndedBy;
  hasCrashReport?: boolean;
}

export type EngineChange =
  | { kind: "connected"; info: EngineInfo }
  | { kind: "restarting" }
  | { kind: "stopped" }
  /** Only the shell says Start failed (#433). */
  | StartFailure;

export interface StartFailure extends KeepsStopping {
  kind: "failed";
  cause: string;
  reason?: FailureReason;
  generation: number;
}

/** What `connect` rejects with while no session is open (#433). */
export type NotOpen = { kind: "stopped"; generation: number } | StartFailure;

export interface EngineNotification {
  method: string;
  params: unknown;
}

export interface EngineTransport {
  /** Rejects with `NotOpen` when no session opens. */
  connect(): Promise<EngineInfo>;
  restart(): Promise<EngineInfo>;
  /** Reports changes another window caused too. */
  watch(listener: (change: EngineChange) => void): () => void;
  /** A failure rejects with an `EngineError` or a `LinkError`. */
  call(method: string, params?: unknown): Promise<unknown>;
  listen(listener: (notification: EngineNotification) => void): () => void;
  /** 0 before the first connection. */
  generation(): number;
}

/** The engine sends nothing on a fresh connection, so readers get a synthetic `events.resync` with `seq: 0` (#437). */
export function resyncOnReconnect(watch: EngineTransport["watch"], listener: (notification: EngineNotification) => void): () => void {
  return watch((change) => change.kind === "connected" && listener({ method: "events.resync", params: { seq: 0 } }));
}
