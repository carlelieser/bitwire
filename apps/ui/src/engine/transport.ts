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
/** `notStopped`: a restart whose stop failed, the engine and its session kept (A-5). */
export type FailureReason = "other" | "invalidConfiguration" | "invalidSettings" | "invalidPolicy" | "newerData" | "notStopped";

/** What happened to the connection every window shares. */
export type EngineChange =
  | { kind: "connected"; info: EngineInfo }
  | { kind: "restarting" }
  | { kind: "stopped" }
  | { kind: "failed"; cause: string; reason?: FailureReason };

/** One `events.subscribe` notification, as the engine sent it. */
export interface EngineNotification {
  method: string;
  params: unknown;
}

export interface EngineTransport {
  /** Connects, starting the engine if it is absent, and says hello. */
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
