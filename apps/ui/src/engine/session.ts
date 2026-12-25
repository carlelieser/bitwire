// Windows share one session in the shell, so any of them may change it.

import { createEffect, createMemo, createSignal, onCleanup } from "solid-js";

import { toasts, type ToastQueue } from "../components/toasts";
import { sentence } from "../i18n";
import { connect, failureOf, type Connection } from "./connection";
import { withoutStop } from "./errors";
import { startReconnecting } from "./reconnect";
import type { EngineTransport } from "./transport";

// A failed stop keeps the engine and its session, so only a toast is shown; any other failure arrives as Start failed (#433).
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
  // What the engine owns is read again when this changes (#441).
  const generation = createMemo<number>((previous) => {
    const current = connection();
    return current.kind === "connected" ? current.info.generation : previous;
  }, 0);
  // Counts returns from Start failed; a question open across one may no longer hold.
  const returned = createMemo<{ count: number; isFailed: boolean }>(
    (previous) => {
      const current = kind();
      if (current === "failed") {
        return previous.isFailed ? previous : { ...previous, isFailed: true };
      }
      return current === "connected" && previous.isFailed ? { count: previous.count + 1, isFailed: false } : previous;
    },
    { count: 0, isFailed: false },
  );
  const restarts = createMemo(() => returned().count);
  return {
    connection,
    generation,
    restarts,
    isFailed: () => kind() === "failed",
    isConnected: () => connection().kind === "connected",
    restart: () => void transport.restart().catch((error: unknown) => restartFailed(error, queue)),
    /** Joins a session another window opened (#462). */
    join: () => {
      if (connection().kind === "failed") {
        void connect(transport, Date.now, setConnection);
      }
    },
  };
}

export type EngineConnection = ReturnType<typeof createConnection>;
