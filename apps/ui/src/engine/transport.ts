// How the front end reaches the engine (ARCHITECTURE §10.1, ADR-0008).
// Desktop and mobile use Tauri commands; the web UI will use a WebSocket.
// Nothing else differs between the builds.

export interface EngineInfo {
  /** The engine's own version. */
  engine: string;
  /** The API version both sides agreed on in `api.hello`. */
  apiVersion: number;
}

/** One `events.subscribe` notification, as the engine sent it. */
export interface EngineNotification {
  method: string;
  params: unknown;
}

export interface EngineTransport {
  /** Connects, starting the engine if it is absent, and says hello. */
  connect(): Promise<EngineInfo>;
  /** One JSON-RPC call on the connected session. */
  call(method: string, params?: unknown): Promise<unknown>;
  /** Delivers every engine notification from now on; returns a stop function. */
  listen(listener: (notification: EngineNotification) => void): () => void;
}
