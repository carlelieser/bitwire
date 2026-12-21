import { describe, expect, it } from "vitest";

import { detailOf } from "./jobs";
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

  it("has disk-full pauses with and without a shortfall", () => {
    const full = sample.filter((entry) => entry.pausedReason === "disk_full");

    expect(full.map((entry) => entry.diskFull !== undefined).sort()).toEqual([false, true]);
  });

  it("has every error kind the UI words", () => {
    const kinds = sample.flatMap((entry) => names(entry.error?.kind));

    expect(kinds).toEqual(expect.arrayContaining(["network", "http_status", "tls", "auth_required", "link_expired", "remote_changed", "no_source", "checksum_mismatch", "storage"]));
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
