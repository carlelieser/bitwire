// The downloads of the request-options scenario: one with every option
// saved, one with only headers, one with a cookie, one with a sign-in of each
// kind, and one with none, so the editor shows what it reads back and how
// Replace and Remove start.

import type { RequestView } from "../engine/rpc.gen";
import { build, type SampleJobs, type Seed } from "./jobs";

const GB = 1_000_000_000;

export const EVERYTHING_SAVED = "options-all-saved.iso";
export const ONLY_HEADERS = "options-headers-only.iso";
export const WITH_COOKIE = "options-cookie-only.iso";
export const NO_OPTIONS = "options-none.iso";
export const RUNNING = "options-while-downloading.iso";
export const READ_LOCKED = "options-keychain-read-locked.iso";
export const READ_LOST = "options-keychain-read-lost.iso";
export const SAVE_LOCKED = "options-keychain-save-locked.iso";
export const SAVE_LOST = "options-keychain-save-lost.iso";
export const SLOW = "options-slow-read.iso";
export const RECOVERS = "options-keychain-read-recovers.iso";
export const FINISHED = "options-finished.iso";
export const SIGNED_IN = "options-signed-in.iso";
export const WITH_TOKEN = "options-token-saved.iso";
export const SIGNED_IN_HTTP = "options-signed-in-http.iso";
export const PLAIN_HTTP = "options-http.iso";

const VIEWS: Readonly<Record<string, RequestView>> = {
  [EVERYTHING_SAVED]: {
    method: "GET",
    headerNames: ["Authorization", "X-Api-Key"],
    cookies: { count: 2, names: ["session", "theme"] },
    userAgent: "Mozilla/5.0 (preview)",
    referrerOrigin: "https://example.com",
    lastResponse: {
      status: 206,
      headers: [
        { name: "content-type", value: "application/x-iso9660-image" },
        { name: "content-range", value: "bytes 0-0/1073741824" },
        { name: "etag", value: '"5d41402abc4b2a76b9719d911017c592"' },
        { name: "set-cookie", count: 3 },
        { name: "www-authenticate" },
        { name: "x-".repeat(64), value: "a header name of 128 bytes must wrap and leave the value its room" },
        { name: "content-disposition", value: `attachment; filename="${"long-name-".repeat(26)}"`, isValueCut: true },
      ],
      omittedHeaders: 3,
      answeredBy: "https://cdn.example.net",
    },
  },
  [ONLY_HEADERS]: { headerNames: ["Authorization"] },
  [WITH_COOKIE]: { cookies: { count: 1, names: ["session"] } },
  [NO_OPTIONS]: {},
  [SAVE_LOCKED]: { headerNames: ["Authorization"] },
  [SAVE_LOST]: { cookies: { count: 1, names: ["session"] } },
  [RUNNING]: { headerNames: ["X-Token"] },
  [SLOW]: { headerNames: ["Authorization"], cookies: { count: 1, names: ["session"] }, userAgent: "Mozilla/5.0 (preview)" },
  [RECOVERS]: { headerNames: ["Authorization"], cookies: { count: 1, names: ["session"] } },
  [FINISHED]: { referrerOrigin: "https://example.com" },
  [SIGNED_IN]: { credentials: { scheme: "password", allowUnencrypted: false } },
  [WITH_TOKEN]: { credentials: { scheme: "bearer", allowUnencrypted: false } },
  [SIGNED_IN_HTTP]: { credentials: { scheme: "password", allowUnencrypted: true } },
};

const paused = { state: "paused" as const, pausedReason: "user" as const, totalBytes: GB, completedBytes: GB / 5 };

function seeds(now: number): Seed[] {
  return [
    { ...paused, name: EVERYTHING_SAVED, maxConnections: 6, downloadLimit: 2_500_000 },
    { ...paused, name: ONLY_HEADERS },
    { ...paused, name: WITH_COOKIE },
    { ...paused, name: NO_OPTIONS },
    { ...paused, name: READ_LOCKED },
    { ...paused, name: READ_LOST },
    { ...paused, name: SAVE_LOCKED },
    { ...paused, name: SAVE_LOST },
    { ...paused, name: SIGNED_IN },
    { ...paused, name: WITH_TOKEN },
    { ...paused, name: SIGNED_IN_HTTP, input: `http://downloads.example.com/${SIGNED_IN_HTTP}` },
    { ...paused, name: PLAIN_HTTP, input: `http://downloads.example.com/${PLAIN_HTTP}` },
    { name: RUNNING, state: "active", totalBytes: GB, completedBytes: GB / 4, startedAt: now - 30, hasRanges: true, downloadLimit: 750_000 },
  ];
}

function sample(seeded: Seed[], now: number): SampleJobs {
  const jobs = build(seeded, now);
  const requests = new Map(jobs.flatMap((entry) => (VIEWS[entry.name] === undefined ? [] : [[entry.id, VIEWS[entry.name] as RequestView] as const])));
  return { jobs, retrying: [], held: [], requests };
}

export function requestJobs(now: number): SampleJobs {
  return sample(seeds(now), now);
}

/** The Request tab's downloads: the options' ones, a finished one, which has no **Edit…**, one whose reads are slow, and one whose locked keychain opens. */
export function requestTabJobs(now: number): SampleJobs {
  const finished = { name: FINISHED, state: "complete" as const, totalBytes: GB, completedBytes: GB, completedAt: now - 60, elapsedSeconds: 90 };
  const jobs = sample([...seeds(now), { ...paused, name: SLOW }, { ...paused, name: RECOVERS }, finished], now);
  const slow = jobs.jobs.find((entry) => entry.name === SLOW)?.id;
  return { ...jobs, slowRequests: slow === undefined ? [] : [slow] };
}
