// The downloads the preview starts with: one or more for every state, pause
// reason, and failure kind the UI words.

import type { ConnectionStatus, ConnectionView, JobErrorView, JobState, JobView, RequestView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { BUILTIN_CATEGORIES, categoryOf } from "./categories";
import type { LogSeed } from "./fakeLog";
import { QUEUE_DEFAULT, QUEUE_NIGHT, QUEUE_WORK } from "./queues";

const MB = 1_000_000;
const GB = 1_000 * MB;

export type Seed = Partial<JobView> & Pick<JobView, "name" | "state">;

export interface SampleJobs {
  jobs: JobView[];
  /** Waiting jobs that retry on time, then fail again, so a countdown can be watched. */
  retrying: string[];
  /** Jobs that stay part-way through verifying, with the bytes hashed. */
  held: { id: string; verifiedBytes: number }[];
  /** Logs written by hand, by job id; other jobs get one from their state. */
  logs?: Record<string, LogSeed>;
  /** Jobs a plugin failed with `auth_required`: the plugin's sign-in answers them, so a retry runs rather than meeting the server's own sign-in. */
  pluginSignIns?: string[];
  /** Jobs whose logs gain an entry every second. */
  growing?: string[];
  /** Jobs whose log cannot be read until `engine.repairLogs()`. */
  unreadable?: string[];
  /** Jobs whose first log read answers after `SLOW_LOG_MS`. */
  slow?: string[];
  /** What `job.get` reports of each job's request options, by job id; a job not listed has none. */
  requests?: ReadonlyMap<string, RequestView>;
  /** Jobs whose reads of request options answer after `SLOW_REQUEST_MS`. */
  slowRequests?: string[];
  /** A word that makes a `job.list` query answer after `SLOW_SEARCH_MS`. */
  slowSearch?: string;
  /** A word that makes a `job.list` query take `PAGE_READ_MS` for each page. */
  pagedSearch?: string;
  /** Jobs that flip between running and paused on every tick of the engine. */
  flipping?: string[];
}

/** How long a slow log takes to answer its first read. */
export const SLOW_LOG_MS = 4_000;

/** How long a read of a slow job's request options takes. */
export const SLOW_REQUEST_MS = 4_000;

/** One name per state; a state added to the schema fails the check until it has one. */
const NAME_OF_STATE: Record<JobState, string> = {
  queued: "queued-example.zip",
  starting: "starting-example.zip",
  resolving: "resolving-example.pdf",
  active: "ubuntu-26.04-desktop-amd64.iso",
  waiting: "waiting-example.iso",
  verifying: "verifying-example.iso",
  post_processing: "processing-example.mkv",
  complete: "complete-example.pdf",
  failed: "failed-example.bin",
  paused: "paused-example.bin",
};

export const RETRYING_NAMES = ["waiting-retry-in-8-s.iso", "waiting-retry-in-30-s.iso"];

function runningSeeds(now: number): Seed[] {
  const startedAt = now - 120;
  const running = { startedAt, hasRanges: true, mime: "application/x-iso9660-image" };
  return [
    { ...running, name: NAME_OF_STATE.active, state: "active", totalBytes: 6 * GB, completedBytes: 2.5 * GB, targetConnections: 8, hostConnectionLimit: 8 },
    { ...running, name: "an-unusually-long-archive-name-for-truncation-checks-2026-12-21-final-release.tar.gz", state: "active", totalBytes: 9 * GB, completedBytes: GB, targetConnections: 6 },
    { ...running, name: "finishing-in-a-few-seconds.zip", state: "active", totalBytes: 120 * MB, completedBytes: 90 * MB },
    { ...running, name: "host-limit-only.iso", state: "active", totalBytes: 3 * GB, completedBytes: GB, hostConnectionLimit: 4 },
    { ...running, name: "no-connection-counts.iso", state: "active", totalBytes: 2 * GB, completedBytes: 500 * MB },
    { name: NAME_OF_STATE.starting, state: "starting" },
    { name: NAME_OF_STATE.resolving, state: "resolving" },
    { name: NAME_OF_STATE.verifying, state: "verifying", totalBytes: 2 * GB, completedBytes: 2 * GB },
    { name: NAME_OF_STATE.post_processing, state: "post_processing", totalBytes: GB, completedBytes: GB },
    { name: NAME_OF_STATE.queued, state: "queued", queue: QUEUE_WORK, totalBytes: 300 * MB },
    { name: "queued-second-example.zip", state: "queued", queue: QUEUE_WORK, totalBytes: 80 * MB },
    { name: "queued-third-example.zip", state: "queued", queue: QUEUE_WORK },
  ];
}

const TIMED_OUT: JobErrorView = { kind: "network", message: "request to downloads.example.com failed: the connection timed out" };

function waitingSeeds(now: number): Seed[] {
  const waiting = (name: string, retryAt?: number): Seed => ({ name, state: "waiting", totalBytes: GB, completedBytes: 300 * MB, ...(retryAt === undefined ? {} : { retryAt }) });
  return [
    { ...waiting(RETRYING_NAMES[0] ?? "", now + 8), lastError: TIMED_OUT },
    { ...waiting(RETRYING_NAMES[1] ?? "", now + 30), lastError: TIMED_OUT },
    waiting("waiting-retry-in-2-min.iso", now + 95),
    waiting("waiting-retry-in-1-h-7-min.iso", now + 4_000),
    waiting("waiting-host-quiet-longest-text.iso", now + 85_000),
    waiting("waiting-retry-time-passed.iso", now - 20),
    waiting("waiting-offline.iso"),
  ];
}

function pausedSeeds(): Seed[] {
  const paused = (name: string, extra: Partial<JobView>): Seed => ({ name, state: "paused", totalBytes: GB, completedBytes: 200 * MB, ...extra });
  return [
    paused(NAME_OF_STATE.paused, { pausedReason: "user" }),
    paused("paused-all.bin", { pausedReason: "all", directory: "/Volumes/read-only/Archive" }),
    paused("paused-queue.bin", { pausedReason: "queue", queue: QUEUE_NIGHT }),
    paused("paused-disk-full-with-shortfall.bin", { pausedReason: "disk_full", diskFull: { volume: "Macintosh HD", neededBytes: 3 * GB } }),
    paused("paused-disk-full-volume-only.bin", { pausedReason: "disk_full", diskFull: { volume: "Macintosh HD" } }),
    paused("paused-disk-full-no-volume.bin", { pausedReason: "disk_full" }),
    paused("paused-downloader-off.bin", { pausedReason: "adapter_disabled" }),
    paused("paused-needs-input.bin", { pausedReason: "input_required" }),
  ];
}

/** Each kind with the message the engine would add, if any, and its detail. */
const FAILURES: readonly JobErrorView[] = [
  { kind: "network", message: "Connection reset by peer" },
  { kind: "http_status", message: "HTTP 503 Service Unavailable" },
  { kind: "tls" },
  { kind: "auth_required" },
  { kind: "link_expired" },
  { kind: "remote_changed" },
  { kind: "no_source" },
  { kind: "checksum_mismatch" },
  { kind: "storage", message: "No space left on device" },
  { kind: "internal", message: "the swarm job does not fit its torrent" },
  { kind: "storage", message: "the credential store could not be reached: User interaction is not allowed.", detail: "credentials_unavailable" },
  { kind: "storage", message: "the saved request context cannot be read: the key is missing", detail: "credentials_unreadable" },
  { kind: "auth_required", message: "files.example.com asked for a sign-in", detail: "sign_in_needed", challenge: { origin: "https://files.example.com", schemes: ["digest", "basic"], realm: "Ann's files" } },
  {
    kind: "auth_required",
    message: "cdn.example.net asked for a sign-in the job's credentials may not go to",
    detail: "sign_in_not_sent",
    challenge: { origin: "https://cdn.example.net", schemes: ["basic"] },
  },
  { kind: "auth_required", message: "files.example.com refused the sign-in", detail: "sign_in_rejected", challenge: { origin: "https://files.example.com", schemes: ["basic"], realm: "Ann's files" } },
  { kind: "auth_required", message: "a proxy on the way to files.example.com asked for a sign-in", detail: "proxy_sign_in_needed" },
  { kind: "tls", message: "the certificate of files.example.com was withdrawn by the authority that issued it", detail: "revoked_certificate" },
  { kind: "tls", message: "bitwire couldn't check whether the certificate of files.example.com is still valid", detail: "revocation_unknown" },
  { kind: "unrecognized_kind", message: "The engine said something new" },
  { kind: "unrecognized_kind_without_message" },
];

function failedSeeds(): Seed[] {
  return FAILURES.map((error) => ({
    name: `failed-${[error.kind, error.detail].filter((part) => part !== undefined).join("-").replaceAll("_", "-")}.bin`,
    state: "failed",
    totalBytes: GB,
    completedBytes: 100 * MB,
    error,
  }));
}

function finishedSeeds(now: number): Seed[] {
  const done = { totalBytes: 40 * MB, completedBytes: 40 * MB, completedAt: now - 600 };
  return [
    { ...done, name: NAME_OF_STATE.complete, state: "complete", mime: "application/pdf" },
    { ...done, name: "complete-second-example.zip", state: "complete", mime: "application/zip" },
  ];
}

function toJob(seed: Seed, index: number, now: number): JobView {
  const id = `j${String(index + 1).padStart(2, "0")}`;
  const sorted = { category: categoryOf(seed, BUILTIN_CATEGORIES) };
  return job(id, { input: `https://downloads.example.com/${seed.name}`, queue: QUEUE_DEFAULT, createdAt: now - 1_800 * index - 30, ...sorted, ...seed });
}

/** Numbers every job in list order, one sequence across the queues, as the engine does. */
function withPositions(jobs: JobView[]): JobView[] {
  return jobs.map((entry, position) => ({ ...entry, position }));
}

/** The jobs the seeds describe, numbered and placed in their queues. */
export function build(seeds: readonly Seed[], now: number): JobView[] {
  return withPositions(seeds.map((seed, index) => toJob(seed, index, now)));
}

export function sampleJobs(now: number): SampleJobs {
  const jobs = build([...runningSeeds(now), ...waitingSeeds(now), ...pausedSeeds(), ...failedSeeds(), ...finishedSeeds(now)], now);
  const retrying = jobs.filter((entry) => RETRYING_NAMES.includes(entry.name)).map((entry) => entry.id);
  return { jobs, retrying, held: [] };
}

/** One of each, so the Connections tab shows every status. */
const CONNECTION_SAMPLES: Record<ConnectionStatus, Omit<ConnectionView, "remaining">> = {
  downloading: { bytesPerSecond: 4 * MB, host: "cdn1.example.com", isRacer: false, retries: 0, status: "downloading" },
  connecting: { bytesPerSecond: 0, host: "cdn2.example.com", isRacer: false, retries: 0, status: "connecting" },
  stalled: { bytesPerSecond: 0, host: "cdn3.example.com", isRacer: false, retries: 0, status: "stalled" },
  retrying: { bytesPerSecond: 0, host: "cdn4.example.com", isRacer: true, retries: 2, status: "retrying" },
};

/** The bytes written from the start, around the blocks that failed verification, which count as not written. */
function written(completedBytes: number, failed: readonly number[][]): number[][] {
  const complete: number[][] = [];
  let start = 0;
  let left = completedBytes;
  for (const [from = 0, to = 0] of failed) {
    const length = Math.min(left, from - start);
    if (length > 0) {
      complete.push([start, start + length]);
    }
    left -= length;
    start = to;
  }
  return left > 0 ? [...complete, [start, start + left]] : complete;
}

/** What `job.get` adds with `include`: the segments written and the connections open. A seed's failed blocks stay until the job completes or downloads again. */
export function detailOf(entry: JobView): Pick<JobView, "connections" | "segments"> {
  const size = entry.totalBytes;
  const failed = entry.state === "complete" ? [] : (entry.segments?.failed ?? []);
  const segments = size === undefined ? undefined : { size, complete: written(entry.completedBytes, failed), ...(failed.length === 0 ? {} : { failed }) };
  if (entry.state !== "active" || size === undefined) {
    return { segments };
  }
  const samples = Object.values(CONNECTION_SAMPLES);
  const slice = Math.floor((size - entry.completedBytes) / samples.length);
  const connections = samples.map((sample, index) => ({ ...sample, remaining: [entry.completedBytes + index * slice, entry.completedBytes + (index + 1) * slice] }));
  return { segments, connections };
}
