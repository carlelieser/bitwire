// The engine connection states from FEATURES §5 "Engine connection".

import type { EngineInfo, EngineTransport } from "./transport";

export type Connection =
  | { kind: "connecting"; since: number }
  | { kind: "connected"; info: EngineInfo }
  /** Was connected; the engine or the connection ended. */
  | { kind: "stopped" }
  | { kind: "restarting" }
  | { kind: "failed"; cause: string };

/** Below this, connecting shows nothing beyond the window. */
export const STARTING_AFTER_MS = 300;
/** From here on, connecting says it is taking longer than usual. */
export const SLOW_AFTER_MS = 10_000;

export type Banner = "none" | "starting" | "slow" | "stopped" | "restarting";

/** The banner above the job list while there is no connection. */
export function banner(connection: Connection, now: number): Banner {
  if (connection.kind === "stopped" || connection.kind === "restarting") {
    return connection.kind;
  }
  if (connection.kind !== "connecting") {
    return "none";
  }
  const waited = now - connection.since;
  if (waited >= SLOW_AFTER_MS) {
    return "slow";
  }
  return waited >= STARTING_AFTER_MS ? "starting" : "none";
}

/** The job list keeps its last data, dimmed, while the engine is away (FEATURES §5 "Engine connection"). */
export function isListDimmed(connection: Connection): boolean {
  return connection.kind !== "connected";
}

/** Connects once; start failures are not retried automatically. */
export async function connect(transport: EngineTransport, now: () => number, update: (connection: Connection) => void): Promise<void> {
  update({ kind: "connecting", since: now() });
  try {
    update({ kind: "connected", info: await transport.connect() });
  } catch (error) {
    update({ kind: "failed", cause: causeOf(error) });
  }
}

export function causeOf(error: unknown): string {
  if (typeof error === "string" && error.length > 0) {
    return error;
  }
  if (error instanceof Error && error.message.length > 0) {
    return error.message;
  }
  return "Bitwire couldn't start the engine.";
}
