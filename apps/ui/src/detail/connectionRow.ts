// What one row of the Connections table says when columns have given way to a narrow pane (P-172).

import type { ConnectionView } from "../engine/rpc.gen";
import { formatSpeed, type SizeBase } from "../jobs/format";
import { connectionStatus, formatRange } from "./model";

const SHORT_HOST = 8;
const MIN_TAIL = 4;

/** A host cut in the middle keeps its start and its end: the end is a quarter of it, and at least four characters. */
export function splitHost(host: string): { head: string; tail: string } {
  if (host.length <= SHORT_HOST) {
    return { head: host, tail: "" };
  }
  const tail = Math.max(MIN_TAIL, Math.floor(host.length / MIN_TAIL));
  return { head: host.slice(0, host.length - tail), tail: host.slice(host.length - tail) };
}

/** Every column's value, so a column dropped for width is still in the row's tooltip and accessible name. */
export function rowLabel(connection: ConnectionView, base: SizeBase): string {
  const retries = connection.retries === 1 ? "1 retry" : `${connection.retries} retries`;
  const range = formatRange(connection.remaining[0] ?? 0, connection.remaining[1] ?? 0, base);
  return [connection.host ?? "", range, formatSpeed(connection.bytesPerSecond, base), connectionStatus(connection), retries].join(", ");
}
