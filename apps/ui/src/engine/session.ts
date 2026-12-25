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
 * window stays as it was and says so where Restart was pressed (P1).
 */
function restartFailed(error: unknown, setConnection: (connection: Connection) => void, queue: ToastQueue): void {
  const failure = failureOf(error);
  if (failure.reason === "notStopped") {
    queue.show({ message: sentence("engine-restart-not-stopped", { reason: withoutStop(failure.cause) }) });
    return;
  }
  setConnection({ kind: "failed", ...failure });
}

export function createConnection(transport: EngineTransport, queue: ToastQueue = toasts) {
  const [connection, setConnection] = createSignal<Connection>({ kind: "connecting", since: Date.now() });
  onCleanup(transport.watch(setConnection));
  const start = () => void connect(transport, Date.now, setConnection);
  start();
  const kind = createMemo(() => connection().kind);
  createEffect(() => {
    if (kind() === "stopped") {
      onCleanup(startReconnecting(transport, setConnection));
    }
  });
  return {
    connection,
    isConnected: () => connection().kind === "connected",
    start,
    /** The outcome arrives as a change, like one from another window. */
    restart: () => void transport.restart().catch((error: unknown) => restartFailed(error, setConnection, queue)),
  };
}

export type EngineConnection = ReturnType<typeof createConnection>;
