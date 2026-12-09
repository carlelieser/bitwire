// How the front end reaches the engine (ARCHITECTURE §10.1, ADR-0008).
// Desktop and mobile use Tauri commands; the web UI will use a WebSocket.
// Nothing else differs between the builds.

export interface EngineInfo {
  /** The engine's own version. */
  engine: string;
  /** The API version both sides agreed on in `api.hello`. */
  apiVersion: number;
}

export interface EngineTransport {
  /** Connects, starting the engine if it is absent, and says hello. */
  connect(): Promise<EngineInfo>;
  /** One JSON-RPC call on the connected session. */
  call(method: string, params?: unknown): Promise<unknown>;
}
