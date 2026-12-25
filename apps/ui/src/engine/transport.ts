// How the front end reaches the engine (ARCHITECTURE §10.1, ADR-0008).
// Desktop and mobile use Tauri commands; the web UI will use a WebSocket.
// Nothing else differs between the builds.

export interface EngineInfo {
  /** The engine's own version. */
  engine: string;
  /** The API version both sides agreed on in `api.hello`. */
  apiVersion: number;
  /** Where the engine keeps its data on this device. */
  dataDir: string;
  /** The sorted names of the methods the engine serves this connection, from `api.hello`. */
  methods: readonly string[];
  /** The shell numbers each engine connection from 1; a failed call carries the number of the one it was sent on (ARCHITECTURE §10.1). */
  generation: number;
}

/** What the shell found out about why the engine did not start. */
/** `notStopped`: a restart whose stop failed, the engine and its session kept (A-5). `engineKeepsStopping`: three failures in a row, the last a session that ended soon after it connected, with no cause text (#604). */
export type FailureReason = "other" | "invalidConfiguration" | "invalidSettings" | "invalidPolicy" | "newerData" | "notStopped" | "engineKeepsStopping";

/** How the engine's last session ended, from the shell's own wait on the process: `unknown` when the shell did not start that engine (#604). */
export type EndedBy = { kind: "exit"; code: number } | { kind: "signal"; signal: string } | { kind: "unknown" };

/** What Start failed tells of an engine that keeps stopping. */
export interface KeepsStopping {
  endedBy?: EndedBy;
  /** A crash report was saved for the engine's last run. */
  hasCrashReport?: boolean;
}

/** What happened to the connection every window shares. */
export type EngineChange =
  | { kind: "connected"; info: EngineInfo }
  | { kind: "restarting" }
  | { kind: "stopped" }
  /** Start failed, which only the shell says; `generation` is the last connection's it opened (#433). */
  | StartFailure;

export interface StartFailure extends KeepsStopping {
  kind: "failed";
  cause: string;
  reason?: FailureReason;
  generation: number;
}

/** What `connect` rejects with while no session is open: the shell's state, as every window was told it. `stopped`: a session ended and the windows go on reconnecting (#433). */
export type NotOpen = { kind: "stopped"; generation: number } | StartFailure;

/** One `events.subscribe` notification, as the engine sent it. */
export interface EngineNotification {
  method: string;
  params: unknown;
}

export interface EngineTransport {
  /** Joins the session, the shell starting the engine if none is open and Start failed is not what every window was told; rejects with `NotOpen` when no session opens. */
  connect(): Promise<EngineInfo>;
  /** Stops the engine if it runs, then starts it and connects again. */
  restart(): Promise<EngineInfo>;
  /** Reports changes this or another window caused; returns a stop function. */
  watch(listener: (change: EngineChange) => void): () => void;
  /** One JSON-RPC call on the connected session; a failure rejects with an `EngineError` or a `LinkError`. */
  call(method: string, params?: unknown): Promise<unknown>;
  /** Delivers every engine notification from now on; returns a stop function. */
  listen(listener: (notification: EngineNotification) => void): () => void;
  /** The generation of the newest connection this window has heard of; 0 before the first. */
  generation(): number;
}

/**
 * The engine sends nothing to a connection it has just accepted, so a reader that kept state across a
 * reconnect is told with a synthetic `events.resync`, on the path it already has (A-130). It carries
 * `seq: 0`, as the shell's after an events reopen does: the new connection's changes count from 1 (#437).
 */
export function resyncOnReconnect(watch: EngineTransport["watch"], listener: (notification: EngineNotification) => void): () => void {
  return watch((change) => change.kind === "connected" && listener({ method: "events.resync", params: { seq: 0 } }));
}
