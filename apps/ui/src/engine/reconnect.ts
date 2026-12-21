// Reconnecting after the engine stops mid-session (FEATURES §5 "Engine connection").

import { causeOf, type Connection } from "./connection";
import type { EngineTransport } from "./transport";

/** The wait before each attempt; failing the last one gives up. */
export const RECONNECT_DELAYS_MS: readonly number[] = [1_000, 2_000, 4_000];

/** Tries to connect after each delay in turn; returns a function that stops trying. */
export function startReconnecting(
  transport: EngineTransport,
  update: (connection: Connection) => void,
  delays: readonly number[] = RECONNECT_DELAYS_MS,
): () => void {
  let isCancelled = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const attempt = (index: number) => {
    timer = setTimeout(() => void run(index), delays[index]);
  };
  const run = async (index: number) => {
    try {
      const info = await transport.connect();
      if (!isCancelled) {
        update({ kind: "connected", info });
      }
    } catch (error) {
      if (isCancelled) {
        return;
      }
      if (index + 1 < delays.length) {
        attempt(index + 1);
      } else {
        update({ kind: "failed", cause: causeOf(error) });
      }
    }
  };

  attempt(0);
  return () => {
    isCancelled = true;
    clearTimeout(timer);
  };
}
