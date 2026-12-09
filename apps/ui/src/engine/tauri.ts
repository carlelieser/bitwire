import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type { EngineInfo, EngineNotification, EngineTransport } from "./transport";

/** Reaches the engine through the desktop shell; the web view never opens the socket. */
export class TauriTransport implements EngineTransport {
  connect(): Promise<EngineInfo> {
    return invoke<EngineInfo>("engine_connect");
  }

  call(method: string, params?: unknown): Promise<unknown> {
    return invoke("engine_call", { method, params: params ?? null });
  }

  listen(listener: (notification: EngineNotification) => void): () => void {
    const stop = listen<EngineNotification>("engine-event", (event) => listener(event.payload));
    return () => void stop.then((unlisten) => unlisten());
  }
}
