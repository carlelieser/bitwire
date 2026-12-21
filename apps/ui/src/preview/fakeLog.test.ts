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

  it("answers logAfter with the newer entries only, and gains one a second", () => {
    const fake = logs();
    const job = find("log-gaining-entries.iso");
    const before = fake.get(job, undefined).entries.length;

    fake.tick(1_800_000_001);
    fake.tick(1_800_000_002);

    expect(fake.get(job, before).entries.map((entry) => entry.seq)).toEqual([before + 1, before + 2]);
  });
});
