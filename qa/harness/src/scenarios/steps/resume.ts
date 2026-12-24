import type { RequestRecord } from "../../fixtures/server.ts";
import { bodyRequests, bytesFetchedAgain, describeRequests, rangeStart, REFETCH_LIMIT_PER_CONNECTION } from "./files.ts";

/**
 * Whether a download resumed instead of starting over, from the fixture server's log: no body request made after
 * the interruption starts at byte 0 when bytes from 0 had already arrived (a segment that never got its first
 * bytes may start there), and the bytes fetched again stay within one piece per connection.
 */
export function resumeEvidence(records: RequestRecord[], interruption: { since: number; size: number }) {
  const bodies = bodyRequests(records);
  const after = bodies.filter((record) => record.startedAt >= interruption.since);
  const connections = Math.max(1, bodies.filter((record) => record.startedAt < interruption.since).length);
  const again = bytesFetchedAgain(records, interruption.size);
  const limit = connections * REFETCH_LIMIT_PER_CONNECTION;
  const hasStartReceived = bodies.some((r) => r.startedAt < interruption.since && rangeStart(r) === 0 && r.bytesSent > 0);
  const isPastZero = after.length > 0 && after.every((record) => rangeStart(record) > 0 || !hasStartReceived);
  const isResumed = isPastZero && again <= limit;
  const describe = () =>
    `requests after the interruption: ${after.length}; bytes from 0 had arrived before it: ${hasStartReceived}; none restarts received bytes at 0: ${isPastZero}\n` +
    `bytes fetched again: ${again} (limit ${limit} for ${connections} connections)\n${describeRequests(records)}`;
  return { isResumed, describe };
}
