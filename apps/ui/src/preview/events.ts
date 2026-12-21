// The notifications the fake engine pushes, numbered as the real one does.

import type { EngineEvents } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";

type Listener = (notification: EngineNotification) => void;

export class EventBus {
  private seq = 0;
  private readonly listeners = new Set<Listener>();

  listen(listener: Listener): () => void {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  }

  emit<Name extends keyof EngineEvents>(method: Name, params: Omit<EngineEvents[Name], "seq">): void {
    this.seq += 1;
    const notification = { method, params: { ...params, seq: this.seq } };
    for (const listener of [...this.listeners]) {
      listener(notification);
    }
  }
}
