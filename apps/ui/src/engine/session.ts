// The connection as a window sees it. Windows share one session in the
// shell, so any of them may change it.

import { createEffect, createMemo, createSignal, onCleanup } from "solid-js";

import { connect, failureOf, type Connection } from "./connection";
import { startReconnecting } from "./reconnect";
import type { EngineTransport } from "./transport";

export function createConnection(transport: EngineTransport) {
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
    restart: () => void transport.restart().catch((error: unknown) => setConnection({ kind: "failed", ...failureOf(error) })),
  };
}

export type EngineConnection = ReturnType<typeof createConnection>;
