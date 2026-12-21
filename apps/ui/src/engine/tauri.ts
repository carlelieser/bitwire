import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { callError } from "./errors";
import type { EngineChange, EngineInfo, EngineNotification, EngineTransport } from "./transport";

/** Reaches the engine through the desktop shell; the web view never opens the socket. */
export class TauriTransport implements EngineTransport {
  connect(): Promise<EngineInfo> {
    return invoke<EngineInfo>("engine_connect");
  }

  restart(): Promise<EngineInfo> {
    return invoke<EngineInfo>("engine_restart");
  }

  watch(listener: (change: EngineChange) => void): () => void {
    return subscribe("engine-state", listener);
  }

  call(method: string, params?: unknown): Promise<unknown> {
    return invoke("engine_call", { method, params: params ?? null }).catch((rejection: unknown) => {
      throw callError(rejection);
    });
  }

  listen(listener: (notification: EngineNotification) => void): () => void {
    return subscribe("engine-event", listener);
  }
}

/** Delivers the payload of each shell event named `event`; returns a stop function. */
export function subscribe<Payload>(event: string, listener: (payload: Payload) => void): () => void {
  const stop = listen<Payload>(event, (received) => listener(received.payload));
  return () => void stop.then((unlisten) => unlisten());
}
