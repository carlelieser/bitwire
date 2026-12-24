import { describe, expect, it } from "vitest";

import { detailOf } from "./jobs";
import { MANY_JOBS, RUNNING_JOBS } from "./manyJobs";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const sample = SCENARIOS.all.jobs(NOW).jobs;
const names = (...found: (string | undefined)[]) => found.filter((name) => name !== undefined);

describe("the all scenario", () => {
  it("has a job in every state", () => {
    const states = new Set(sample.map((entry) => entry.state));

    expect([...states].sort()).toEqual(["active", "complete", "failed", "paused", "post_processing", "queued", "resolving", "starting", "verifying", "waiting"]);
  });

  it("has waiting jobs with a retry ahead, one passed, and none", () => {
    const waiting = sample.filter((entry) => entry.state === "waiting");

    expect(waiting.some((entry) => (entry.retryAt ?? 0) > NOW)).toBe(true);
    expect(waiting.some((entry) => entry.retryAt !== undefined && entry.retryAt < NOW)).toBe(true);
    expect(waiting.some((entry) => entry.retryAt === undefined)).toBe(true);
  });

  it("has a disk-full pause for each message", () => {
    const full = sample.filter((entry) => entry.pausedReason === "disk_full");

    expect(full.map((entry) => [entry.diskFull?.volume, entry.diskFull?.neededBytes])).toEqual([
      ["Macintosh HD", 3_000_000_000],
      ["Macintosh HD", undefined],
      [undefined, undefined],
    ]);
  });

  it("has a running job for each connection summary", () => {
    const running = sample.filter((entry) => entry.state === "active");

    expect(running.map((entry) => [entry.targetConnections, entry.hostConnectionLimit])).toEqual([
      [8, 8],
      [6, undefined],
      [undefined, undefined],
      [undefined, 4],
      [undefined, undefined],
    ]);
  });

  it("has every error kind the UI words", () => {
    const kinds = sample.flatMap((entry) => names(entry.error?.kind));

    expect(kinds).toEqual(expect.arrayContaining(["network", "http_status", "tls", "auth_required", "link_expired", "remote_changed", "no_source", "checksum_mismatch", "storage", "internal"]));
  });

  it("shows every connection status on one job", () => {
    const active = sample.find((entry) => entry.state === "active");
    const statuses = detailOf(active ?? sample[0]!).connections?.map((connection) => connection.status);

    expect(statuses).toEqual(["downloading", "connecting", "stalled", "retrying"]);
  });

  it("has a paused queue and settings from every layer", () => {
    const layers = Object.values(SCENARIOS.all.settings().sources).map((source) => source.layer);

    expect(SCENARIOS.all.queues().some((queue) => queue.isPaused)).toBe(true);
    expect(new Set(layers)).toEqual(new Set(["default", "file", "stored", "environment", "flag"]));
  });
});

describe("the integrity scenario", () => {
  const jobs = SCENARIOS.integrity.jobs(NOW);
  const checksums = jobs.jobs.flatMap((entry) => entry.checksums ?? []);

  it("has a checksum in every status, a weak one, an unsupported one, a piece, and a job without any", () => {
    expect(new Set(checksums.map((entry) => entry.status))).toEqual(new Set(["unverified", "verified", "mismatch", "unsupported", "ignored"]));
    expect(checksums.some((entry) => entry.range !== undefined && entry.status === "mismatch")).toBe(true);
    expect(checksums.some((entry) => entry.isWeak)).toBe(true);
    expect(checksums.some((entry) => entry.status === "unsupported")).toBe(true);
    expect(jobs.jobs.some((entry) => entry.checksums === undefined)).toBe(true);
  });

  it("has every origin and holds one verifying job part-way", () => {
    expect(new Set(checksums.map((entry) => entry.origin))).toEqual(new Set(["user", "header", "metalink", "sidecar", "plugin"]));
    expect(jobs.held).toEqual([expect.objectContaining({ verifiedBytes: 630_000_000 })]);
  });
});

describe("the many-jobs scenario", () => {
  const jobs = SCENARIOS["many-jobs"].jobs(NOW).jobs;

  it("has NFR-P7's ten thousand jobs, a hundred of them downloading", () => {
    expect(jobs).toHaveLength(MANY_JOBS);
    expect(jobs.filter((entry) => entry.state === "active")).toHaveLength(RUNNING_JOBS);
  });

  it("reports progress four times a second, as the real engine does", () => {
    expect(SCENARIOS["many-jobs"].progressEveryMs).toBe(250);
  });
});
