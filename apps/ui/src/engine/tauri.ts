import { invoke } from "@tauri-apps/api/core";

import type { EngineInfo, EngineTransport } from "./transport";

/** Reaches the engine through the desktop shell; the web view never opens the socket. */
export class TauriTransport implements EngineTransport {
  connect(): Promise<EngineInfo> {
    return invoke<EngineInfo>("engine_connect");
  }

  call(method: string, params?: unknown): Promise<unknown> {
    return invoke("engine_call", { method, params: params ?? null });
  }
}
