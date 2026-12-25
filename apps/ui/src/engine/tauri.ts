import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { callError } from "./errors";
import { type EngineChange, type EngineInfo, type EngineNotification, type EngineTransport, resyncOnReconnect } from "./transport";

/** Reaches the engine through the desktop shell; the web view never opens the socket. */
export class TauriTransport implements EngineTransport {
  /** Of the newest connection this window has heard of, so a call failed on an older one is stale. */
  private newest = 0;

  constructor() {
    subscribe<EngineChange>("engine-state", (change) => this.heard(change));
  }

  connect(): Promise<EngineInfo> {
    return invoke<EngineInfo>("engine_connect").then((info) => this.joined(info));
  }

  restart(): Promise<EngineInfo> {
    return invoke<EngineInfo>("engine_restart").then((info) => this.joined(info));
  }

  /** Each change reaches `listener` after the transport has taken its generation. */
  watch(listener: (change: EngineChange) => void): () => void {
    return subscribe<EngineChange>("engine-state", (change) => (this.heard(change), listener(change)));
  }

  call(method: string, params?: unknown): Promise<unknown> {
    return invoke("engine_call", { method, params: params ?? null }).catch((rejection: unknown) => {
      throw callError(rejection, this.newest);
    });
  }

  listen(listener: (notification: EngineNotification) => void): () => void {
    const stops = [subscribe("engine-event", listener), resyncOnReconnect((heard) => this.watch(heard), listener)];
    return () => stops.forEach((stop) => stop());
  }

  generation(): number {
    return this.newest;
  }

  private heard(change: EngineChange): void {
    if (change.kind === "connected") {
      this.joined(change.info);
    }
  }

  /** An answer and an event can tell of connections out of order, so the newest never goes back. */
  private joined(info: EngineInfo): EngineInfo {
    this.newest = Math.max(this.newest, info.generation);
    return info;
  }
}

/** Delivers the payload of each shell event named `event`; returns a stop function. */
export function subscribe<Payload>(event: string, listener: (payload: Payload) => void): () => void {
  const stop = listen<Payload>(event, (received) => listener(received.payload));
  return () => void stop.then((unlisten) => unlisten());
}
