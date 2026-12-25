// The engine connection states from FEATURES §5 "Engine connection".

import { message } from "../i18n";
import type { EndedBy, EngineInfo, EngineTransport, FailureReason, KeepsStopping } from "./transport";

/** Why the engine did not start: the shell's cause and reason, and for an engine that keeps stopping, how its last session ended. */
export interface Failure extends KeepsStopping {
  cause: string;
  reason?: FailureReason;
}

export type Connection =
  | { kind: "connecting"; since: number }
  | { kind: "connected"; info: EngineInfo }
  /** Was connected; the engine or the connection ended. */
  | { kind: "stopped" }
  | { kind: "restarting" }
  /** `generation`: the shell's number for this Start failed, the last connection's it opened (#433); **Start with default settings** sends it back (#462). */
  | ({ kind: "failed"; generation?: number } & Failure);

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

/** Joins the shell's session once; with none open, takes the shell's state, as every window was told it, unless it tells of an older connection than the newest this window has heard of (#433). */
export async function connect(transport: EngineTransport, now: () => number, update: (connection: Connection) => void): Promise<void> {
  update({ kind: "connecting", since: now() });
  try {
    update({ kind: "connected", info: await transport.connect() });
  } catch (error) {
    if (!isOlder(error, transport.generation())) {
      update(notOpen(error, transport.generation()));
    }
  }
}

function generationOf(error: unknown): number | undefined {
  const told = typeof error === "object" && error !== null ? Reflect.get(error, "generation") : undefined;
  return typeof told === "number" ? told : undefined;
}

function isOlder(error: unknown, newest: number): boolean {
  const told = generationOf(error);
  return told !== undefined && told < newest;
}

/** The shell's state from what joining rejected with: `stopped` while the windows reconnect; anything else, the shell's Start failed or a failure of the call itself, is Start failed with its cause, numbered as the shell numbered it, else by the newest connection this window heard of. */
function notOpen(error: unknown, newest: number): Connection {
  const isStopped = typeof error === "object" && error !== null && Reflect.get(error, "kind") === "stopped";
  return isStopped ? { kind: "stopped" } : { kind: "failed", ...failureOf(error), generation: generationOf(error) ?? newest };
}

/** The shell answers a refused start with `{ cause, reason }`, and an engine that keeps stopping with `{ reason, endedBy, hasCrashReport }` and no cause; anything else has only a cause. */
export function failureOf(error: unknown): Failure {
  if (typeof error === "object" && error !== null && Reflect.get(error, "reason") === "engineKeepsStopping") {
    const endedBy = Reflect.get(error, "endedBy") as EndedBy | undefined;
    return { cause: "", reason: "engineKeepsStopping", endedBy, hasCrashReport: Reflect.get(error, "hasCrashReport") === true };
  }
  if (typeof error === "object" && error !== null && "cause" in error && typeof error.cause === "string" && error.cause.length > 0) {
    const reason = "reason" in error ? (error.reason as FailureReason) : undefined;
    return { cause: error.cause, reason };
  }
  return { cause: causeOf(error) };
}

export function causeOf(error: unknown): string {
  if (typeof error === "string" && error.length > 0) {
    return error;
  }
  if (error instanceof Error && error.message.length > 0) {
    return error.message;
  }
  return message("engine-no-cause");
}
