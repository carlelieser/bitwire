import { describe, expect, it } from "vitest";

import { FakeLogs, levelOf } from "./fakeLog";
import { logJobs } from "./logJobs";

describe("levelOf", () => {
  it("follows ARCHITECTURE §8.1", () => {
    expect(levelOf({ kind: "offline" })).toBe("warning");
    expect(levelOf({ kind: "paused", reason: "user" })).toBe("info");
    expect(levelOf({ kind: "paused", reason: "disk_full" })).toBe("warning");
    expect(levelOf({ kind: "failed", error: "tls" })).toBe("error");
    expect(levelOf({ kind: "completed" })).toBe("info");
  });
});

describe("a log that gains connection failures", () => {
  const sample = logJobs(1_800_000_000);
  const job = sample.jobs.find((each) => each.name === "log-gaining-entries.iso")!;

  it("merges consecutive failures of one error into one entry with a new seq", () => {
    const fake = new FakeLogs(sample.logs ?? {}, sample.growing ?? [], () => job);
    const before = fake.get(job, undefined).entries;
    const newest = before.at(-1)!.seq;

    fake.tick(1_800_000_001);
    fake.tick(1_800_000_002);
    fake.tick(1_800_000_003);

    const after = fake.get(job, undefined).entries;
    expect(after).toHaveLength(before.length + 1);
    expect(after.at(-1)).toMatchObject({ kind: "connection_failed", count: 3, firstAt: 1_800_000_001, at: 1_800_000_003, seq: newest + 3 });
    expect(fake.get(job, newest).entries.map((entry) => entry.seq)).toEqual([newest + 3]);
  });
});

describe("the log scenario", () => {
  const sample = logJobs(1_800_000_000);
  const find = (name: string) => sample.jobs.find((job) => job.name === name)!;
  const logs = () => new FakeLogs(sample.logs ?? {}, sample.growing ?? [], (id) => sample.jobs.find((job) => job.id === id));

  it("gives the long log its 500 entries and the evicted one no start", () => {
    expect(logs().get(find("log-long.iso"), undefined).entries).toHaveLength(500);
    const evicted = logs().get(find("log-evicted.iso"), undefined);
    expect(evicted.hasEarlier).toBe(true);
    expect(evicted.entries[0]?.seq).toBe(301);
  });

  it("has an empty log that lost its entries, an interrupted entry, a stopped one, and a storage failure", () => {
    expect(logs().get(find("log-all-removed.iso"), undefined)).toEqual({ entries: [], hasEarlier: true });
    const kinds = logs().get(find("log-every-kind.iso"), undefined).entries;
    expect(kinds.some((entry) => entry.kind === "interrupted" && entry.level === "warning")).toBe(true);
    expect(kinds.some((entry) => entry.kind === "stopped" && entry.level === "info")).toBe(true);
    expect(kinds.some((entry) => entry.kind === "failed" && entry.storage?.kind === "no_space")).toBe(true);
  });

  it("answers logAfter with the newer entries only, a merged failure keeping the seq it was written at", () => {
    const fake = logs();
    const job = find("log-gaining-entries.iso");
    const before = fake.get(job, undefined).entries.length;

    fake.tick(1_800_000_001);
    fake.tick(1_800_000_002);
    fake.tick(1_800_000_003);
    fake.tick(1_800_000_004);

    expect(fake.get(job, before).entries.map((entry) => entry.seq)).toEqual([before + 3, before + 4]);
  });
});
