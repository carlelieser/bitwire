// The downloads of the log scenario: one for each way the Log tab can read.

import type { JobView } from "../engine/rpc.gen";
import { entryOf, type LogEvent, type LogSeed } from "./fakeLog";
import { build, type SampleJobs, type Seed } from "./jobs";

const GB = 1_000_000_000;

/** A kind a newer engine may send; the tab shows it as an unknown event. */
const UNKNOWN_KIND = { kind: "from_the_future", message: "raw engine text" } as unknown as LogEvent;
const DAY = 86_400;

export const GROWING_NAME = "log-gaining-entries.iso";

const seeds: Seed[] = [
  { name: "log-every-kind.iso", state: "failed", totalBytes: GB, completedBytes: GB / 4, error: { kind: "network" } },
  { name: "log-long.iso", state: "paused", pausedReason: "user", totalBytes: GB, completedBytes: GB / 2 },
  { name: "log-evicted.iso", state: "paused", pausedReason: "user", totalBytes: GB, completedBytes: GB / 2 },
  { name: "log-empty.iso", state: "queued" },
  { name: "log-all-removed.iso", state: "paused", pausedReason: "user", totalBytes: GB, completedBytes: GB / 2 },
  { name: "log-unreadable.iso", state: "paused", pausedReason: "user", totalBytes: GB, completedBytes: GB / 2 },
  { name: "log-slow.iso", state: "paused", pausedReason: "user", totalBytes: GB, completedBytes: GB / 2 },
  { name: GROWING_NAME, state: "active", totalBytes: 100 * GB, completedBytes: GB, hasRanges: true },
];

/** The same few events over and over, for a log that has to scroll. */
const REPEATED: readonly LogEvent[] = [
  { kind: "retrying", error: "network", message: "The connection timed out", retryAt: 0 },
  { kind: "resumed" },
  { kind: "connection_failed", error: "network", message: "cdn1.example.com reset the connection", count: 1, firstAt: 0 },
  { kind: "paused", reason: "user" },
];

function everyKind(start: number): LogEvent[] {
  return [
    { kind: "added" },
    { kind: "started" },
    { kind: "redirected", to: "https://mirror.example.net/files/log-every-kind.iso" },
    { kind: "downloading", totalBytes: GB, hasRanges: true },
    { kind: "connection_failed", error: "network", message: "cdn1.example.com reset the connection", count: 1, firstAt: start + 80 },
    { kind: "connection_failed", error: "http_status", message: "cdn1.example.com answered 504", count: 14, firstAt: start - DAY },
    { kind: "retrying", error: "http_status", message: "cdn1.example.com answered 503", retryAt: start + 130 },
    { kind: "offline" },
    { kind: "host_busy", retryAt: start + 170 },
    { kind: "paused", reason: "user" },
    { kind: "resumed" },
    { kind: "paused", reason: "all" },
    { kind: "paused", reason: "queue" },
    { kind: "paused", reason: "disk_full" },
    { kind: "paused", reason: "adapter_disabled" },
    { kind: "paused", reason: "input_required" },
    { kind: "resumed" },
    { kind: "downloading", hasRanges: false },
    { kind: "verifying" },
    { kind: "checksum_mismatch", algorithm: "sha256" },
    { kind: "verifying" },
    { kind: "verified", algorithms: ["sha256", "sha512"] },
    { kind: "completed" },
    { kind: "retried" },
    { kind: "link_updated" },
    UNKNOWN_KIND,
    { kind: "failed", error: "network", message: "cdn1.example.com closed the connection" },
    { kind: "retried" },
    { kind: "failed", error: "tls" },
    { kind: "interrupted" },
    { kind: "started" },
    { kind: "stopped" },
    { kind: "started" },
    { kind: "failed", error: "storage", message: "No space left on device", storage: { kind: "no_space", file: "log-every-kind.iso" } },
    { kind: "retried" },
    { kind: "failed", error: "storage", storage: { kind: "permission_denied" } },
    { kind: "failed", error: "storage", message: "Unexpected disk error", storage: { kind: "other", file: "log-every-kind.iso" } },
    { kind: "retried" },
    { kind: "failed", error: "storage", message: "keychain locked", detail: "credentials_unavailable" },
    { kind: "retried" },
    { kind: "failed", error: "storage", message: "bad key", detail: "credentials_unreadable" },
    { kind: "retried" },
    { kind: "failed", error: "internal", message: "the swarm job does not fit its torrent" },
  ];
}

function seedOf(events: readonly LogEvent[], firstSeq: number, firstAt: number, gap: number): LogSeed {
  const entries = events.map((event, index) => entryOf(firstSeq + index, firstAt + index * gap, event));
  return { entries, hasEarlier: events[0]?.kind !== "added" };
}

function longEvents(count: number, retryAt: number): LogEvent[] {
  const repeated = REPEATED.map((event) => (event.kind === "retrying" ? { ...event, retryAt } : event));
  return [{ kind: "added" }, ...Array.from({ length: count - 1 }, (_, index) => repeated[index % repeated.length] as LogEvent)];
}

export function logJobs(now: number): SampleJobs {
  const jobs = build(seeds, now);
  const id = (name: string) => (jobs.find((entry: JobView) => entry.name === name) as JobView).id;
  const every = everyKind(now - 600);
  const evicted: LogEvent[] = [{ kind: "connection_failed", error: "network", message: "cdn3.example.com timed out", count: 1, firstAt: 0 }, { kind: "resumed" }, { kind: "paused", reason: "user" }];
  const logs = {
    [id("log-every-kind.iso")]: seedOf(every, 1, now - 600, 20),
    [id("log-long.iso")]: seedOf(longEvents(500, now), 1, now - 3 * DAY, Math.floor((3 * DAY) / 500)),
    [id("log-evicted.iso")]: seedOf(evicted, 301, now - 3_600, 600),
    [id("log-empty.iso")]: { entries: [], hasEarlier: false },
    [id("log-all-removed.iso")]: { entries: [], hasEarlier: true },
    [id(GROWING_NAME)]: seedOf(everyKind(now - 300).slice(0, 4), 1, now - 300, 30),
  };
  return { jobs, retrying: [], held: [], logs, growing: [id(GROWING_NAME)], unreadable: [id("log-unreadable.iso")], slow: [id("log-slow.iso")] };
}
