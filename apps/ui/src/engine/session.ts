// The connection as a window sees it. Windows share one session in the
// shell, so any of them may change it.

import { createEffect, createMemo, createSignal, onCleanup } from "solid-js";

import { toasts, type ToastQueue } from "../components/toasts";
import { sentence } from "../i18n";
import { connect, failureOf, type Connection } from "./connection";
import { withoutStop } from "./errors";
import { startReconnecting } from "./reconnect";
import type { EngineTransport } from "./transport";

/**
 * What a restart that failed leaves: one whose stop failed keeps the engine
 * running and its session, which the shell tells every window again, so this
 * window stays as it was and says so where Restart was pressed (P1). Any
 * other is Start failed, which the shell tells every window (#433).
 */
function restartFailed(error: unknown, queue: ToastQueue): void {
  const failure = failureOf(error);
  if (failure.reason === "notStopped") {
    queue.show({ message: sentence("engine-restart-not-stopped", { reason: withoutStop(failure.cause) }) });
  }
}

export function createConnection(transport: EngineTransport, queue: ToastQueue = toasts) {
  const [connection, setConnection] = createSignal<Connection>({ kind: "connecting", since: Date.now() });
  onCleanup(transport.watch(setConnection));
  void connect(transport, Date.now, setConnection);
  const kind = createMemo(() => connection().kind);
  createEffect(() => {
    if (kind() === "stopped") {
      onCleanup(startReconnecting(transport, setConnection));
    }
  });
  /** The number of the last connection this window joined, 0 before the first: what the engine owns is read again when it changes (#441). */
  const generation = createMemo<number>((previous) => {
    const current = connection();
    return current.kind === "connected" ? current.info.generation : previous;
  }, 0);
  return {
    connection,
    generation,
    isConnected: () => connection().kind === "connected",
    /** The outcome arrives as a change, like one from another window. */
    restart: () => void transport.restart().catch((error: unknown) => restartFailed(error, queue)),
    /** Joins the session another window opened, as a reconnect does, unless this window has already heard of it (#462). */
    join: () => {
      if (connection().kind === "failed") {
        void connect(transport, Date.now, setConnection);
      }
    },
  };
}

export type EngineConnection = ReturnType<typeof createConnection>;
